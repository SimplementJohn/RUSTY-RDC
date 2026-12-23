//! This computer's drives, for the redirection list.

use windows::{
    Win32::{
        Foundation::{ERROR_SUCCESS, MAX_PATH},
        NetworkManagement::WNet::WNetGetConnectionW,
        Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW},
        System::{
            Diagnostics::Debug::{SEM_FAILCRITICALERRORS, SetThreadErrorMode, THREAD_ERROR_MODE},
            WindowsProgramming::DRIVE_REMOTE,
        },
    },
    core::{HSTRING, PWSTR},
};

/// Letter and volume label, in letter order. The label is empty when the volume has none, or no disc is inserted.
/// A network drive gives its share (`\\server\share`), known without contacting the server.
pub fn local() -> Vec<(char, String)> {
    let mut previous = THREAD_ERROR_MODE::default();
    // SAFETY: affects this thread only. Without it, an empty card reader may show "insert a disk".
    let changed = unsafe { SetThreadErrorMode(SEM_FAILCRITICALERRORS, Some(&mut previous)) }.is_ok();
    // SAFETY: no argument.
    let drives = letters(unsafe { GetLogicalDrives() })
        .map(|letter| (letter, label(letter)))
        .collect();
    if changed {
        // SAFETY: puts back the mode read above.
        _ = unsafe { SetThreadErrorMode(previous, None) };
    }
    drives
}

/// Bit 0 is A.
fn letters(mask: u32) -> impl Iterator<Item = char> {
    ('A'..='Z')
        .enumerate()
        .filter(move |(bit, _)| mask & (1 << bit) != 0)
        .map(|(_, letter)| letter)
}

fn label(letter: char) -> String {
    let root = HSTRING::from(format!("{letter}:\\"));
    // SAFETY: a null-terminated path; the type comes from the drive table, not from the server.
    if unsafe { GetDriveTypeW(&root) } == DRIVE_REMOTE {
        return share(letter).unwrap_or_default();
    }
    let mut name = [0; MAX_PATH as usize + 1];
    // SAFETY: the buffer is valid for its whole length.
    match unsafe { GetVolumeInformationW(&root, Some(&mut name), None, None, None, None) } {
        Ok(()) => text(&name),
        Err(_) => String::new(),
    }
}

fn share(letter: char) -> Option<String> {
    let mut name = [0; 1024];
    let mut length = name.len() as u32;
    // SAFETY: `length` is the size of the buffer.
    let status = unsafe {
        WNetGetConnectionW(
            &HSTRING::from(format!("{letter}:")),
            Some(PWSTR(name.as_mut_ptr())),
            &mut length,
        )
    };
    (status == ERROR_SUCCESS).then(|| text(&name))
}

fn text(buffer: &[u16]) -> String {
    let length = buffer.iter().position(|&unit| unit == 0).unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..length])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_follow_the_mask() {
        assert_eq!(letters(0b1101).collect::<String>(), "ACD");
        assert_eq!(letters(1 << 25).collect::<String>(), "Z");
        assert_eq!(letters(0).count(), 0);
    }

    #[test]
    fn the_system_drive_is_listed() {
        let system = std::env::var("SystemDrive").unwrap().chars().next().unwrap();
        assert!(local().iter().any(|(letter, _)| *letter == system));
    }
}
