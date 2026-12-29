//! Facts about Windows and this process, for the log.

use std::{path::PathBuf, sync::OnceLock};

use tokio::sync::oneshot;
use windows::{
    Wdk::System::SystemServices::RtlGetVersion,
    Win32::{
        System::{
            Com::{COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize},
            Diagnostics::Debug::{EXCEPTION_POINTERS, SetUnhandledExceptionFilter},
            LibraryLoader::GetModuleHandleW,
            SystemInformation::{GetLocalTime, OSVERSIONINFOW},
        },
        UI::{
            Shell::{FOLDERID_Downloads, ShellExecuteW},
            WindowsAndMessaging::SW_SHOWNORMAL,
        },
    },
    core::{HSTRING, PCWSTR, w},
};

use crate::install::known_folder;

/// `2026-12-24 07:34:02.120`, in the user's time zone.
pub fn local_time() -> String {
    // SAFETY: no argument, no failure.
    let now = unsafe { GetLocalTime() };
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03}",
        now.wYear, now.wMonth, now.wDay, now.wHour, now.wMinute, now.wSecond, now.wMilliseconds
    )
}

/// `Windows 10.0.26100`.
pub fn system() -> String {
    format!("Windows {}", windows_version())
}

/// The real version: the usual functions hide it from programs without the right manifest.
fn windows_version() -> String {
    let mut version = OSVERSIONINFOW {
        dwOSVersionInfoSize: size_of::<OSVERSIONINFOW>() as u32,
        ..Default::default()
    };
    // SAFETY: the structure has its size.
    _ = unsafe { RtlGetVersion(&mut version) };
    format!(
        "{}.{}.{}",
        version.dwMajorVersion, version.dwMinorVersion, version.dwBuildNumber
    )
}

/// Where the user keeps what comes from elsewhere.
pub fn downloads() -> Option<PathBuf> {
    known_folder(&FOLDERID_Downloads).ok()
}

/// Opens a folder in the file manager of the user.
pub fn open_folder(folder: &std::path::Path) {
    if folder.is_dir() {
        // "explore" only opens folders: it never runs a program.
        drop(shell(w!("explore"), HSTRING::from(folder)));
    }
}

/// On a thread of its own: Windows handles messages meanwhile. On the thread of the windows, they would come back into
/// GPUI in the middle of an update, which ends the program.
///
/// The answer comes once Windows took it. The end of the program before that would stop it.
pub(crate) fn shell(verb: PCWSTR, target: HSTRING) -> oneshot::Receiver<()> {
    let (done, taken) = oneshot::channel();
    // A thread cannot take the pointer. SAFETY: a null-terminated constant.
    let verb = HSTRING::from_wide(unsafe { verb.as_wide() });
    let started = std::thread::Builder::new().name("shell".into()).spawn(move || {
        // SAFETY: balanced below, on the same thread. Every string is null-terminated.
        unsafe {
            let entered = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).is_ok();
            let result = ShellExecuteW(None, &verb, &target, None, None, SW_SHOWNORMAL);
            // Windows says so.
            if result.0 as usize <= 32 {
                log::warn!("Windows does not open it: {}", result.0 as usize);
            }
            if entered {
                CoUninitialize();
            }
        }
        // Fails when nobody waits.
        _ = done.send(());
    });
    if let Err(error) = started {
        log::warn!("no thread to open it: {error}");
    }
    taken
}

type OnCrash = fn(code: u32, offset: usize);
static ON_CRASH: OnceLock<OnCrash> = OnceLock::new();

/// Calls `tell` when the process is about to end on a fault, such as an invalid memory access, with the code of
/// Windows and the place in the program. Windows then goes on as usual. Only the first call counts.
pub fn on_crash(tell: OnCrash) {
    unsafe extern "system" fn filter(fault: *const EXCEPTION_POINTERS) -> i32 {
        const EXCEPTION_CONTINUE_SEARCH: i32 = 0;
        // SAFETY: Windows passes valid pointers, checked all the same.
        let record = unsafe { fault.as_ref().and_then(|fault| fault.ExceptionRecord.as_ref()) };
        if let (Some(record), Some(tell)) = (record, ON_CRASH.get()) {
            // SAFETY: a query about this program.
            let start = unsafe { GetModuleHandleW(None) }.map_or(0, |module| module.0 as usize);
            let place = record.ExceptionAddress as usize;
            tell(record.ExceptionCode.0 as u32, place.wrapping_sub(start));
        }
        EXCEPTION_CONTINUE_SEARCH
    }
    if ON_CRASH.set(tell).is_ok() {
        // SAFETY: the filter lives as long as the process.
        unsafe { SetUnhandledExceptionFilter(Some(filter)) };
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn time_and_version_are_readable() {
        let time = super::local_time();
        assert_eq!(time.len(), "2026-12-24 07:34:02.120".len());
        assert!(time.starts_with("20"));
        assert!(super::windows_version().starts_with("10.0."));
    }
}
