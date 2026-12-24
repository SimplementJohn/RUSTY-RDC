use std::time::{SystemTime, UNIX_EPOCH};

use super::*;

/// A made-up host. What a test saves for it is removed, also when the test fails.
struct Host(String);

impl Host {
    fn new(test: &str) -> Self {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        Self(format!("{test}-{}-{now}.example", std::process::id()))
    }

    fn mstsc_target(&self) -> HSTRING {
        HSTRING::from(format!("TERMSRV/{}", self.0))
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        let _ = delete(Kind::Server, &self.0);
        let _ = delete(Kind::Gateway, &self.0);
        let _ = delete(Kind::Saved, &self.0);
        // SAFETY: the target is a string that ends with a NUL.
        let _ = unsafe { CredDeleteW(&self.mstsc_target(), CRED_TYPE_DOMAIN_PASSWORD, None) };
    }
}

fn loaded(kind: Kind, host: &str) -> Option<(String, String)> {
    let saved = load(kind, host).unwrap()?;
    Some((saved.username, saved.password.to_string()))
}

fn pair(username: &str, password: &str) -> Option<(String, String)> {
    Some((username.into(), password.into()))
}

#[test]
fn saves_replaces_and_deletes() {
    let host = Host::new("round-trip");
    assert_eq!(loaded(Kind::Server, &host.0), None);
    save(Kind::Server, &host.0, r"CONTOSO\zoé", "pâss 😀 wörd").unwrap();
    assert_eq!(loaded(Kind::Server, &host.0), pair(r"CONTOSO\zoé", "pâss 😀 wörd"));
    save(Kind::Server, &host.0, "bob", "").unwrap();
    assert_eq!(loaded(Kind::Server, &host.0), pair("bob", ""));
    delete(Kind::Server, &host.0).unwrap();
    assert_eq!(loaded(Kind::Server, &host.0), None);
    delete(Kind::Server, &host.0).unwrap();
}

#[test]
fn server_and_gateway_are_apart_and_the_spelling_does_not_matter() {
    let host = Host::new("kinds");
    save(Kind::Server, &format!("{}:3390", host.0.to_uppercase()), "alice", "one").unwrap();
    save(Kind::Gateway, &host.0, "bob", "two").unwrap();
    save(Kind::Saved, &host.0, "carol", "three").unwrap();
    assert_eq!(loaded(Kind::Saved, &host.0), pair("carol", "three"));
    assert_eq!(loaded(Kind::Server, &format!(" {} ", host.0)), pair("alice", "one"));
    assert_eq!(loaded(Kind::Gateway, &format!("{}:443", host.0)), pair("bob", "two"));
    assert_eq!(loaded(Kind::Server, &format!("gateway/{}", host.0)), None);
}

#[test]
fn refuses_what_windows_cannot_hold() {
    let host = Host::new("refused");
    assert!(save(Kind::Server, "", "alice", "x").is_err());
    assert!(save(Kind::Server, &host.0, "ali\0ce", "x").is_err());
    let error = save(Kind::Server, &host.0, "alice", &"secret".repeat(500)).unwrap_err();
    assert!(!format!("{error} {error:?}").contains("secret"));
    assert_eq!(loaded(Kind::Server, &host.0), None);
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

#[test]
fn hosts_have_one_spelling() {
    for (host, expected) in [
        ("SRV.Example", Some("srv.example")),
        ("srv.example:3390", Some("srv.example")),
        ("192.0.2.7:3389", Some("192.0.2.7")),
        ("[2001:DB8::1]:3389", Some("2001:db8::1")),
        ("[2001:db8::1]", Some("2001:db8::1")),
        ("2001:db8::1", Some("2001:db8::1")),
        ("[2001:db8::1", None),
        ("", None),
        (":3389", None),
        ("a/b", None),
        ("a\0b", None),
    ] {
        assert_eq!(normalise(host).as_deref(), expected, "{host:?}");
    }
}

#[test]
fn debug_hides_the_password() {
    let saved = Saved {
        username: "alice".into(),
        password: Zeroizing::new("hunter2".into()),
    };
    let text = format!("{saved:?}");
    assert!(text.contains("alice") && !text.contains("hunter2"));
}
