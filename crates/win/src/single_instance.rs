//! One program for every session: a second start gives its command line to the first one, and ends.
//!
//! The first has a hidden window that takes the message. Windows lets only programs of the same desktop reach it, and
//! none with fewer rights: whoever can send a command line here could as well start the program with it.

use std::{cell::RefCell, rc::Rc};

use windows::{
    Win32::{
        Foundation::{CloseHandle, HANDLE, HWND, LPARAM, LRESULT, WAIT_ABANDONED, WAIT_OBJECT_0, WPARAM},
        System::{
            DataExchange::COPYDATASTRUCT,
            Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject},
        },
        UI::WindowsAndMessaging::{
            AllowSetForegroundWindow, CreateWindowExW, DefWindowProcW, DestroyWindow, FindWindowExW,
            GetWindowThreadProcessId, HWND_MESSAGE, RegisterClassW, SMTO_ABORTIFHUNG, SendMessageTimeoutW,
            WINDOW_EX_STYLE, WINDOW_STYLE, WM_COPYDATA, WNDCLASSW,
        },
    },
    core::{HSTRING, PCWSTR},
};

/// Of the message. Another number for another format.
const FORMAT: usize = 0x5244_4301;
/// Far more than Windows allows for a command line.
const MAX_BYTES: u32 = 256 * 1024;
const PATIENCE: u32 = 5000;

type Received = Rc<dyn Fn(Vec<String>)>;

thread_local! {
    static RECEIVED: RefCell<Option<Received>> = RefCell::default();
}

pub enum Start {
    /// Another program does it.
    Sent,
    /// This is the first one, or the other does not answer. `None`: the next starts will be on their own.
    Alone(Option<Receiver>),
}

/// Takes the command lines of later starts until it is dropped.
pub struct Receiver(HWND);

impl Drop for Receiver {
    fn drop(&mut self) {
        // SAFETY: created by this thread.
        _ = unsafe { DestroyWindow(self.0) };
        RECEIVED.set(None);
    }
}

/// `name`: of the program. `received` runs in the message loop of this thread, and must not use GPUI.
pub fn start(name: &str, arguments: &[String], received: impl Fn(Vec<String>) + 'static) -> Start {
    // Two starts at the same moment: the second waits until the first has its window.
    let _turn = Turn::wait(name);
    if send(name, arguments) {
        Start::Sent
    } else {
        Start::Alone(receive(name, received))
    }
}

struct Turn(HANDLE);

impl Turn {
    fn wait(name: &str) -> Option<Self> {
        let name = HSTRING::from(format!("Local\\{name}-start"));
        // SAFETY: the name ends with a NUL. The handle is closed by `drop`.
        unsafe {
            let mutex = CreateMutexW(None, false, &name).ok()?;
            let turn = WaitForSingleObject(mutex, PATIENCE);
            if turn == WAIT_OBJECT_0 || turn == WAIT_ABANDONED {
                return Some(Self(mutex));
            }
            _ = CloseHandle(mutex);
        }
        None
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        // SAFETY: owned by this thread since `wait`.
        unsafe {
            _ = ReleaseMutex(self.0);
            _ = CloseHandle(self.0);
        }
    }
}

fn send(name: &str, arguments: &[String]) -> bool {
    let class = HSTRING::from(name);
    // SAFETY: the class name ends with a NUL.
    let Ok(first) = (unsafe { FindWindowExW(Some(HWND_MESSAGE), None, &class, PCWSTR::null()) }) else {
        return false;
    };
    // No argument contains a NUL.
    let text: Vec<u16> = arguments
        .iter()
        .flat_map(|argument| argument.encode_utf16().chain([0]))
        .collect();
    let data = COPYDATASTRUCT {
        dwData: FORMAT,
        cbData: size_of_val(&text[..]) as u32,
        lpData: text.as_ptr().cast_mut().cast(),
    };
    let mut answer = 0;
    // SAFETY: `data` and the text it points to live until the call returns; Windows copies them for the other program.
    unsafe {
        let mut process = 0;
        GetWindowThreadProcessId(first, Some(&mut process));
        // The user started this one: the first may come to the front in its place.
        _ = AllowSetForegroundWindow(process);
        SendMessageTimeoutW(
            first,
            WM_COPYDATA,
            WPARAM(0),
            LPARAM(&raw const data as isize),
            SMTO_ABORTIFHUNG,
            PATIENCE,
            Some(&mut answer),
        );
    }
    answer == FORMAT
}

