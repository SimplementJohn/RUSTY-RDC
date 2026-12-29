//! What the menu of the dock asks of a remote computer.

use dock::Remote;
use gpui_kit::*;
use ui_kit::i18n::tr;

use terminal::TerminalHandle;

use crate::{
    client::{Client, answer},
    shell, texts,
};

/// As administrator: Windows asks the remote user before it writes there. 15 stands for 60 pictures a second:
/// <https://learn.microsoft.com/troubleshoot/windows-server/remote/frame-rate-limited-to-30-fps>
const SMOOTH: &str = concat!(
    r#"reg add "HKLM\SYSTEM\CurrentControlSet\Control\Terminal Server\WinStations""#,
    " /v DWMFRAMEINTERVAL /t REG_DWORD /d 15 /f"
);

/// Without `/f`, nor a delay, which stands for it: a program with unsaved work can hold it back.
const RESTART: &str = "shutdown /r /t 0";
const SHUT_DOWN: &str = "shutdown /s /t 0";
const LOCK: &str = "rundll32 user32.dll,LockWorkStation";

/// The question before what cannot be taken back.
fn question(action: Remote) -> Option<&'static str> {
    Some(match action {
        Remote::Restart => tr(
            "Redémarrer «\u{a0}{}\u{a0}» ?\n\nToutes les personnes connectées à cet ordinateur seront déconnectées.",
            "Restart “{}”?\n\nEverybody connected to this computer will be disconnected.",
        ),
        Remote::ShutDown => tr(
            "Éteindre «\u{a0}{}\u{a0}» ?\n\nToutes les personnes connectées seront déconnectées. RUSTY-RDC ne peut pas \
             rallumer cet ordinateur : quelqu’un devra le faire sur place.",
            "Shut down “{}”?\n\nEverybody connected will be disconnected. RUSTY-RDC cannot turn this computer on \
             again: somebody will have to do it there.",
        ),
        Remote::Smooth => tr(
            "Autoriser 60 images par seconde sur «\u{a0}{}\u{a0}», au lieu de 30 ?\n\nUn réglage de cet ordinateur est \
             modifié (DWMFRAMEINTERVAL), pour toutes ses sessions. Windows y demande les droits d’administrateur : \
             acceptez dans la session. Redémarrez-le ensuite.",
            "Allow 60 pictures a second on “{}”, instead of 30?\n\nA setting of that computer changes \
             (DWMFRAMEINTERVAL), for all its sessions. Windows asks there for administrator rights: accept in the \
             session. Then restart it.",
        ),
        Remote::TaskManager
        | Remote::CtrlAltDel
        | Remote::Lock
        | Remote::Reconnect
        | Remote::Files
        | Remote::Information
        | Remote::Processes
        | Remote::Log
        // It asks by itself, once it knows what there is.
        | Remote::Update => return None,
    })
}

impl Client {
    pub(crate) fn ask_remote(&mut self, id: u64, action: Remote, cx: &mut Context<Self>) {
        let Some(open) = self.sessions.open.iter().find(|open| open.id == id) else {
            return;
        };
        let Some(question) = question(action) else {
            return self.do_remote(id, action, cx);
        };
        let name = if open.name.is_empty() { &open.host } else { &open.name };
        let text = question.replace("{}", name);
        let owner = open.handle.hwnd();
        let done = answer(cx, move |this: &mut Self, yes: Option<()>, cx| {
            if yes.is_some() {
                this.do_remote(id, action, cx);
            }
        });
        dialogs::confirm(owner, texts::title(), &text, done, cx);
    }

    /// In front, so that the user sees what happens.
    fn do_remote(&mut self, id: u64, action: Remote, cx: &mut Context<Self>) {
        // It may have ended while the question was there.
        let Some(open) = self.sessions.open.iter().find(|open| open.id == id) else {
            return;
        };
        if let Some(handle) = open.handle.ssh().cloned() {
            return self.do_in_shell(id, action, &handle, cx);
        }
        let Some(handle) = open.handle.rdp().filter(|_| open.connected).cloned() else {
            return;
        };
        self.switch_to(id, cx);
        match action {
            Remote::TaskManager => handle.task_manager(cx),
            Remote::CtrlAltDel => handle.ctrl_alt_del(cx),
            Remote::Lock => handle.run(LOCK, cx),
            Remote::Smooth => handle.run_as_administrator(SMOOTH, cx),
            Remote::Restart => handle.run(RESTART, cx),
            Remote::ShutDown => handle.run(SHUT_DOWN, cx),
            Remote::Reconnect
            | Remote::Files
            | Remote::Information
            | Remote::Processes
            | Remote::Log
            | Remote::Update => {}
        }
    }

    fn do_in_shell(&mut self, id: u64, action: Remote, handle: &TerminalHandle, cx: &mut Context<Self>) {
        let name = self.sessions.open.iter().find(|open| open.id == id).map(|open| {
            let name = if open.name.is_empty() { &open.host } else { &open.name };
            name.clone()
        });
        self.switch_to(id, cx);
        if action == Remote::Reconnect {
            return handle.reconnect(cx);
        }
        if action == Remote::Files {
            return handle.show_files(cx);
        }
        let Some(command) = shell::command(action) else { return };
        if !handle.run(command, cx) {
            let text = tr(
                "«\u{a0}{}\u{a0}» n’attend pas de commande : un programme, comme un éditeur, occupe le terminal, ou la \
                 connexion est perdue. Quittez-le ou reconnectez-vous, puis réessayez.",
                "“{}” does not wait for a command: a program such as an editor fills the terminal, or the connection is \
                 lost. Quit it or reconnect, then try again.",
            );
            self.tell(&text.replace("{}", &name.unwrap_or_default()), cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{LOCK, RESTART, Remote, SHUT_DOWN, SMOOTH, question};

    #[test]
    fn commands_fit_in_the_run_window() {
        for command in [LOCK, RESTART, SHUT_DOWN, SMOOTH] {
            assert!(command.len() < 259 && command.is_ascii(), "{command}");
        }
    }

    #[test]
    fn what_disturbs_others_is_asked_first() {
        ui_kit::i18n::set_french(false);
        for action in [Remote::Restart, Remote::ShutDown, Remote::Smooth] {
            assert!(question(action).unwrap().contains("{}"));
        }
        assert!(question(Remote::Lock).is_none());
    }
}
