//! Windows lets a running program be renamed but not overwritten, so the new one takes its name.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

const EXTENSION: &str = if cfg!(windows) { "exe" } else { "AppImage" };

pub struct Paths {
    program: PathBuf,
    previous: PathBuf,
    staged: PathBuf,
}

impl Paths {
    /// Same folder, because a rename cannot cross volumes.
    pub fn beside(program: &Path) -> Self {
        let named = |step: &str| program.with_extension(format!("{step}.{EXTENSION}"));
        Self {
            program: program.to_owned(),
            previous: named("old"),
            staged: named("new"),
        }
    }
}

/// Puts a verified program in place of the running one, which goes on until it quits.
pub fn install(paths: &Paths, program: &[u8]) -> io::Result<()> {
    let mut staged = fs::File::create(&paths.staged)?;
    staged
        .write_all(program)
        .and_then(|()| staged.sync_all())
        .inspect_err(|_| {
            let _ = fs::remove_file(&paths.staged);
        })?;
    drop(staged);
    // Elsewhere than in Windows, a program is a file that is marked as one.
    #[cfg(unix)]
    fs::set_permissions(&paths.staged, fs::metadata(&paths.program)?.permissions())?;
    if paths.previous.exists() {
        fs::remove_file(&paths.previous)?;
    }
    fs::rename(&paths.program, &paths.previous)?;
    if let Err(error) = fs::rename(&paths.staged, &paths.program) {
        // Never leave the folder without a program.
        fs::rename(&paths.previous, &paths.program)?;
        let _ = fs::remove_file(&paths.staged);
        return Err(error);
    }
    Ok(())
}

/// Starts the program now in place. The caller quits right after.
pub fn restart(paths: &Paths) -> io::Result<()> {
    Command::new(&paths.program).spawn().map(drop)
}

/// At start: removes what the last update left. The old program may still be closing, then the next start does it.
pub fn clean_up(paths: &Paths) {
    let _ = fs::remove_file(&paths.previous);
    let _ = fs::remove_file(&paths.staged);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_new_program_takes_the_name_and_the_old_one_is_cleaned_up() {
        let folder = tempfile::tempdir().unwrap();
        let program = folder.path().join("rusty-rdc.exe");
        fs::write(&program, "old").unwrap();
        let paths = Paths::beside(&program);
        install(&paths, b"new").unwrap();
        assert_eq!(fs::read(&program).unwrap(), b"new");
        assert_eq!(fs::read(&paths.previous).unwrap(), b"old");
        // A second update before the clean-up works too.
        install(&paths, b"newer").unwrap();
        clean_up(&paths);
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 1);
        assert_eq!(fs::read(&program).unwrap(), b"newer");
    }

    #[test]
    fn a_failure_keeps_the_running_program() {
        let folder = tempfile::tempdir().unwrap();
        let program = folder.path().join("rusty-rdc.exe");
        fs::write(&program, "old").unwrap();
        let paths = Paths::beside(&program);
        // A folder in the way: the previous program cannot be set aside.
        fs::create_dir(&paths.previous).unwrap();
        assert!(install(&paths, b"new").is_err());
        assert_eq!(fs::read(&program).unwrap(), b"old");
    }
}
