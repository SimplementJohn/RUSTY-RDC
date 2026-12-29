//! The file dialogs of the desktop, through its portal. The answer comes later: nothing waits for it.

use std::path::{Path, PathBuf};

use ashpd::{
    WindowIdentifier,
    desktop::{
        ResponseError,
        file_chooser::{FileFilter, SelectedFiles},
    },
};

use crate::{Result, i18n::tr};

/// The extension of our files.
pub const OURS: &str = "rrdp";
/// The one of `mstsc`.
const WINDOWS: &str = "rdp";

/// `None` when cancelled.
pub async fn open_rdp(owner: isize, title: &'static str) -> Result<Option<PathBuf>> {
    let name = tr("Fichiers de connexion Bureau à distance", "Remote Desktop files");
    let files = open(owner, title, name, &[WINDOWS, OURS], false).await?;
    Ok(files.into_iter().next())
}

/// A picture for the logo of a server.
pub async fn open_image(owner: isize, title: &'static str) -> Result<Option<PathBuf>> {
    let kinds = ["png", "jpg", "jpeg", "ico", "bmp", "webp"];
    let files = open(owner, title, tr("Images", "Pictures"), &kinds, false).await?;
    Ok(files.into_iter().next())
}

/// Any file: private keys have no extension of their own.
pub async fn open_key(owner: isize, title: &'static str, current: Option<PathBuf>) -> Result<Option<PathBuf>> {
    let mut request = SelectedFiles::open_file()
        .identifier(identifier(owner))
        .title(title)
        .modal(true);
    if let Some(folder) = current
        .as_deref()
        .and_then(Path::parent)
        .filter(|folder| folder.is_absolute())
    {
        request = request.current_folder(folder)?;
    }
    let files = paths(request.send().await.and_then(|request| request.response()))?;
    Ok(files.into_iter().next())
}

/// Any files. Empty when cancelled.
pub async fn open_files(owner: isize, title: &'static str) -> Result<Vec<PathBuf>> {
    let request = SelectedFiles::open_file()
        .identifier(identifier(owner))
        .title(title)
        .modal(true)
        .multiple(true);
    paths(request.send().await.and_then(|request| request.response()))
}

/// The lists of other programs, or connection files. Empty when cancelled.
pub async fn open_lists(owner: isize, title: &'static str) -> Result<Vec<PathBuf>> {
    let name = tr("Listes de serveurs", "Lists of servers");
    open(owner, title, name, &["rdg", "xml", "csv", WINDOWS, OURS], true).await
}

/// Both kinds of files: the one the user types, else that of Windows.
pub async fn save_rdp(owner: isize, title: &'static str, suggested: Option<PathBuf>) -> Result<Option<PathBuf>> {
    save(owner, title, suggested, &[WINDOWS, OURS]).await
}

/// What only our files can hold, such as several computers. The answer always has our extension.
pub async fn save_group(owner: isize, title: &'static str, suggested: Option<PathBuf>) -> Result<Option<PathBuf>> {
    save(owner, title, suggested, &[OURS]).await
}

/// For `mstsc`. The answer always has its extension.
pub async fn save_for_windows(
    owner: isize,
    title: &'static str,
    suggested: Option<PathBuf>,
) -> Result<Option<PathBuf>> {
    save(owner, title, suggested, &[WINDOWS]).await
}

fn identifier(owner: isize) -> Option<WindowIdentifier> {
    super::x11::window(owner).map(|window| WindowIdentifier::from_xid(window.into()))
}

fn filter(name: &str, extensions: &[&str]) -> FileFilter {
    extensions.iter().fold(FileFilter::new(name), |filter, extension| {
        // The portal tells `a` from `A`.
        let either: String = extension
            .chars()
            .map(|letter| format!("[{}{}]", letter, letter.to_ascii_uppercase()))
            .collect();
        filter.glob(&format!("*.{either}"))
    })
}

