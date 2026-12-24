//! What the user can ask of the remote computer. RDP has nothing for it: it goes through the keyboard, as the user would.

use std::time::Duration;

use gpui_kit::{App, SharedString};

use crate::SessionHandle;

const WINDOWS: (bool, u8) = (true, 0x5b);
const R: (bool, u8) = (false, 0x13);
const ENTER: (bool, u8) = (false, 0x1c);
const CTRL: (bool, u8) = (false, 0x1d);
const SHIFT: (bool, u8) = (false, 0x2a);
const ESCAPE: (bool, u8) = (false, 0x01);

/// For the "Run" window of the remote computer to open.
const OPENS: Duration = Duration::from_millis(1200);
/// For the text to be there before Enter.
const TYPED: Duration = Duration::from_millis(400);

impl SessionHandle {
    /// Of every window, now and later.
    pub fn set_title(&self, title: SharedString, cx: &mut App) {
        self.remote.update(cx, |remote, cx| remote.set_title(title, cx));
    }

    pub fn ctrl_alt_del(&self, cx: &App) {
        self.remote.read(cx).session.ctrl_alt_del();
    }

    pub fn task_manager(&self, cx: &App) {
        self.remote.read(cx).session.chord(&[CTRL, SHIFT, ESCAPE]);
    }

    /// In the "Run" window (Windows+R), with the rights of the remote user.
    pub fn run(&self, command: &'static str, cx: &mut App) {
        // The session may end meanwhile.
        let session = std::rc::Rc::downgrade(&self.remote.read(cx).session);
        cx.spawn(async move |cx| {
            let Some(open) = session.upgrade() else { return };
            open.chord(&[WINDOWS, R]);
            drop(open);
            cx.background_executor().timer(OPENS).await;
            let typed = session.upgrade().is_some_and(|session| session.text(command));
            if !typed {
                return log::warn!("the command was not sent to the remote computer");
            }
            cx.background_executor().timer(TYPED).await;
            if let Some(session) = session.upgrade() {
                session.chord(&[ENTER]);
            }
        })
        .detach();
    }
}
