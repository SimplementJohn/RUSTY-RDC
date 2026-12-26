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
const OPENS: Duration = Duration::from_millis(2000);
/// Characters typed at once. The remote window looks for suggestions at each one, and a long text in one go may arrive in
/// parts.
const PIECE: usize = 8;
const BETWEEN: Duration = Duration::from_millis(25);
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
        self.type_and_press(command, &[ENTER], cx);
    }

    /// As [`Self::run`], as administrator: Windows asks the user there.
    pub fn run_as_administrator(&self, command: &'static str, cx: &mut App) {
        self.type_and_press(command, &[CTRL, SHIFT, ENTER], cx);
    }

    fn type_and_press(&self, command: &'static str, then: &'static [(bool, u8)], cx: &mut App) {
        // The session may end meanwhile.
        let session = std::rc::Rc::downgrade(&self.remote.read(cx).session);
        cx.spawn(async move |cx| {
            let Some(open) = session.upgrade() else { return };
            open.chord(&[WINDOWS, R]);
            drop(open);
            cx.background_executor().timer(OPENS).await;
            for piece in pieces(command) {
                let Some(session) = session.upgrade() else { return };
                if !session.text(piece) {
                    // Half a command is another command.
                    session.chord(&[ESCAPE]);
                    return log::warn!("the command was not sent to the remote computer");
                }
                drop(session);
                cx.background_executor().timer(BETWEEN).await;
            }
            cx.background_executor().timer(TYPED).await;
            if let Some(session) = session.upgrade() {
                session.chord(then);
            }
        })
        .detach();
    }
}

/// What is typed at once.
fn pieces(command: &str) -> impl Iterator<Item = &str> {
    let mut rest = command;
    std::iter::from_fn(move || {
        let end = rest.char_indices().nth(PIECE).map_or(rest.len(), |(end, _)| end);
        let (piece, after) = rest.split_at(end);
        rest = after;
        (!piece.is_empty()).then_some(piece)
    })
}

#[cfg(test)]
mod tests {
    use super::{PIECE, pieces};

    #[test]
    fn a_command_is_typed_whole_in_short_pieces() {
        for command in ["", "dir", "12345678", "shutdown /r /t 0", "é".repeat(20).as_str()] {
            assert_eq!(pieces(command).collect::<String>(), command);
            assert!(pieces(command).all(|piece| piece.chars().count() <= PIECE));
        }
    }
}