fn receive(name: &str, received: impl Fn(Vec<String>) + 'static) -> Option<Receiver> {
    let class = HSTRING::from(name);
    // SAFETY: the name lives during both calls, and the procedure as long as the process. Registering twice only fails.
    let window = unsafe {
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(procedure),
            lpszClassName: PCWSTR(class.as_ptr()),
            ..Default::default()
        });
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            &class,
            PCWSTR::null(),
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            None,
            None,
        )
    };
    let window = window.ok()?;
    RECEIVED.set(Some(Rc::new(received)));
    Some(Receiver(window))
}

unsafe extern "system" fn procedure(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if message != WM_COPYDATA {
        // SAFETY: forwards the message as received.
        return unsafe { DefWindowProcW(hwnd, message, wparam, lparam) };
    }
    // SAFETY: Windows gives a valid structure with this message, or null from a program that posts nonsense.
    let Some(data) = (unsafe { (lparam.0 as *const COPYDATASTRUCT).as_ref() }) else {
        return LRESULT(0);
    };
    let received = RECEIVED.try_with(|received| received.borrow().clone()).ok().flatten();
    let (Some(received), FORMAT, 0..=MAX_BYTES) = (received, data.dwData, data.cbData) else {
        return LRESULT(0);
    };
    let bytes = if data.lpData.is_null() {
        &[]
    } else {
        // SAFETY: Windows copied `cbData` bytes there, valid during this call.
        unsafe { std::slice::from_raw_parts(data.lpData.cast::<u8>(), data.cbData as usize) }
    };
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&pair| u16::from_le_bytes(pair))
        .collect();
    let mut arguments: Vec<String> = units.split(|unit| *unit == 0).map(String::from_utf16_lossy).collect();
    // After the last NUL.
    arguments.pop();
    received(arguments);
    LRESULT(FORMAT as isize)
}

#[cfg(test)]
mod tests {
    use std::{sync::mpsc, thread, time::Duration};

    use windows::Win32::UI::WindowsAndMessaging::{DispatchMessageW, MSG, PM_REMOVE, PeekMessageW};

    use super::*;

    #[test]
    fn a_second_start_gives_its_command_line_to_the_first() {
        let name = format!("RustyRdcTest-{}", std::process::id());
        let (sender, received) = mpsc::channel();
        let (stop, stopped) = mpsc::channel::<()>();
        let (ready, is_ready) = mpsc::channel();
        let first = thread::spawn({
            let name = name.clone();
            move || {
                let Start::Alone(Some(receiver)) = start(&name, &[], move |line| sender.send(line).unwrap()) else {
                    panic!("somebody else answers");
                };
                ready.send(()).unwrap();
                let mut message = MSG::default();
                while stopped.try_recv().is_err() {
                    // SAFETY: plain message loop.
                    unsafe {
                        while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                            DispatchMessageW(&message);
                        }
                    }
                    thread::sleep(Duration::from_millis(1));
                }
                drop(receiver);
            }
        });
        is_ready.recv().unwrap();
        for line in [
            vec![],
            vec!["C:\\dossier é\\a.rdp".to_owned(), String::new(), "/f".to_owned()],
        ] {
            assert!(matches!(start(&name, &line, |_| {}), Start::Sent));
            assert_eq!(received.recv().unwrap(), line);
        }
        stop.send(()).unwrap();
        first.join().unwrap();
        // Nobody is there any more.
        assert!(matches!(start(&name, &[], |_| {}), Start::Alone(Some(_))));
    }
}
