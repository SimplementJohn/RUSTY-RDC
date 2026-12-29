//! Generic credentials of the Credential Manager.

use std::{
    ptr::{self, NonNull},
    slice,
    sync::{Mutex, MutexGuard, PoisonError},
};

use windows::{
    Win32::{
        Foundation::{E_INVALIDARG, ERROR_NOT_FOUND},
        Security::Credentials::{
            CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE, CRED_TYPE_DOMAIN_PASSWORD, CRED_TYPE_GENERIC, CREDENTIALW,
            CredDeleteW, CredFree, CredReadW, CredWriteW,
        },
    },
    core::{HSTRING, PWSTR},
};
use zeroize::{Zeroize as _, Zeroizing};

use crate::{Kind, Saved, normalise};

#[derive(Debug, thiserror::Error)]
#[error("Credential Manager: {0}")]
pub struct Error(#[from] pub windows::core::Error);

/// While an entry is written, Windows can say of another one that it is not there: a password seems lost, or deleted
/// when it is not. So one access at a time.
fn alone() -> MutexGuard<'static, ()> {
    static ACCESS: Mutex<()> = Mutex::new(());
    ACCESS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `host` may carry a port, which is ignored. Case does not matter.
pub fn load(kind: Kind, host: &str) -> Result<Option<Saved>, Error> {
    let Some(target) = target(kind, host) else {
        return Ok(None);
    };
    let credential = Credential::read(&target, CRED_TYPE_GENERIC)?;
    Ok(credential.map(|credential| Saved {
        username: credential.username(),
        password: credential.password(),
    }))
}

pub fn save(kind: Kind, host: &str, username: &str, password: &str) -> Result<(), Error> {
    // Windows would silently cut the user name at a NUL.
    let target = target(kind, host).filter(|_| !username.contains('\0'));
    let target = target.ok_or_else(|| windows::core::Error::from(E_INVALIDARG))?;
    let username = HSTRING::from(username);
    // Never more units than UTF-8 bytes, so the buffer never moves and leaves a copy behind.
    let mut blob = Zeroizing::new(Vec::with_capacity(password.len()));
    blob.extend(password.encode_utf16());
    let credential = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: PWSTR(target.as_ptr().cast_mut()),
        // Saturated, a size Windows refuses: its limit is 2560 bytes.
        CredentialBlobSize: u32::try_from(blob.len() * size_of::<u16>()).unwrap_or(u32::MAX),
        CredentialBlob: blob.as_mut_ptr().cast(),
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        UserName: PWSTR(username.as_ptr().cast_mut()),
        ..Default::default()
    };
    let _alone = alone();
    // SAFETY: every pointer is to a live buffer of this function, the strings end with a NUL, and Windows only reads.
    Ok(unsafe { CredWriteW(&credential, 0) }?)
}

/// Succeeds when nothing was saved.
pub fn delete(kind: Kind, host: &str) -> Result<(), Error> {
    let Some(target) = target(kind, host) else {
        return Ok(());
    };
    let _alone = alone();
    // SAFETY: `target` is a string that ends with a NUL.
    match unsafe { CredDeleteW(&target, CRED_TYPE_GENERIC, None) } {
        Err(error) if !is_not_found(&error) => Err(error.into()),
        _ => Ok(()),
    }
}

/// User name of the sign-in mstsc saved for this host, if any.
pub fn mstsc_username(host: &str) -> Option<String> {
    let target = HSTRING::from(format!("TERMSRV/{}", normalise(host)?));
    // Windows leaves the password out of a credential of this type.
    let credential = Credential::read(&target, CRED_TYPE_DOMAIN_PASSWORD).ok()??;
    Some(credential.username()).filter(|username| !username.is_empty())
}

fn target(kind: Kind, host: &str) -> Option<HSTRING> {
    crate::target(kind, host).map(HSTRING::from)
}

fn is_not_found(error: &windows::core::Error) -> bool {
    error.code() == ERROR_NOT_FOUND.to_hresult()
}

/// A credential Windows allocated. The password in it is erased before the memory goes back.
struct Credential(NonNull<CREDENTIALW>);

