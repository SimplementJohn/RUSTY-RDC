//! Common file dialogs. They block: call them off the UI thread, with the owner's handle.

use std::{
    os::windows::ffi::OsStringExt,
    path::{Path, PathBuf},
    thread,
};

use windows::{
    Win32::{
        Foundation::HWND,
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoCreateInstance, CoInitializeEx,
            CoTaskMemFree, CoUninitialize,
        },
        UI::Shell::{
            Common::COMDLG_FILTERSPEC, FILEOPENDIALOGOPTIONS, FOLDERID_Documents, FOS_FILEMUSTEXIST,
            FOS_FORCEFILESYSTEM, FOS_NOCHANGEDIR, FOS_OVERWRITEPROMPT, FOS_PATHMUSTEXIST, FileOpenDialog,
            FileSaveDialog, IFileDialog, IShellItem, KF_FLAG_DEFAULT, SHCreateItemFromParsingName,
            SHGetKnownFolderItem, SIGDN_FILESYSPATH,
        },
    },
    core::{HSTRING, PCWSTR, Result, w},
};

use crate::locale;

/// `None` when cancelled.
pub fn open_rdp(owner: isize, title: &str) -> Option<PathBuf> {
    run(owner, title, None, Kind::Open)
}

pub fn save_rdp(owner: isize, title: &str, suggested: Option<&Path>) -> Option<PathBuf> {
    run(owner, title, suggested, Kind::Save)
}

#[derive(Clone, Copy)]
enum Kind {
    Open,
    Save,
}

/// A thread of its own: the dialog needs a single-threaded apartment, and the caller's pool threads are not.
fn run(owner: isize, title: &str, suggested: Option<&Path>, kind: Kind) -> Option<PathBuf> {
    thread::scope(|scope| {
        scope
            .spawn(|| {
                let _apartment = Apartment::enter().ok()?;
                let dialog = create(title, suggested, kind).ok()?;
                // SAFETY: a null owner is allowed. Fails when cancelled.
                unsafe { dialog.Show(Some(HWND(owner as *mut _))) }.ok()?;
                // SAFETY: the dialog was accepted, so it has a result.
                path(&unsafe { dialog.GetResult() }.ok()?).ok()
            })
            .join()
            .ok()?
    })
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
    let (rdp, every) = if locale::is_french() {
        (w!("Fichiers RDP (*.rdp)"), w!("Tous les fichiers (*.*)"))
    } else {
        (w!("RDP files (*.rdp)"), w!("All files (*.*)"))
    };
    let filters = [
        COMDLG_FILTERSPEC {
            pszName: rdp,
            pszSpec: w!("*.rdp"),
        },
        COMDLG_FILTERSPEC {
            pszName: every,
            pszSpec: w!("*.*"),
        },
    ];
    // SAFETY: COM is initialised, and every string outlives the call it is given to.
    unsafe {
        let dialog: IFileDialog = CoCreateInstance(
            match kind {
                Kind::Open => &FileOpenDialog,
                Kind::Save => &FileSaveDialog,
            },
            None,
            CLSCTX_INPROC_SERVER,
        )?;
        dialog.SetOptions(dialog.GetOptions()? | options(kind))?;
        dialog.SetFileTypes(&filters)?;
        dialog.SetDefaultExtension(w!("rdp"))?;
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
            Kind::Open => FOS_FILEMUSTEXIST,
            Kind::Save => FOS_OVERWRITEPROMPT,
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
