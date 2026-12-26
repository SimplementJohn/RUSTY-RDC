//! Common file dialogs, each on a thread of its own.
//!
//! The thread of the owner window must go on handling its messages meanwhile: the dialog disables its owner, and
//! Windows waits for the owner to take note. Never block that thread until the answer: await it.

use std::{
    os::windows::ffi::OsStringExt,
    path::{Path, PathBuf},
    thread,
};

use tokio::sync::oneshot;

use windows::{
    Win32::{
        Foundation::{ERROR_CANCELLED, HWND},
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoCreateInstance, CoInitializeEx,
            CoTaskMemFree, CoUninitialize,
        },
        UI::Shell::{
            Common::COMDLG_FILTERSPEC, FILEOPENDIALOGOPTIONS, FOLDERID_Documents, FOS_ALLOWMULTISELECT,
            FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FOS_NOCHANGEDIR, FOS_OVERWRITEPROMPT, FOS_PATHMUSTEXIST,
            FileOpenDialog, FileSaveDialog, IFileDialog, IFileOpenDialog, IShellItem, KF_FLAG_DEFAULT,
            SHCreateItemFromParsingName, SHGetKnownFolderItem, SIGDN_FILESYSPATH,
        },
    },
    core::{Error, HRESULT, HSTRING, Interface as _, PCWSTR, Result, w},
};

use crate::i18n::tr;

/// `None` when cancelled.
pub async fn open_rdp(owner: isize, title: &'static str) -> Result<Option<PathBuf>> {
    on_its_thread(move || show(owner, title, None, Kind::Open)).await
}

/// A picture for the logo of a server.
pub async fn open_image(owner: isize, title: &'static str) -> Result<Option<PathBuf>> {
    on_its_thread(move || show(owner, title, None, Kind::Image)).await
}

/// Any file: private keys have no extension of their own.
pub async fn open_key(owner: isize, title: &'static str, current: Option<PathBuf>) -> Result<Option<PathBuf>> {
    on_its_thread(move || show(owner, title, current.as_deref(), Kind::Key)).await
}

pub async fn save_rdp(owner: isize, title: &'static str, suggested: Option<PathBuf>) -> Result<Option<PathBuf>> {
    on_its_thread(move || show(owner, title, suggested.as_deref(), Kind::Save)).await
}

/// The extension of our files.
pub const OURS: &str = "rrdp";

/// The one of `mstsc`.
const WINDOWS: &str = "rdp";

/// What only our files can hold, such as several computers. The answer always has our extension.
pub async fn save_group(owner: isize, title: &'static str, suggested: Option<PathBuf>) -> Result<Option<PathBuf>> {
    on_its_thread(move || save_as(owner, title, suggested, Kind::Group, OURS)).await
}

/// For `mstsc`. The answer always has its extension.
pub async fn save_for_windows(
    owner: isize,
    title: &'static str,
    suggested: Option<PathBuf>,
) -> Result<Option<PathBuf>> {
    on_its_thread(move || save_as(owner, title, suggested, Kind::Windows, WINDOWS)).await
}

fn save_as(
    owner: isize,
    title: &str,
    suggested: Option<PathBuf>,
    kind: Kind,
    extension: &str,
) -> Result<Option<PathBuf>> {
    let mut suggested = suggested.map(|path| with_extension(path, extension));
    loop {
        let Some(chosen) = show(owner, title, suggested.as_deref(), kind)? else {
            return Ok(None);
        };
        let renamed = with_extension(chosen.clone(), extension);
        if renamed == chosen {
            return Ok(Some(chosen));
        }
        // Windows lets the user type another extension. Shown again, so that it asks before replacing a file.
        suggested = Some(renamed);
    }
}

fn with_extension(path: PathBuf, extension: &str) -> PathBuf {
    let has = |known: &str| path.extension().is_some_and(|end| end.eq_ignore_ascii_case(known));
    if has(extension) {
        path
    } else if has(OURS) || has(WINDOWS) {
        path.with_extension(extension)
    } else {
        // The dot may be a part of the name of a computer.
        let mut name = path.into_os_string();
        name.push(".");
        name.push(extension);
        name.into()
    }
}

/// The lists of other programs, or connection files. Empty when cancelled.
pub async fn open_lists(owner: isize, title: &'static str) -> Result<Vec<PathBuf>> {
    open_several(owner, title, Kind::Lists).await
}

/// Any files. Empty when cancelled.
pub async fn open_files(owner: isize, title: &'static str) -> Result<Vec<PathBuf>> {
    open_several(owner, title, Kind::Any).await
}

async fn open_several(owner: isize, title: &'static str, kind: Kind) -> Result<Vec<PathBuf>> {
    on_its_thread(move || {
        let _apartment = Apartment::enter()?;
        let dialog = create(title, None, kind)?.cast::<IFileOpenDialog>()?;
        // SAFETY: a null owner is allowed. The results are read once the dialog was accepted.
        unsafe {
            match dialog.Show(Some(HWND(owner as *mut _))) {
                Err(error) if error.code() == HRESULT::from_win32(ERROR_CANCELLED.0) => return Ok(Vec::new()),
                shown => shown?,
            }
            let chosen = dialog.GetResults()?;
            (0..chosen.GetCount()?)
                .map(|index| path(&chosen.GetItemAt(index)?))
                .collect()
        }
    })
    .await
}

