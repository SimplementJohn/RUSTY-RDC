//! What the menu of the dock types in the terminal of an SSH server.
//!
//! In the terminal, not beside it: the user sees what runs, and answers `sudo` and the questions of the program there.
//! `sh -c` so that it does not matter which shell the user has. A server without `sh`, such as a Windows or a switch, says
//! that it does not know the command.

use dock::Remote;

/// `$S`: what gives the rights of root, nothing when the user has them.
macro_rules! as_root {
    ($script:literal) => {
        concat!(
            r#"sh -c 'S=; [ "$(id -u)" = 0 ] || S=$(command -v sudo || command -v doas); "#,
            $script,
            "'"
        )
    };
}

const INFORMATION: &str = concat!(
    r#"sh -c '[ -r /etc/os-release ] && . /etc/os-release && echo "$PRETTY_NAME"; uname -srm; uptime; echo; df -h /; echo; "#,
    "command -v free >/dev/null && free -h'"
);
const PROCESSES: &str = "sh -c 'command -v htop >/dev/null && exec htop; exec top'";
/// Ctrl+C ends it.
const LOG: &str = as_root!(
    "command -v journalctl >/dev/null && exec $S journalctl -n 50 -f; \
     for f in /var/log/syslog /var/log/messages /var/log/system.log; do [ -e $f ] && exec $S tail -n 50 -f $f; done; \
     echo No log found"
);
/// Without the options that say yes to everything: each asks before it installs.
const UPDATE: &str = as_root!(
    "has() { command -v $1 >/dev/null; }; \
     if has apt-get; then $S apt-get update && $S apt-get upgrade; \
     elif has dnf; then $S dnf upgrade; \
     elif has yum; then $S yum update; \
     elif has zypper; then $S zypper refresh && $S zypper update; \
     elif has pacman; then $S pacman -Syu; \
     elif has apk; then $S apk update && $S apk upgrade -i; \
     elif has brew; then brew update && brew upgrade; \
     else echo No package manager found; fi"
);
const RESTART: &str = as_root!("exec $S reboot");
/// `poweroff` does not exist everywhere, and `shutdown` neither.
const SHUT_DOWN: &str = as_root!(
    "if command -v systemctl >/dev/null || [ -e /sbin/poweroff ]; then exec $S poweroff; fi; exec $S shutdown -h now"
);

/// `None` for what only a remote desktop can do, and for what takes no command.
pub(crate) fn command(action: Remote) -> Option<&'static str> {
    Some(match action {
        Remote::Information => INFORMATION,
        Remote::Processes => PROCESSES,
        Remote::Log => LOG,
        Remote::Update => UPDATE,
        Remote::Restart => RESTART,
        Remote::ShutDown => SHUT_DOWN,
        Remote::TaskManager
        | Remote::CtrlAltDel
        | Remote::Lock
        | Remote::Smooth
        | Remote::Reconnect
        | Remote::Files => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_are_one_line_in_one_pair_of_quotes() {
        for action in [
            Remote::Information,
            Remote::Processes,
            Remote::Log,
            Remote::Update,
            Remote::Restart,
            Remote::ShutDown,
        ] {
            let command = command(action).unwrap();
            assert!(command.is_ascii() && !command.contains(['\n', '\r', '\t']), "{command}");
            let inside = command.strip_prefix("sh -c '").and_then(|rest| rest.strip_suffix('\''));
            assert!(inside.is_some_and(|inside| !inside.contains('\'')), "{command}");
        }
        assert!(command(Remote::Lock).is_none() && command(Remote::Reconnect).is_none());
    }
}
