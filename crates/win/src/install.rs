//! Installing the program for the current user, without administrator rights: its place, the Start menu, its entry in
//! the settings of Windows, and the files that open with it.
//!
//! Windows lets only the user choose what opens `.rdp` files, so we offer the program there and open the page. Files
//! of our own extension, `.rrdp`, open with it at once. Nothing of `mstsc` is changed.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use windows::{
    Win32::{
        Foundation::{ERROR_FILE_NOT_FOUND, WIN32_ERROR},
        System::{
            Com::{
                CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
                CoUninitialize, IPersistFile,
            },
            Registry::{HKEY_CURRENT_USER, REG_DWORD, REG_SZ, RegDeleteKeyValueW, RegDeleteTreeW, RegSetKeyValueW},
        },
        UI::Shell::{
            ASSOCF_NONE, ASSOCSTR_PROGID, AssocQueryStringW, FOLDERID_Programs, FOLDERID_UserProgramFiles, IShellLinkW,
            KF_FLAG_CREATE, SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify, SHGetKnownFolderPath, ShellLink,
        },
    },
    core::{GUID, HSTRING, Interface, PWSTR, w},
};

use crate::{i18n::tr, registry};

const NAME: &str = "RUSTY-RDC";
const EXE: &str = "rusty-rdc.exe";
/// What Windows calls the kind of file.
const FILE_KIND: &str = "RustyRDC.Connection";
/// The second icon of the program.
const FILE_ICON: &str = "-2";

/// Where everything goes. The tests have their own.
pub struct Installation {
    folder: PathBuf,
    start_menu: PathBuf,
    /// Under HKEY_CURRENT_USER.
    software: String,
}

impl Installation {
    pub fn for_user() -> io::Result<Self> {
        Ok(Self {
            folder: known_folder(&FOLDERID_UserProgramFiles)?.join(NAME),
            start_menu: known_folder(&FOLDERID_Programs)?,
            software: "Software".into(),
        })
    }

    pub fn program(&self) -> PathBuf {
        self.folder.join(EXE)
    }

    /// The running program is the installed one.
    pub fn is_running(&self) -> bool {
        let same = |a: PathBuf, b: PathBuf| Some(fs::canonicalize(a).ok()? == fs::canonicalize(b).ok()?);
        std::env::current_exe().is_ok_and(|current| same(current, self.program()) == Some(true))
    }

    /// Also over an older one, even while it runs. May take a while.
    pub fn install(&self, program: &Path, version: &str) -> io::Result<()> {
        // Not a copy of the file: the mark of a download would come along, and Windows would warn again.
        let bytes = fs::read(program)?;
        fs::create_dir_all(&self.folder)?;
        let target = self.program();
        // Windows can rename a running program, not write to it. The next start deletes the old one.
        let old = target.with_extension("old.exe");
        let replaces = target.exists();
        if replaces {
            _ = fs::remove_file(&old);
            fs::rename(&target, &old)?;
        }
        if let Err(error) = fs::write(&target, bytes) {
            _ = fs::remove_file(&target);
            if replaces {
                _ = fs::rename(&old, &target);
            }
            return Err(error);
        }
        self.register(version)?;
        shortcut(&self.shortcut(), &target)
    }

    /// The texts that Windows shows for us, in the language of now.
    pub fn translate(&self, version: &str) -> io::Result<()> {
        self.register(version)
    }

    /// The updates change the version. Writes only when needed.
    pub fn refresh(&self, version: &str) -> io::Result<()> {
        if registry::string(&self.entry(), "DisplayVersion").as_deref() == Some(version) {
            return Ok(());
        }
        self.register(version)
    }

