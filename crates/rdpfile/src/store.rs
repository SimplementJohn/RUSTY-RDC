//! What we remember between two starts, in `%APPDATA%\RustyRDC`: the last settings and the accepted certificates.
//!
//! The `Default.rdp` of mstsc is read once, to start with the user's settings, and never written.

use std::{
    ffi::OsString,
    fs::File,
    io::{self, Read as _, Write as _},
    os::windows::ffi::OsStringExt as _,
    path::{Path, PathBuf},
};

use windows::{
    Win32::{
        System::Com::CoTaskMemFree,
        UI::Shell::{FOLDERID_Documents, FOLDERID_RoamingAppData, KF_FLAG_DEFAULT, SHGetKnownFolderPath},
    },
    core::GUID,
};

use crate::{Document, ParseError, document::MAX_BYTES};

const SETTINGS: &str = "Default.rdp";
const CERTIFICATES: &str = "certificates.txt";
const RECENT: &str = "recent.txt";
const PREFERENCES: &str = "preferences.txt";
/// As mstsc.
const MAX_RECENT: usize = 10;

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error(transparent)]
    Parse(#[from] ParseError),
}

#[derive(Clone, Debug)]
pub struct Store {
    folder: PathBuf,
    /// The `Default.rdp` of mstsc.
    import: Option<PathBuf>,
}

impl Store {
    /// The current user's folders.
    pub fn for_user() -> io::Result<Self> {
        let folder = known_folder(&FOLDERID_RoamingAppData)?.join("RustyRDC");
        // Windows knows where Documents really is: it is often redirected to a server or to OneDrive.
        let import = known_folder(&FOLDERID_Documents).ok();
        Ok(Self::new(folder, import.map(|documents| documents.join(SETTINGS))))
    }

    /// Where everything is kept.
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// `import`: the file the first [`Store::load`] starts from.
    pub fn new(folder: PathBuf, import: Option<PathBuf>) -> Self {
        Self { folder, import }
    }

    /// The last saved settings. The first time, those of mstsc; without them, an empty document.
    pub fn load(&self) -> Result<Document, StoreError> {
        if let Some(bytes) = read(&self.folder.join(SETTINGS))? {
            return Ok(Document::from_bytes(&bytes)?);
        }
        // A file of mstsc that cannot be read must not prevent the first start.
        let import = self.import.as_deref().and_then(|path| read(path).ok()?);
        let Some(document) = import.and_then(|bytes| Document::from_bytes(&bytes).ok()) else {
            return Ok(Document::default());
        };
        self.save(&document)?;
        Ok(document)
    }

    pub fn save(&self, document: &Document) -> Result<(), StoreError> {
        Ok(self.replace(SETTINGS, &document.to_bytes())?)
    }

    /// The certificate the user accepted for good for this host. A file that cannot be read means none: the user is
    /// asked again.
    pub fn trusted_fingerprint(&self, host: &str) -> Option<String> {
        let host = host_name(host)?;
        let known = self.certificates().ok()?;
        let (_, fingerprint) = known.into_iter().find(|(name, _)| *name == host)?;
        Some(fingerprint)
    }

    /// Accepts a certificate for good, instead of the previous one of this host. `fingerprint`: hexadecimal.
    pub fn trust(&self, host: &str, fingerprint: &str) -> io::Result<()> {
        let invalid = || io::Error::from(io::ErrorKind::InvalidInput);
        let host = host_name(host).ok_or_else(invalid)?;
        if !is_fingerprint(fingerprint) {
            return Err(invalid());
        }
        let mut known = self.certificates()?;
        known.retain(|(name, _)| *name != host);
        known.push((host, fingerprint.to_ascii_uppercase()));
        let text: String = known
            .iter()
            .map(|(host, fingerprint)| format!("{host} {fingerprint}\r\n"))
            .collect();
        self.replace(CERTIFICATES, text.as_bytes())
    }

    /// Computers connected to and their user names, most recent first.
    pub fn recent(&self) -> Vec<(String, String)> {
        self.lines(RECENT)
            .iter()
            .filter_map(|line| line.split_once('\t'))
            .map(|(host, username)| (host.to_owned(), username.to_owned()))
            .collect()
    }

    pub fn add_recent(&self, host: &str, username: &str) -> io::Result<()> {
        let clean = |text: &str| text.replace(char::is_control, "");
        let entry = (clean(host.trim()), clean(username));
        let mut recent = self.recent();
        recent.retain(|(name, _)| !name.eq_ignore_ascii_case(&entry.0));
        recent.insert(0, entry);
        recent.truncate(MAX_RECENT);
        let text: String = recent
            .iter()
            .map(|(host, username)| format!("{host}\t{username}\r\n"))
            .collect();
        self.replace(RECENT, text.as_bytes())
    }