#[derive(Clone, Copy)]
enum Kind {
    Any,
    Lists,
    Open,
    Image,
    Key,
    Save,
    Windows,
    Group,
}

/// The dialog needs a single-threaded apartment and runs its own message loop.
async fn on_its_thread<T: Send + 'static>(work: impl FnOnce() -> Result<T> + Send + 'static) -> Result<T> {
    let (answer, answered) = oneshot::channel();
    thread::Builder::new()
        .name("file-dialog".into())
        // Fails when nobody waits any more.
        .spawn(move || _ = answer.send(work()))
        .map_err(|_| Error::from_thread())?;
    // The thread only leaves without an answer when it panicked.
    answered
        .await
        .unwrap_or_else(|_| Err(Error::from_hresult(windows::Win32::Foundation::E_UNEXPECTED)))
}

fn show(owner: isize, title: &str, suggested: Option<&Path>, kind: Kind) -> Result<Option<PathBuf>> {
    let _apartment = Apartment::enter()?;
    let dialog = create(title, suggested, kind)?;
    // SAFETY: a null owner is allowed.
    match unsafe { dialog.Show(Some(HWND(owner as *mut _))) } {
        Err(error) if error.code() == HRESULT::from_win32(ERROR_CANCELLED.0) => Ok(None),
        Err(error) => Err(error),
        // SAFETY: the dialog was accepted, so it has a result.
        Ok(()) => path(&unsafe { dialog.GetResult() }?).map(Some),
    }
}

struct Apartment;

impl Apartment {
    fn enter() -> Result<Self> {
        // SAFETY: balanced by the drop, on the same thread.
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) }.ok()?;
        Ok(Self)
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: every COM object of this thread is declared after the apartment, hence dropped before it.
        unsafe { CoUninitialize() };
    }
}

fn create(title: &str, suggested: Option<&Path>, kind: Kind) -> Result<IFileDialog> {
    let every = (tr("Tous les fichiers (*.*)", "All files (*.*)"), w!("*.*"));
    let ours = (
        tr("Fichiers RUSTY-RDC (*.rrdp)", "RUSTY-RDC files (*.rrdp)"),
        w!("*.rrdp"),
    );
    let windows = (tr("Fichiers RDP (*.rdp)", "RDP files (*.rdp)"), w!("*.rdp"));
    let filters = match kind {
        Kind::Open => vec![
            (
                tr(
                    "Fichiers de connexion (*.rdp, *.rrdp)",
                    "Connection files (*.rdp, *.rrdp)",
                ),
                w!("*.rdp;*.rrdp"),
            ),
            every,
        ],
        Kind::Lists => vec![
            (
                tr(
                    "Listes de serveurs (*.rdg, *.xml, *.csv, *.rdp, *.rrdp)",
                    "Lists of servers (*.rdg, *.xml, *.csv, *.rdp, *.rrdp)",
                ),
                w!("*.rdg;*.xml;*.csv;*.rdp;*.rrdp"),
            ),
            every,
        ],
        Kind::Image => vec![(
            tr("Images (*.png, *.jpg, *.ico)", "Pictures (*.png, *.jpg, *.ico)"),
            w!("*.png;*.jpg;*.jpeg;*.ico"),
        )],
        Kind::Key | Kind::Any => vec![every],
        Kind::Group => vec![ours],
        Kind::Windows => vec![windows],
        // The same content. Windows opens the second with RUSTY-RDC once it is installed.
        Kind::Save => vec![windows, ours, every],
    };
    // They must live as long as the filters.
    let names: Vec<_> = filters.iter().map(|(name, _)| HSTRING::from(*name)).collect();
    let filters: Vec<_> = names
        .iter()
        .zip(&filters)
        .map(|(name, (_, pattern))| COMDLG_FILTERSPEC {
            pszName: PCWSTR(name.as_ptr()),
            pszSpec: *pattern,
        })
        .collect();
    let is_ours = suggested.is_some_and(|path| path.extension().is_some_and(|end| end.eq_ignore_ascii_case("rrdp")));
    // SAFETY: COM is initialised, and every string outlives the call it is given to.
    unsafe {
        let dialog: IFileDialog = CoCreateInstance(
            match kind {
                Kind::Any | Kind::Open | Kind::Image | Kind::Key | Kind::Lists => &FileOpenDialog,
                Kind::Save | Kind::Windows | Kind::Group => &FileSaveDialog,
            },
            None,
            CLSCTX_INPROC_SERVER,
        )?;
        dialog.SetOptions(dialog.GetOptions()? | options(kind))?;
        dialog.SetFileTypes(&filters)?;
        if matches!(kind, Kind::Any | Kind::Image | Kind::Key | Kind::Lists) {
            // Several extensions, or none: nothing to add.
        } else if matches!(kind, Kind::Group) {
            dialog.SetDefaultExtension(w!("rrdp"))?;
        } else if is_ours && matches!(kind, Kind::Save) {
            dialog.SetFileTypeIndex(2)?;
            dialog.SetDefaultExtension(w!("rrdp"))?;
        } else {
            dialog.SetDefaultExtension(w!("rdp"))?;
        }
        dialog.SetTitle(&HSTRING::from(title))?;
        // Only a preference: the dialog opens without it.
        if let Ok(documents) = SHGetKnownFolderItem::<IShellItem>(&FOLDERID_Documents, KF_FLAG_DEFAULT, None) {
            _ = dialog.SetDefaultFolder(&documents);
        }
        if let Some(suggested) = suggested {
            if let Some(folder) = suggested.parent().filter(|folder| !folder.as_os_str().is_empty())
                && let Ok(folder) = SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(folder), None)
            {
                _ = dialog.SetFolder(&folder);
            }
            if let Some(name) = suggested.file_name() {
                dialog.SetFileName(&HSTRING::from(name))?;
            }
        }
        Ok(dialog)
    }
}