    /// The settings and the saved sign-ins of the user stay.
    pub fn uninstall(&self) -> io::Result<()> {
        for key in [
            format!(r"{}\Classes\{FILE_KIND}", self.software),
            format!(r"{}\RustyRDC", self.software),
        ] {
            delete_key(&key)?;
        }
        // Another program may have taken the extension since.
        let ours = format!(r"{}\Classes\.rrdp", self.software);
        if registry::string(&ours, "").as_deref() == Some(FILE_KIND) {
            delete_key(&ours)?;
        }
        delete_value(&self.offered_for_rdp(), FILE_KIND)?;
        delete_value(&self.registered(), NAME)?;
        tell_explorer();
        match fs::remove_file(self.shortcut()) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            _ => {}
        }
        self.remove_program()?;
        // Last, so that a failure can be tried again from the settings of Windows.
        delete_key(&self.entry())
    }

    /// A running program cannot delete itself, but it can leave its folder: Windows empties the other one.
    fn remove_program(&self) -> io::Result<()> {
        let program = self.program();
        if program.exists() {
            let gone = std::env::temp_dir().join(format!("rusty-rdc-removed-{}.exe", std::process::id()));
            fs::rename(&program, gone).or_else(|_| fs::remove_file(&program))?;
        }
        for other in ["old.exe", "new.exe"] {
            _ = fs::remove_file(program.with_extension(other));
        }
        // Not empty: something of the user's is in it.
        _ = fs::remove_dir(&self.folder);
        Ok(())
    }

    fn shortcut(&self) -> PathBuf {
        self.start_menu.join(format!("{NAME}.lnk"))
    }

    fn entry(&self) -> String {
        format!(r"{}\Microsoft\Windows\CurrentVersion\Uninstall\RustyRDC", self.software)
    }

    fn registered(&self) -> String {
        format!(r"{}\RegisteredApplications", self.software)
    }

    fn offered_for_rdp(&self) -> String {
        format!(r"{}\Classes\.rdp\OpenWithProgids", self.software)
    }

    fn register(&self, version: &str) -> io::Result<()> {
        let program = self.program().display().to_string();
        let quoted = format!("\"{program}\"");
        let classes = format!(r"{}\Classes", self.software);
        let kind = format!(r"{classes}\{FILE_KIND}");
        let capabilities = format!(r"{}\RustyRDC\Capabilities", self.software);
        let associations = format!(r"{capabilities}\FileAssociations");
        let entry = self.entry();
        let kind_name = tr("Connexion Bureau à distance", "Remote Desktop Connection");
        let description = tr(
            "Client Bureau à distance écrit en Rust",
            "A Remote Desktop client written in Rust",
        );

        set(&kind, "", kind_name)?;
        set(&format!(r"{kind}\DefaultIcon"), "", &format!("{program},{FILE_ICON}"))?;
        set(&format!(r"{kind}\shell\open\command"), "", &format!("{quoted} \"%1\""))?;
        let configure = tr("Configurer avec RUSTY-RDC", "Configure with RUSTY-RDC");
        set(&format!(r"{kind}\shell\edit"), "", configure)?;
        set(&format!(r"{kind}\shell\edit"), "Icon", &program)?;
        set(
            &format!(r"{kind}\shell\edit\command"),
            "",
            &format!("{quoted} /edit \"%1\""),
        )?;
        set(&format!(r"{classes}\.rrdp"), "", FILE_KIND)?;
        set(&self.offered_for_rdp(), FILE_KIND, "")?;

        set(&capabilities, "ApplicationName", NAME)?;
        set(&capabilities, "ApplicationDescription", description)?;
        for extension in [".rdp", ".rrdp"] {
            set(&associations, extension, FILE_KIND)?;
        }
        set(&self.registered(), NAME, &capabilities)?;

        set(&entry, "DisplayName", NAME)?;
        set(&entry, "DisplayVersion", version)?;
        set(&entry, "DisplayIcon", &program)?;
        set(&entry, "Publisher", NAME)?;
        set(&entry, "InstallLocation", &self.folder.display().to_string())?;
        set(&entry, "UninstallString", &format!("{quoted} /uninstall"))?;
        for value in ["NoModify", "NoRepair"] {
            set_bytes(&entry, value, REG_DWORD.0, &1u32.to_le_bytes())?;
        }
        tell_explorer();
        Ok(())
    }
}

/// The page of the Windows settings where the user chooses what opens `.rdp` files.
/// It opens at once; the answer comes when the program may end.
pub fn choose_default_program() -> tokio::sync::oneshot::Receiver<()> {
    let page = format!("ms-settings:defaultapps?registeredAppUser={NAME}");
    crate::process::shell(w!("open"), HSTRING::from(page))
}

/// Whether `.rdp` files open with this program already.
pub fn opens_rdp_files() -> bool {
    let mut kind = [0u16; 128];
    let mut length = kind.len() as u32;
    // SAFETY: the buffer has the length given.
    let found = unsafe {
        AssocQueryStringW(
            ASSOCF_NONE,
            ASSOCSTR_PROGID,
            w!(".rdp"),
            None,
            Some(PWSTR(kind.as_mut_ptr())),
            &mut length,
        )
    };
    let end = kind.iter().position(|unit| *unit == 0).unwrap_or(kind.len());
    found.is_ok() && String::from_utf16_lossy(&kind[..end]) == FILE_KIND
}

pub(crate) fn known_folder(id: &GUID) -> io::Result<PathBuf> {
    // SAFETY: the returned string is null-terminated and ours to free once copied.
    unsafe {
        let path = SHGetKnownFolderPath(id, KF_FLAG_CREATE, None)?;
        let text = path.to_string();
        CoTaskMemFree(Some(path.0.cast()));
        Ok(text.map_err(io::Error::other)?.into())
    }
}

/// On a thread of its own, for the COM apartment.
fn shortcut(place: &Path, program: &Path) -> io::Result<()> {
    let (place, program) = (HSTRING::from(place), HSTRING::from(program));
    let write = move || -> windows::core::Result<()> {
        // SAFETY: balanced below, after the last COM object is gone. Every string outlives its call.
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
            let written = (|| {
                let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
                link.SetPath(&program)?;
                link.cast::<IPersistFile>()?.Save(&place, true)
            })();
            CoUninitialize();
            written
        }
    };
    let written = std::thread::spawn(write).join();
    Ok(written.map_err(|_| io::Error::other("the shortcut thread stopped"))??)
}

