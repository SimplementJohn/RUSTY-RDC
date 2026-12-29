//! What our own crates tell, in `rusty-rdc.log` beside the settings. Libraries are left out: what they write is not
//! under our control and could hold private data.
//!
//! Computer and user names never reach the file: [`hide`] registers them, and addresses are recognised.

use std::{
    fs::{self, File, OpenOptions},
    io::{self, Write as _},
    net::{IpAddr, SocketAddr},
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock, PoisonError},
};

const NAME: &str = "rusty-rdc.log";
/// The one before.
const OLD_NAME: &str = "rusty-rdc.old.log";
const MAX_BYTES: u64 = 1024 * 1024;
const HIDDEN: &str = "***";
const OURS: [&str; 12] = [
    "app",
    "credentials",
    "dialogs",
    "engine",
    "launcher",
    "rdpfile",
    "session",
    "ssh",
    "terminal",
    "ui_kit",
    "updater",
    "win",
];

static LOG: OnceLock<Log> = OnceLock::new();
static PRIVATE: Mutex<Vec<String>> = Mutex::new(Vec::new());

struct Log {
    folder: PathBuf,
    file: Mutex<Open>,
}

struct Open {
    file: File,
    size: u64,
}

impl Open {
    fn new(folder: &Path) -> io::Result<Self> {
        let file = OpenOptions::new().create(true).append(true).open(folder.join(NAME))?;
        let size = file.metadata()?.len();
        Ok(Self { file, size })
    }

    fn write(&mut self, folder: &Path, line: &str) -> io::Result<()> {
        if self.size > MAX_BYTES {
            // Another running copy goes on in the old file until its own next change.
            _ = fs::rename(folder.join(NAME), folder.join(OLD_NAME));
            *self = Self::new(folder)?;
        }
        // One call for the whole line: two copies of the program may write at once.
        self.file.write_all(line.as_bytes())?;
        self.size += line.len() as u64;
        Ok(())
    }
}

/// Without a file there is no log, and the program works the same.
pub fn start(folder: &Path) {
    _ = fs::create_dir_all(folder);
    let Ok(file) = Open::new(folder) else { return };
    let log = Log {
        folder: folder.into(),
        file: Mutex::new(file),
    };
    if LOG.set(log).is_err() {
        return;
    }
    for name in ["COMPUTERNAME", "USERNAME", "USERDOMAIN"] {
        if let Ok(value) = std::env::var(name) {
            hide(&value);
        }
    }
    // Fails when there is a logger already, in tests.
    if let Some(log) = LOG.get()
        && log::set_logger(log).is_ok()
    {
        log::set_max_level(log::LevelFilter::Info);
    }
    std::panic::set_hook(Box::new(|panic| {
        let thread = std::thread::current();
        let place = panic.location().map(ToString::to_string).unwrap_or_default();
        // The text of a library may hold private data. Its place is enough to find it.
        let text = panic
            .location()
            .filter(|place| place.file().replace('\\', "/").starts_with("crates/"))
            .and_then(|_| panic.payload_as_str())
            .unwrap_or("(text of a library, left out)");
        log::error!("crash in thread {:?} at {place}: {text}", thread.name().unwrap_or("?"));
    }));
    win::process::on_crash(|code, offset| {
        // The lock may be held by the thread that failed.
        if let Some(log) = LOG.get()
            && let Ok(mut file) = log.file.try_lock()
        {
            let text = format!("crash: Windows code {code:#010x} at rusty-rdc+{offset:#x}");
            _ = file.write(&log.folder, &line("ERROR", "app", &text));
        }
    });
}

pub fn folder() -> Option<&'static Path> {
    LOG.get().map(|log| log.folder.as_path())
}

/// Keeps a computer or user name out of the log. `DOMAIN\user`, `user@domain` and `host:port` are taken apart,
/// and `server.company.example` also hides `server` and `company.example`.
pub fn hide(name: &str) {
    let mut private = PRIVATE.lock().unwrap_or_else(PoisonError::into_inner);
    let whole = name.trim().to_lowercase();
    let mut parts = vec![whole.as_str()];
    for part in whole.split(['\\', '@', ':']) {
        parts.push(part);
        // Addresses are recognised without a list.
        if part.parse::<IpAddr>().is_err()
            && let Some((computer, domain)) = part.split_once('.')
        {
            parts.extend([computer, domain]);
        }
    }
    for part in parts {
        // A number is a port. A single letter would hide half of the words around it.
        if part.chars().count() > 1 && part.parse::<u32>().is_err() && !private.iter().any(|name| name == part) {
            private.push(part.to_owned());
        }
    }
    // The longest first, or a part would break the whole.
    private.sort_by_key(|part| std::cmp::Reverse(part.len()));
}

