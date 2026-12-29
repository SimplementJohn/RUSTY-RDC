use std::{env, io, path::PathBuf};

/// Ours: `~/.config/rusty-rdc`. There is no mstsc to start from.
pub fn for_user() -> io::Result<(PathBuf, Option<PathBuf>)> {
    let absolute = |name: &str| env::var_os(name).map(PathBuf::from).filter(|path| path.is_absolute());
    let config = absolute("XDG_CONFIG_HOME").or_else(|| Some(absolute("HOME")?.join(".config")));
    let config = config.ok_or(io::ErrorKind::NotFound)?;
    Ok((config.join("rusty-rdc"), None))
}