/// Explorer reads the icons again.
fn tell_explorer() {
    // SAFETY: this event has no items.
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
}

/// The empty name is the default value of the key.
fn set(key: &str, name: &str, text: &str) -> io::Result<()> {
    let bytes: Vec<u8> = text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
    set_bytes(key, name, REG_SZ.0, &bytes)
}

fn set_bytes(key: &str, name: &str, kind: u32, bytes: &[u8]) -> io::Result<()> {
    let (key, name) = (HSTRING::from(key), HSTRING::from(name));
    // SAFETY: the data has the length given.
    let status = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            &key,
            &name,
            kind,
            Some(bytes.as_ptr().cast()),
            bytes.len() as u32,
        )
    };
    done(status)
}

fn delete_key(key: &str) -> io::Result<()> {
    // SAFETY: a plain call. Only our own keys are given to it.
    done(unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(key)) })
}

fn delete_value(key: &str, name: &str) -> io::Result<()> {
    // SAFETY: a plain call.
    done(unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &HSTRING::from(name)) })
}

fn done(status: WIN32_ERROR) -> io::Result<()> {
    if status == ERROR_FILE_NOT_FOUND {
        return Ok(());
    }
    Ok(status.ok()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Nothing outside of a folder and a key of its own.
    struct Test {
        installation: Installation,
        _folder: tempfile::TempDir,
    }

    impl Test {
        fn new(name: &str) -> Self {
            let folder = tempfile::tempdir().unwrap();
            let start_menu = folder.path().join("menu");
            fs::create_dir(&start_menu).unwrap();
            Self {
                installation: Installation {
                    folder: folder.path().join("programs").join(NAME),
                    start_menu,
                    software: format!(r"Software\RustyRDC-test-{}-{name}", std::process::id()),
                },
                _folder: folder,
            }
        }

        fn read(&self, key: &str, name: &str) -> Option<String> {
            registry::string(&format!(r"{}\{key}", self.installation.software), name)
        }
    }

    impl Drop for Test {
        fn drop(&mut self) {
            _ = delete_key(&self.installation.software);
        }
    }

    #[test]
    fn installs_twice_and_leaves_nothing_behind() {
        let test = Test::new("install");
        let source = test._folder.path().join("downloaded.exe");
        fs::write(&source, "first").unwrap();
        test.installation.install(&source, "1.0.0").unwrap();
        fs::write(&source, "second").unwrap();
        test.installation.install(&source, "1.1.0").unwrap();
        let program = test.installation.program();
        assert_eq!(fs::read_to_string(&program).unwrap(), "second");
        assert!(test.installation.shortcut().exists());
        assert!(!test.installation.is_running());

        let program = program.display().to_string();
        assert_eq!(test.read(r"Classes\.rrdp", "").as_deref(), Some(FILE_KIND));
        assert_eq!(
            test.read(&format!(r"Classes\{FILE_KIND}\shell\open\command"), ""),
            Some(format!("\"{program}\" \"%1\""))
        );
        assert_eq!(
            test.read(&format!(r"Classes\{FILE_KIND}\shell\edit\command"), ""),
            Some(format!("\"{program}\" /edit \"%1\""))
        );
        assert!(test.read(&format!(r"Classes\{FILE_KIND}\shell\edit"), "").is_some());
        assert_eq!(
            test.read(&format!(r"Classes\{FILE_KIND}\DefaultIcon"), ""),
            Some(format!("{program},-2"))
        );
        // Offered, without taking the files from the program the user has.
        assert_eq!(
            test.read(r"Classes\.rdp\OpenWithProgids", FILE_KIND).as_deref(),
            Some("")
        );
        assert_eq!(test.read(r"Classes\.rdp", ""), None);
        let version = || registry::string(&test.installation.entry(), "DisplayVersion");
        assert_eq!(version().as_deref(), Some("1.1.0"));
        test.installation.refresh("1.2.0").unwrap();
        assert_eq!(version().as_deref(), Some("1.2.0"));

        test.installation.uninstall().unwrap();
        assert!(!test.installation.folder.exists() && !test.installation.shortcut().exists());
        assert_eq!(test.read(r"Classes\.rrdp", ""), None);
        assert_eq!(test.read(r"Classes\.rdp\OpenWithProgids", FILE_KIND), None);
        assert_eq!(test.read("RegisteredApplications", NAME), None);
        assert_eq!(version(), None);
        // From a second window of the settings.
        test.installation.uninstall().unwrap();
    }

    #[test]
    fn an_extension_taken_by_another_program_stays_its_own() {
        let test = Test::new("taken");
        let key = format!(r"{}\Classes\.rrdp", test.installation.software);
        set(&key, "", "Another.Program").unwrap();
        test.installation.uninstall().unwrap();
        assert_eq!(registry::string(&key, "").as_deref(), Some("Another.Program"));
    }
}