fn without_names(text: &str) -> String {
    let private = PRIVATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut text = text.to_owned();
    for name in private.iter() {
        text = replace_word(&text, name);
    }
    text.split_inclusive(|character: char| character.is_whitespace() || "\"'()<>,;=/".contains(character))
        .map(|piece| {
            let word = piece
                .trim_end_matches(|character: char| character.is_whitespace() || "\"'()<>,;=/.:".contains(character));
            let bare = word.trim_matches(['[', ']']);
            let is_address = bare.parse::<IpAddr>().is_ok() || word.parse::<SocketAddr>().is_ok();
            if is_address {
                piece.replacen(word, HIDDEN, 1)
            } else {
                piece.to_owned()
            }
        })
        .collect()
}

/// Whatever the case, but not inside of a longer word.
fn replace_word(text: &str, name: &str) -> String {
    let lower: Vec<char> = text.chars().map(|c| c.to_lowercase().next().unwrap_or(c)).collect();
    let name: Vec<char> = name.chars().collect();
    let mut result = String::with_capacity(text.len());
    let mut index = 0;
    let characters: Vec<char> = text.chars().collect();
    while index < characters.len() {
        let end = index + name.len();
        let edge = |at: Option<usize>| at.and_then(|at| lower.get(at)).is_none_or(|c| !c.is_alphanumeric());
        if lower.get(index..end) == Some(&name[..]) && edge(index.checked_sub(1)) && edge(Some(end)) {
            result.push_str(HIDDEN);
            index = end;
        } else {
            result.push(characters[index]);
            index += 1;
        }
    }
    result
}

/// The process number tells two running copies apart.
fn line(level: &str, target: &str, text: &str) -> String {
    let text = without_names(text).replace(['\r', '\n'], " ");
    format!(
        "{} {level:<5} [{}] {target}: {text}\r\n",
        win::process::local_time(),
        std::process::id()
    )
}

fn is_ours(target: &str) -> bool {
    OURS.contains(&target.split("::").next().unwrap_or_default())
}

impl log::Log for Log {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        metadata.level() <= log::Level::Info && is_ours(metadata.target())
    }

    fn log(&self, record: &log::Record) {
        if self.enabled(record.metadata()) {
            let line = line(record.level().as_str(), record.target(), &record.args().to_string());
            let mut file = self.file.lock().unwrap_or_else(PoisonError::into_inner);
            _ = file.write(&self.folder, &line);
        }
    }

    fn flush(&self) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn libraries_are_left_out() {
        assert!(is_ours("engine::worker"));
        assert!(!is_ours("ironrdp_client::rdp"));
        assert!(!is_ours("sspi"));
    }

    #[test]
    fn names_and_addresses_are_left_out() {
        hide("Srv-Paris.contoso.example:3390");
        hide(r"ACME\alice");
        let line = line(
            "INFO",
            "app",
            "cannot reach SRV-PARIS.contoso.example:3390 (192.0.2.7:3389), [2001:db8::1] or 192.0.2.8. as acme\\Alice; \
             TERMSRV/srv-paris, dc.contoso.example\nend",
        );
        for private in ["paris", "contoso", "192.0", "2001", "alice", "acme"] {
            assert!(!line.to_lowercase().contains(private), "{private}: {line}");
        }
        assert!(line.contains("cannot reach") && line.ends_with("end\r\n"), "{line}");
        assert_eq!(line.lines().count(), 1);
        assert_eq!(without_names("alicea and malice, 12:30"), "alicea and malice, 12:30");
    }

    #[test]
    fn a_large_file_makes_room() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join(NAME), vec![b'x'; MAX_BYTES as usize + 1]).unwrap();
        let mut open = Open::new(folder.path()).unwrap();
        open.write(folder.path(), "first\r\n").unwrap();
        open.write(folder.path(), "second\r\n").unwrap();
        assert_eq!(
            fs::read_to_string(folder.path().join(NAME)).unwrap(),
            "first\r\nsecond\r\n"
        );
        assert!(folder.path().join(OLD_NAME).metadata().unwrap().len() > MAX_BYTES);
    }
}