impl Credential {
    fn read(target: &HSTRING, kind: CRED_TYPE) -> Result<Option<Self>, Error> {
        let _alone = alone();
        let mut credential = ptr::null_mut();
        // SAFETY: `target` ends with a NUL, and `credential` is a valid place for the pointer.
        match unsafe { CredReadW(target, kind, None, &mut credential) } {
            Ok(()) => Ok(NonNull::new(credential).map(Self)),
            Err(error) if is_not_found(&error) => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    fn username(&self) -> String {
        // SAFETY: the structure is valid until `CredFree`, in `drop`.
        let username = unsafe { self.0.as_ref() }.UserName;
        if username.is_null() {
            return String::new();
        }
        // SAFETY: not null, so a string of the same allocation that ends with a NUL.
        String::from_utf16_lossy(unsafe { username.as_wide() })
    }

    fn password(&self) -> Zeroizing<String> {
        let blob = self.blob();
        // Large enough for any text, so the string never moves and leaves a copy behind.
        let mut password = Zeroizing::new(String::with_capacity(blob.len() / 2 * 3));
        let units = blob.as_chunks::<2>().0.iter().map(|&pair| u16::from_le_bytes(pair));
        password.extend(char::decode_utf16(units).map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER)));
        password
    }

    fn blob(&self) -> &[u8] {
        // SAFETY: the structure is valid until `CredFree`, in `drop`.
        let credential = unsafe { self.0.as_ref() };
        if credential.CredentialBlob.is_null() {
            return &[];
        }
        // SAFETY: Windows gives the size of the blob, which lives as long as the structure.
        unsafe { slice::from_raw_parts(credential.CredentialBlob, credential.CredentialBlobSize as usize) }
    }
}

impl Drop for Credential {
    fn drop(&mut self) {
        // SAFETY: the structure is valid until `CredFree` below.
        let credential = unsafe { self.0.as_ref() };
        if !credential.CredentialBlob.is_null() {
            let size = credential.CredentialBlobSize as usize;
            // SAFETY: the blob is `size` bytes of the allocation we own, and nothing borrows it any more.
            unsafe { slice::from_raw_parts_mut(credential.CredentialBlob, size) }.zeroize();
        }
        // SAFETY: the pointer comes from `CredReadW` and is freed once.
        unsafe { CredFree(self.0.as_ptr().cast()) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_seems_lost_while_others_write() {
        let threads = (0..2).map(|thread| {
            std::thread::spawn(move || {
                let host = Host::new(&format!("alone-{thread}"));
                for _ in 0..8 {
                    save(Kind::Saved, &host.0, "alice", "not-real").unwrap();
                    let there = load(Kind::Saved, &host.0).unwrap().is_some();
                    delete(Kind::Saved, &host.0).unwrap();
                    assert!(there && load(Kind::Saved, &host.0).unwrap().is_none());
                }
            })
        });
        threads
            .collect::<Vec<_>>()
            .into_iter()
            .for_each(|thread| thread.join().unwrap());
    }

    /// A made-up host. What a test saves for it is removed, also when the test fails.
    struct Host(String);

    impl Host {
        fn new(test: &str) -> Self {
            Self(format!("{test}-{}.example", std::process::id()))
        }

        fn mstsc_target(&self) -> HSTRING {
            HSTRING::from(format!("TERMSRV/{}", self.0))
        }
    }

    impl Drop for Host {
        fn drop(&mut self) {
            // SAFETY: the target is a string that ends with a NUL.
            let _ = unsafe { CredDeleteW(&self.mstsc_target(), CRED_TYPE_DOMAIN_PASSWORD, None) };
        }
    }

    #[test]
    fn a_password_too_long_is_refused_and_not_told() {
        let host = Host::new("too-long");
        let error = save(Kind::Server, &host.0, "alice", &"secret".repeat(500)).unwrap_err();
        assert!(!format!("{error} {error:?}").contains("secret"));
        assert!(load(Kind::Server, &host.0).unwrap().is_none());
    }

    #[test]
    fn reads_only_the_user_name_of_mstsc() {
        let host = Host::new("mstsc");
        assert_eq!(mstsc_username(&host.0), None);
        let (target, username) = (host.mstsc_target(), HSTRING::from(r"CONTOSO\alice"));
        let mut blob: Vec<u16> = "made up".encode_utf16().collect();
        let credential = CREDENTIALW {
            Type: CRED_TYPE_DOMAIN_PASSWORD,
            TargetName: PWSTR(target.as_ptr().cast_mut()),
            CredentialBlobSize: (blob.len() * 2) as u32,
            CredentialBlob: blob.as_mut_ptr().cast(),
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            UserName: PWSTR(username.as_ptr().cast_mut()),
            ..Default::default()
        };
        // SAFETY: every pointer is to a live buffer of this function, and Windows only reads.
        unsafe { CredWriteW(&credential, 0) }.unwrap();
        assert_eq!(
            mstsc_username(&format!("{}:3390", host.0)).as_deref(),
            Some(r"CONTOSO\alice")
        );
        let read = Credential::read(&target, CRED_TYPE_DOMAIN_PASSWORD).unwrap().unwrap();
        assert!(read.blob().is_empty());
    }
}