    /// A choice about the program itself, such as its look.
    pub fn preference(&self, name: &str) -> Option<String> {
        self.lines(PREFERENCES)
            .iter()
            .filter_map(|line| line.split_once('='))
            .find_map(|(key, value)| (key == name).then(|| value.to_owned()))
    }

    /// `name` and `value` come from the program, on one line.
    pub fn set_preference(&self, name: &str, value: &str) -> io::Result<()> {
        let mut lines = self.lines(PREFERENCES);
        lines.retain(|line| line.split_once('=').is_some_and(|(key, _)| key != name));
        lines.push(format!("{name}={value}"));
        self.replace(PREFERENCES, (lines.join("\r\n") + "\r\n").as_bytes())
    }

    /// A file that cannot be read counts as empty: nothing in these is worth an error message.
    pub(crate) fn lines(&self, name: &str) -> Vec<String> {
        let bytes = read(&self.folder.join(name)).ok().flatten().unwrap_or_default();
        String::from_utf8_lossy(&bytes).lines().map(str::to_owned).collect()
    }

    fn certificates(&self) -> io::Result<Vec<(String, String)>> {
        let bytes = read(&self.folder.join(CERTIFICATES))?.unwrap_or_default();
        let text = String::from_utf8_lossy(&bytes);
        let entries = text.lines().filter_map(|line| {
            let (host, fingerprint) = line.trim().split_once(' ')?;
            is_fingerprint(fingerprint).then(|| (host.to_owned(), fingerprint.to_owned()))
        });
        Ok(entries.collect())
    }

    /// The new file takes the name of the old one once complete: a crash leaves one or the other.
    pub(crate) fn replace(&self, name: &str, bytes: &[u8]) -> io::Result<()> {
        std::fs::create_dir_all(&self.folder)?;
        let mut file = tempfile::NamedTempFile::new_in(&self.folder)?;
        file.write_all(bytes)?;
        file.as_file().sync_all()?;
        file.persist(self.folder.join(name))?;
        Ok(())
    }
}

/// `None` when there is no such file.
pub(crate) fn read(path: &Path) -> io::Result<Option<Vec<u8>>> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    let mut bytes = Vec::new();
    file.take(MAX_BYTES as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > MAX_BYTES {
        return Err(io::ErrorKind::FileTooLarge.into());
    }
    Ok(Some(bytes))
}

/// The first word of a line of the certificate file. Another port is another server, often another machine behind the
/// same address, so the port stays unless it is the usual one.
fn host_name(host: &str) -> Option<String> {
    let host = host.trim().to_lowercase();
    let host = match host.strip_suffix(":3389") {
        // Without brackets, `:3389` may be the end of an IPv6 address.
        Some(name) if !name.contains(':') || name.ends_with(']') => name,
        _ => &host,
    };
    let host = host
        .strip_prefix('[')
        .and_then(|host| host.strip_suffix(']'))
        .unwrap_or(host);
    let valid = !host.is_empty() && !host.contains(|c: char| c.is_whitespace() || c.is_control());
    valid.then(|| host.to_owned())
}