async fn open(owner: isize, title: &str, name: &str, extensions: &[&str], several: bool) -> Result<Vec<PathBuf>> {
    let request = SelectedFiles::open_file()
        .identifier(identifier(owner))
        .title(title)
        .modal(true)
        .multiple(several)
        .filter(filter(name, extensions));
    paths(request.send().await.and_then(|request| request.response()))
}

async fn save(owner: isize, title: &str, suggested: Option<PathBuf>, extensions: &[&str]) -> Result<Option<PathBuf>> {
    let name = tr("Fichiers de connexion Bureau à distance", "Remote Desktop files");
    let mut request = SelectedFiles::save_file()
        .identifier(identifier(owner))
        .title(title)
        .modal(true)
        .filter(filter(name, extensions));
    if let Some(suggested) = &suggested {
        let file = suggested.file_name().map(|name| name.to_string_lossy().into_owned());
        request = request.current_name(file.as_deref());
        if let Some(folder) = suggested.parent().filter(|folder| folder.is_absolute()) {
            request = request.current_folder(folder)?;
        }
    }
    let chosen = paths(request.send().await.and_then(|request| request.response()))?;
    let Some(chosen) = chosen.into_iter().next() else {
        return Ok(None);
    };
    let wanted = with_extension(&chosen, extensions);
    // The portal asked before replacing the name the user typed, not this one.
    if wanted != chosen && wanted.exists() {
        return Err(ashpd::Error::from(std::io::Error::from(
            std::io::ErrorKind::AlreadyExists,
        )));
    }
    Ok(Some(wanted))
}

/// The first one, unless the file has one of them.
fn with_extension(path: &Path, extensions: &[&str]) -> PathBuf {
    let has = |extension: &&str| path.extension().is_some_and(|end| end.eq_ignore_ascii_case(extension));
    if extensions.iter().any(has) {
        return path.to_owned();
    }
    let mut name = path.as_os_str().to_owned();
    name.push(".");
    name.push(extensions[0]);
    name.into()
}

fn paths(answer: Result<SelectedFiles>) -> Result<Vec<PathBuf>> {
    match answer {
        Ok(files) => Ok(files.uris().iter().filter_map(|uri| path(uri.as_str())).collect()),
        Err(ashpd::Error::Response(ResponseError::Cancelled)) => Ok(Vec::new()),
        Err(error) => Err(error),
    }
}

/// Of `file:///home/alice/a%20b.rdp`.
fn path(uri: &str) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStringExt as _;
    let mut rest = uri.strip_prefix("file://")?.bytes();
    let mut bytes = Vec::new();
    while let Some(byte) = rest.next() {
        if byte == b'%' {
            let digit = |byte: u8| char::from(byte).to_digit(16);
            let (high, low) = (digit(rest.next()?)?, digit(rest.next()?)?);
            bytes.push((high * 16 + low) as u8);
        } else {
            bytes.push(byte);
        }
    }
    let path = PathBuf::from(std::ffi::OsString::from_vec(bytes));
    path.is_absolute().then_some(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_gets_its_extension_once() {
        let named = |name: &str, extensions: &[&str]| with_extension(Path::new(name), extensions);
        assert_eq!(named("/a/Paris", &[OURS]), Path::new("/a/Paris.rrdp"));
        assert_eq!(named("/a/Paris.RRDP", &[OURS]), Path::new("/a/Paris.RRDP"));
        assert_eq!(
            named("/a/srv.example", &[WINDOWS, OURS]),
            Path::new("/a/srv.example.rdp")
        );
        assert_eq!(named("/a/Paris.rrdp", &[WINDOWS, OURS]), Path::new("/a/Paris.rrdp"));
    }

    #[test]
    fn an_address_of_a_file_is_its_path() {
        assert_eq!(path("file:///a/%C3%A9%20b.rdp"), Some("/a/é b.rdp".into()));
        assert_eq!(path("https://a.example/b"), None);
        assert_eq!(path("file:///a/%4"), None);
    }
}
