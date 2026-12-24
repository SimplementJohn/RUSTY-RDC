//! In the menu of the desktop, for the current user: no administrator rights.
//!
//! A package of the system (`.deb`) did that already, for everybody, and the system updates it. An AppImage is one file
//! that the user puts anywhere: it is copied to a place of its own.

use std::{
    fs, io,
    os::unix::fs::PermissionsExt as _,
    path::{Path, PathBuf},
    process::Stdio,
};

use tokio::sync::oneshot;

use super::{process::command, window::CLASS};

const DESKTOP: &str = include_str!("../../../../packaging/linux/rusty-rdc.desktop");
const KINDS: &str = include_str!("../../../../packaging/linux/rusty-rdc.xml");
const LOGO: &[u8] = include_bytes!("../../../app/assets/icon/rusty-rdc-256.png");
const FILE_LOGO: &[u8] = include_bytes!("../../../app/assets/icon/connection-file.svg");
const RDP: &str = "application/x-rdp";

/// Where everything goes. The tests have their own.
pub struct Installation {
    /// `~/.local/share`
    data: PathBuf,
}

/// The program is a file of the system.
pub fn is_packaged() -> bool {
    std::env::current_exe().is_ok_and(|program| program.starts_with("/usr"))
}

/// The AppImage this program runs from.
pub fn app_image() -> Option<PathBuf> {
    // Checked: a program started by an AppImage inherits its variables.
    let inside = PathBuf::from(std::env::var_os("APPDIR")?);
    let is_ours = std::env::current_exe().is_ok_and(|program| program.starts_with(inside));
    is_ours
        .then(|| std::env::var_os("APPIMAGE").map(PathBuf::from))
        .flatten()
}

impl Installation {
    pub fn for_user() -> io::Result<Self> {
        let absolute = |name: &str| {
            std::env::var_os(name)
                .map(PathBuf::from)
                .filter(|path| path.is_absolute())
        };
        let data = absolute("XDG_DATA_HOME").or_else(|| Some(absolute("HOME")?.join(".local/share")));
        Ok(Self {
            data: data.ok_or(io::ErrorKind::NotFound)?,
        })
    }

    pub fn program(&self) -> PathBuf {
        self.data.join("rusty-rdc/RUSTY-RDC.AppImage")
    }

    /// The running program is the installed one.
    pub fn is_running(&self) -> bool {
        let same = |a: &Path, b: &Path| Some(fs::canonicalize(a).ok()? == fs::canonicalize(b).ok()?);
        is_packaged() || app_image().is_some_and(|image| same(&image, &self.program()) == Some(true))
    }

    /// Also over an older one, even while it runs.
    pub fn install(&self, program: &Path, version: &str) -> io::Result<()> {
        let from = app_image().unwrap_or_else(|| program.to_owned());
        let target = self.program();
        fs::create_dir_all(self.data.join("rusty-rdc"))?;
        // Beside, then over the old one, which goes on running.
        let staged = target.with_extension("new");
        fs::copy(from, &staged)?;
        fs::set_permissions(&staged, fs::Permissions::from_mode(0o755))?;
        fs::rename(&staged, &target)?;
        self.register(version)
    }

    /// The entry of the menu has every language.
    pub fn translate(&self, _: &str) -> io::Result<()> {
        Ok(())
    }

    /// What a new version brings to the menu.
    pub fn refresh(&self, version: &str) -> io::Result<()> {
        let marked = fs::read_to_string(self.entry()).unwrap_or_default();
        if is_packaged() || marked.lines().any(|line| line == mark(version)) {
            return Ok(());
        }
        self.register(version)
    }

    fn entry(&self) -> PathBuf {
        self.data.join("applications/rusty-rdc.desktop")
    }

    /// Every file but the program.
    fn files(&self, version: &str) -> [(PathBuf, Vec<u8>); 4] {
        let program = quoted(&self.program().to_string_lossy());
        let entry = DESKTOP.replace("Exec=rusty-rdc", &format!("Exec={program}"));
        [
            (self.entry(), format!("{entry}{}\n", mark(version)).into()),
            (self.data.join("mime/packages/rusty-rdc.xml"), KINDS.into()),
            (self.data.join("icons/hicolor/256x256/apps/rusty-rdc.png"), LOGO.into()),
            (
                self.data
                    .join("icons/hicolor/scalable/mimetypes/application-x-rrdp.svg"),
                FILE_LOGO.into(),
            ),
        ]
    }