fn is_fingerprint(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn known_folder(id: &GUID) -> io::Result<PathBuf> {
    // SAFETY: `id` is a valid GUID, and Windows allocates the string it returns.
    let path = unsafe { SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None) }?;
    // SAFETY: on success the string is valid and ends with a NUL.
    let folder = OsString::from_wide(unsafe { path.as_wide() });
    // SAFETY: the string is ours to free, and was copied above.
    unsafe { CoTaskMemFree(Some(path.as_ptr().cast())) };
    Ok(folder.into())
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::Value;

    /// A store that has not run yet, next to a made-up Documents folder.
    fn store() -> (tempfile::TempDir, Store) {
        let root = tempfile::tempdir().unwrap();
        let documents = root.path().join("Documents");
        fs::create_dir(&documents).unwrap();
        let store = Store::new(root.path().join("RustyRDC"), Some(documents.join(SETTINGS)));
        (root, store)
    }

    fn document(address: &str) -> Document {
        let mut document = Document::default();
        document.set("full address", Value::Str(address.into()));
        document
    }

    #[test]
    fn the_first_start_imports_the_file_of_mstsc_once() {
        let (_root, store) = store();
        let theirs = store.import.clone().unwrap();
        let original = b"full address:s:first.example\r\npassword 51:b:0102\r\n";
        fs::write(&theirs, original).unwrap();
        // mstsc hides it.
        let hidden = std::process::Command::new("attrib").arg("+h").arg(&theirs).status();
        assert!(hidden.unwrap().success());

        assert_eq!(store.load().unwrap(), document("first.example"));
        assert_eq!(fs::read(&theirs).unwrap(), original);

        fs::remove_file(&theirs).unwrap();
        assert_eq!(store.load().unwrap(), document("first.example"));
    }

    #[test]
    fn starts_empty_without_a_usable_file() {
        let (_root, store) = store();
        assert_eq!(store.load().unwrap(), Document::default());
        fs::write(store.import.as_ref().unwrap(), "not settings").unwrap();
        assert_eq!(store.load().unwrap(), Document::default());
        assert!(!store.folder.exists());
    }

    #[test]
    fn a_save_replaces_the_file_and_leaves_nothing_else() {
        let (_root, store) = store();
        for address in ["one.example", "two.example"] {
            store.save(&document(address)).unwrap();
            assert_eq!(store.load().unwrap(), document(address));
        }
        assert_eq!(fs::read_dir(&store.folder).unwrap().count(), 1);
    }

    #[test]
    fn a_damaged_file_of_ours_is_reported_and_kept() {
        let (_root, store) = store();
        fs::create_dir(&store.folder).unwrap();
        let path = store.folder.join(SETTINGS);
        fs::write(&path, "damaged").unwrap();
        assert!(matches!(store.load(), Err(StoreError::Parse(ParseError::Malformed(1)))));
        assert_eq!(fs::read(&path).unwrap(), b"damaged");
        fs::write(&path, vec![b'a'; MAX_BYTES + 1]).unwrap();
        assert!(matches!(store.load(), Err(StoreError::Io(_))));
    }

    #[test]
    fn certificates_are_remembered_by_host() {
        let (_root, store) = store();
        assert_eq!(store.trusted_fingerprint("srv.example"), None);
        store.trust("SRV.example:3389", "ab12").unwrap();
        store.trust("srv.example:3390", "CD34").unwrap();
        store.trust("[2001:db8::1]:3389", "EF56").unwrap();
        assert_eq!(store.trusted_fingerprint("srv.example").as_deref(), Some("AB12"));
        assert_eq!(store.trusted_fingerprint("srv.example:3390").as_deref(), Some("CD34"));
        assert_eq!(store.trusted_fingerprint("2001:db8::1").as_deref(), Some("EF56"));

        store.trust("srv.example", "0099").unwrap();
        assert_eq!(store.trusted_fingerprint("srv.example").as_deref(), Some("0099"));
        let text = fs::read_to_string(store.folder.join(CERTIFICATES)).unwrap();
        assert_eq!(
            text,
            "srv.example:3390 CD34\r\n2001:db8::1 EF56\r\nsrv.example 0099\r\n"
        );
    }

    #[test]
    fn a_host_name_cannot_forge_another_entry() {
        let (_root, store) = store();
        for (host, fingerprint) in [
            ("a.example AB\r\nb.example", "AB"),
            ("", "AB"),
            ("a.example", ""),
            ("a.example", "AB\r\nb.example CD"),
        ] {
            assert!(store.trust(host, fingerprint).is_err());
        }
        assert!(!store.folder.exists());
    }

    #[test]
    fn recent_computers_are_unique_and_newest_first() {
        let (_root, store) = store();
        for index in 0..12 {
            store.add_recent(&format!("srv-{index}.example"), "alice").unwrap();
        }
        store.add_recent("SRV-5.example", "bob\r\nx").unwrap();
        let recent = store.recent();
        assert_eq!(recent.len(), MAX_RECENT);
        assert_eq!(recent[0], ("SRV-5.example".into(), "bobx".into()));
        assert_eq!(recent[1].0, "srv-11.example");
        assert_eq!(
            recent
                .iter()
                .filter(|(host, _)| host.eq_ignore_ascii_case("srv-5.example"))
                .count(),
            1
        );
    }

    #[test]
    fn preferences_are_kept_one_by_one() {
        let (_root, store) = store();
        assert_eq!(store.preference("style"), None);
        store.set_preference("style", "modern").unwrap();
        store.set_preference("opacity", "40").unwrap();
        store.set_preference("style", "classic").unwrap();
        assert_eq!(store.preference("style").as_deref(), Some("classic"));
        assert_eq!(store.preference("opacity").as_deref(), Some("40"));
    }

    #[test]
    fn the_user_folders_are_found() {
        let store = Store::for_user().unwrap();
        assert!(store.folder.is_absolute() && store.folder.ends_with("RustyRDC"));
        assert!(store.import.unwrap().ends_with(SETTINGS));
    }
}
