//! What a session can get of the files of this computer.

/// The home folder in the settings of a connection, in the place of a letter. None of Windows: a file that names a drive
/// of another computer must not share it.
pub const HOME: char = '~';

pub fn local() -> Vec<(char, String)> {
    let home = std::env::var("HOME").ok().filter(|home| !home.is_empty());
    home.map(|home| (HOME, home)).into_iter().collect()
}
