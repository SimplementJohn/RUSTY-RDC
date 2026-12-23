//! Warnings and errors of our own crates, in `rusty-rdc.log` beside the settings. Libraries are left out: what they
//! write is not under our control and could hold private data.

use std::{
    fs::{self, File, OpenOptions},
    io::Write as _,
    path::Path,
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};

const MAX_BYTES: u64 = 1024 * 1024;
const OURS: [&str; 10] = [
    "app",
    "credentials",
    "dialogs",
    "engine",
    "launcher",
    "rdpfile",
    "session",
    "ui_kit",
    "updater",
    "win",
];

struct Log(Mutex<File>);

/// Without a file there is no log, and the program works the same.
pub fn start(folder: &Path) {
    let path = folder.join("rusty-rdc.log");
    let large = fs::metadata(&path).is_ok_and(|file| file.len() > MAX_BYTES);
    _ = fs::create_dir_all(folder);
    let file = OpenOptions::new()
        .create(true)
        .write(true)
        .append(!large)
        .truncate(large)
        .open(path);
    if let Ok(file) = file {
        // Fails when there is a logger already, in tests.
        if log::set_boxed_logger(Box::new(Log(Mutex::new(file)))).is_ok() {
            log::set_max_level(log::LevelFilter::Warn);
        }
    }
}

fn is_ours(target: &str) -> bool {
    OURS.contains(&target.split("::").next().unwrap_or_default())
}

impl log::Log for Log {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        metadata.level() <= log::Level::Warn && is_ours(metadata.target())
    }

    fn log(&self, record: &log::Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let seconds = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        if let Ok(mut file) = self.0.lock() {
            _ = writeln!(
                file,
                "{seconds} {} {}: {}",
                record.level(),
                record.target(),
                record.args()
            );
        }
    }

    fn flush(&self) {}
}

#[cfg(test)]
mod tests {
    #[test]
    fn libraries_are_left_out() {
        assert!(super::is_ours("engine::worker"));
        assert!(!super::is_ours("ironrdp_client::rdp"));
        assert!(!super::is_ours("sspi"));
    }
}
