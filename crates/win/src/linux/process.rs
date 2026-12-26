//! Facts about the system and this process, for the log.

use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::OnceLock,
    time::SystemTime,
};

/// `2026-12-24 07:34:02.120`, in the user's time zone.
pub fn local_time() -> String {
    let now = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default();
    let seconds = now.as_secs() as libc::time_t;
    // SAFETY: a structure of numbers and one pointer, for which 0 is valid.
    let mut parts: libc::tm = unsafe { std::mem::zeroed() };
    // SAFETY: both point to values of this function.
    unsafe { libc::localtime_r(&seconds, &mut parts) };
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03}",
        parts.tm_year + 1900,
        parts.tm_mon + 1,
        parts.tm_mday,
        parts.tm_hour,
        parts.tm_min,
        parts.tm_sec,
        now.subsec_millis()
    )
}

/// `Ubuntu 24.04`, `SteamOS`...
pub fn system() -> String {
    let release = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
    let name = release.lines().find_map(|line| line.strip_prefix("PRETTY_NAME="));
    name.map_or_else(|| "Linux".into(), |name| name.trim_matches('"').to_owned())
}

/// Where the user keeps what comes from elsewhere.
pub fn downloads() -> Option<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME")?);
    let settings = std::env::var_os("XDG_CONFIG_HOME").map_or_else(|| home.join(".config"), PathBuf::from);
    let named = std::fs::read_to_string(settings.join("user-dirs.dirs")).ok();
    let folder = named.and_then(|text| downloads_in(&text, &home));
    let folder = folder.unwrap_or_else(|| home.join("Downloads"));
    Some(if folder.is_dir() { folder } else { home })
}

/// Of the file that `xdg-user-dirs-update` writes.
fn downloads_in(settings: &str, home: &Path) -> Option<PathBuf> {
    let line = settings
        .lines()
        .find_map(|line| line.trim().strip_prefix("XDG_DOWNLOAD_DIR="));
    let value = line?.trim_matches('"');
    let folder = match value.strip_prefix("$HOME") {
        Some(inside) => home.join(inside.trim_start_matches('/')),
        None => value.into(),
    };
    folder.is_absolute().then_some(folder)
}

/// Opens a folder in the file manager of the user.
pub fn open_folder(folder: &Path) {
    if folder.is_dir() {
        open(folder.as_os_str());
    }
}

pub(crate) fn open(target: &std::ffi::OsStr) {
    let mut command = command("xdg-open");
    command.arg(target);
    command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    match command.spawn() {
        // Waits, or the finished program would stay in the list of the system.
        Ok(mut child) => _ = std::thread::spawn(move || child.wait()),
        Err(error) => log::warn!("the desktop does not open it: {:?}", error.kind()),
    }
}

const WAYLAND: &str = "WAYLAND_DISPLAY";

/// What [`prepare`] took from the environment, for the programs we start.
static LEFT_OUT: OnceLock<OsString> = OnceLock::new();

/// `xdg-open` and the like, with the environment the user gave us.
pub(crate) fn command(program: &str) -> Command {
    let mut command = Command::new(program);
    // An AppImage adds its own libraries: other programs must not take them.
    command.env_remove("LD_LIBRARY_PATH");
    if let Some(wayland) = LEFT_OUT.get() {
        command.env(WAYLAND, wayland);
    }
    command
}

/// The system keeps its own record of a crash: `coredumpctl`.
pub fn on_crash(_: fn(code: u32, offset: usize)) {}

/// The small screen of a Steam Deck without a desktop around: one window at a time, no window manager to speak of.
pub fn is_game_mode() -> bool {
    std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|desktop| desktop.eq_ignore_ascii_case("gamescope"))
        || std::env::var_os("GAMESCOPE_WAYLAND_DISPLAY").is_some()
}

/// What libraries read in the environment. For the start of the program: nothing else may be running yet.
///
/// # Safety
/// The program has one thread.
pub unsafe fn prepare() {
    let set_unless_there = |name: &str, value: &str| {
        if std::env::var_os(name).is_none() {
            // SAFETY: promised by the caller.
            unsafe { std::env::set_var(name, value) };
        }
    };
    // sspi would look for Kerberos servers with a DNS library that has known defects. Without a server to ask, it only
    // takes those of /etc/krb5.conf.
    set_unless_there("SSPI_DNS_URL", "none");
    // Wayland does not let a program place its windows, nor take every key: XWayland does.
    if std::env::var_os("DISPLAY").is_some()
        && let Some(wayland) = std::env::var_os(WAYLAND)
    {
        _ = LEFT_OUT.set(wayland);
        // SAFETY: promised by the caller.
        unsafe { std::env::remove_var(WAYLAND) };
    }
    if is_game_mode() {
        // 1280 x 800 on seven inches.
        set_unless_there("GPUI_X11_SCALE_FACTOR", "1.4");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_downloads_folder_is_the_one_the_user_chose() {
        let home = Path::new("/home/demo");
        let named = |text: &str| downloads_in(text, home);
        let text = "# made by a tool\nXDG_DOWNLOAD_DIR=\"$HOME/Téléchargements\"\n";
        assert_eq!(named(text), Some("/home/demo/Téléchargements".into()));
        assert_eq!(named("XDG_DOWNLOAD_DIR=\"/data/in\""), Some("/data/in".into()));
        assert_eq!(named("XDG_DOWNLOAD_DIR=\"in\""), None);
        assert_eq!(named(""), None);
    }
}