    fn register(&self, version: &str) -> io::Result<()> {
        for (path, bytes) in self.files(version) {
            if let Some(folder) = path.parent() {
                fs::create_dir_all(folder)?;
            }
            fs::write(path, bytes)?;
        }
        self.tell_desktop();
        Ok(())
    }

    /// The desktop reads the menu and the kinds of files again. Without these programs, it does at the next sign-in.
    fn tell_desktop(&self) {
        for (program, folder) in [
            ("update-desktop-database", "applications"),
            ("update-mime-database", "mime"),
        ] {
            _ = run(program, &[self.data.join(folder).as_os_str()]);
        }
    }

    /// The settings and the saved sign-ins of the user stay.
    pub fn uninstall(&self) -> io::Result<()> {
        if is_packaged() {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "sudo apt remove rusty-rdc",
            ));
        }
        for (path, _) in self.files("") {
            gone(fs::remove_file(path))?;
        }
        self.tell_desktop();
        gone(fs::remove_file(self.program()))
    }
}

fn gone(removed: io::Result<()>) -> io::Result<()> {
    match removed {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

fn mark(version: &str) -> String {
    format!("X-RustyRDC-Version={version}")
}

/// For the `Exec` line, which has its own rules on top of those of its file.
fn quoted(path: &str) -> String {
    let mut quoted = String::from('"');
    for character in path.chars() {
        match character {
            '"' | '`' | '$' => quoted.push_str("\\\\"),
            '\\' => quoted.push_str("\\\\\\"),
            '%' => quoted.push('%'),
            _ => {}
        }
        quoted.push(character);
    }
    quoted + "\""
}

fn run(program: &str, arguments: &[&std::ffi::OsStr]) -> Option<String> {
    let mut command = command(program);
    let output = command
        .args(arguments)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

/// Makes `.rdp` files open with this program. There is no page to choose it: this does it.
pub fn choose_default_program() -> oneshot::Receiver<()> {
    let (done, taken) = oneshot::channel();
    std::thread::spawn(move || {
        let entry = format!("{CLASS}.desktop");
        if run("xdg-mime", &["default".as_ref(), entry.as_ref(), RDP.as_ref()]).is_none() {
            log::warn!("the desktop does not change what opens .rdp files");
        }
        _ = done.send(());
    });
    taken
}

/// Whether `.rdp` files open with this program already.
pub fn opens_rdp_files() -> bool {
    let entry = format!("{CLASS}.desktop");
    run("xdg-mime", &["query".as_ref(), "default".as_ref(), RDP.as_ref()]) == Some(entry)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installs_and_removes_every_file() {
        let folder = tempfile::tempdir().unwrap();
        let installation = Installation {
            data: folder.path().join("a b"),
        };
        let program = folder.path().join("given");
        fs::write(&program, "program").unwrap();
        installation.install(&program, "1.2.3").unwrap();
        installation.install(&program, "1.2.4").unwrap();
        assert_eq!(fs::read(installation.program()).unwrap(), b"program");
        let mode = fs::metadata(installation.program()).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o755);
        let entry = fs::read_to_string(installation.entry()).unwrap();
        let line = format!("Exec=\"{}\" %f", installation.program().display());
        assert!(entry.lines().any(|found| found == line), "{entry}");
        assert!(entry.ends_with("X-RustyRDC-Version=1.2.4\n"));
        installation.uninstall().unwrap();
        installation.uninstall().unwrap();
        assert!(installation.files("").iter().all(|(path, _)| !path.exists()));
        assert!(!installation.program().exists());
    }

    #[test]
    fn a_path_cannot_leave_its_quotes() {
        assert_eq!(quoted("/a b/100%"), "\"/a b/100%%\"");
        assert_eq!(quoted("/a\"$b"), "\"/a\\\\\"\\\\$b\"");
    }
}
