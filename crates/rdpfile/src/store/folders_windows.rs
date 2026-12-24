use std::{ffi::OsString, io, os::windows::ffi::OsStringExt as _, path::PathBuf};

use windows::{
    Win32::{
        System::Com::CoTaskMemFree,
        UI::Shell::{FOLDERID_Documents, FOLDERID_RoamingAppData, KF_FLAG_DEFAULT, SHGetKnownFolderPath},
    },
    core::GUID,
};

/// Ours, and the documents, where mstsc keeps its settings.
pub fn for_user() -> io::Result<(PathBuf, Option<PathBuf>)> {
    let folder = known_folder(&FOLDERID_RoamingAppData)?.join("RustyRDC");
    // Windows knows where Documents really is: it is often redirected to a server or to OneDrive.
    Ok((folder, known_folder(&FOLDERID_Documents).ok()))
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