fn options(kind: Kind) -> FILEOPENDIALOGOPTIONS {
    FOS_FORCEFILESYSTEM
        | FOS_NOCHANGEDIR
        | FOS_PATHMUSTEXIST
        | match kind {
            Kind::Open | Kind::Image | Kind::Key => FOS_FILEMUSTEXIST,
            Kind::Any | Kind::Lists => FOS_FILEMUSTEXIST | FOS_ALLOWMULTISELECT,
            Kind::Save | Kind::Windows | Kind::Group => FOS_OVERWRITEPROMPT,
        }
}

fn path(item: &IShellItem) -> Result<PathBuf> {
    // SAFETY: the returned string is null-terminated and ours to free once copied.
    unsafe {
        let name = item.GetDisplayName(SIGDN_FILESYSPATH)?;
        let path = std::ffi::OsString::from_wide(PCWSTR(name.0).as_wide()).into();
        CoTaskMemFree(Some(name.0.cast()));
        Ok(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_always_gets_the_extension_of_its_kind() {
        for (typed, kept) in [
            ("a/Paie.rrdp", "a/Paie.rrdp"),
            ("a/Paie.RRDP", "a/Paie.RRDP"),
            ("a/Paie.rdp", "a/Paie.rrdp"),
            ("a/srv.example", "a/srv.example.rrdp"),
            ("a/Paie", "a/Paie.rrdp"),
        ] {
            assert_eq!(with_extension(typed.into(), OURS), PathBuf::from(kept));
        }
        assert_eq!(
            with_extension("a/Paie.rrdp".into(), WINDOWS),
            PathBuf::from("a/Paie.rdp")
        );
    }

    /// What froze version 0.1.0: the dialog disables its owner, whose thread was waiting for the dialog.
    #[test]
    fn a_dialog_can_disable_its_owner() {
        use std::{
            future::Future,
            pin::pin,
            task::{Context, Poll, Waker},
            time::{Duration, Instant},
        };

        use windows::Win32::UI::WindowsAndMessaging::WS_OVERLAPPEDWINDOW;

        let window = crate::test_window::TestWindow::new(WS_OVERLAPPEDWINDOW);
        let owner = window.hwnd();
        let mut answer = pin!(on_its_thread(move || {
            crate::window::set_enabled(owner, false);
            crate::window::set_enabled(owner, true);
            Ok(5)
        }));
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if let Poll::Ready(answer) = answer.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
                assert_eq!(answer.unwrap(), 5);
                break;
            }
            assert!(
                Instant::now() < deadline,
                "the dialog and its owner wait for each other"
            );
            window.pump();
            thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn save_dialog_suggests_the_name_and_asks_before_overwriting() {
        let _apartment = Apartment::enter().unwrap();
        let folder = std::env::temp_dir();
        let dialog = create("Test", Some(&folder.join("server é.rdp")), Kind::Save).unwrap();
        // SAFETY: the dialog is alive; the string is copied and freed.
        unsafe {
            let name = dialog.GetFileName().unwrap();
            assert_eq!(name.to_string().unwrap(), "server é.rdp");
            CoTaskMemFree(Some(name.0.cast()));
            assert_eq!(
                path(&dialog.GetFolder().unwrap()).unwrap().canonicalize().unwrap(),
                folder.canonicalize().unwrap()
            );
            assert!(dialog.GetOptions().unwrap().contains(FOS_OVERWRITEPROMPT));
        }
    }

    #[test]
    fn open_dialog_wants_an_existing_file() {
        let _apartment = Apartment::enter().unwrap();
        let dialog = create("Test", None, Kind::Open).unwrap();
        // SAFETY: the dialog is alive.
        assert!(unsafe { dialog.GetOptions() }.unwrap().contains(FOS_FILEMUSTEXIST));
    }
}
