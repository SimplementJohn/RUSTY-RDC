//! One running program for each user: later starts hand it their command line, through a socket only the user reaches.

use std::{
    fs,
    io::{self, Read as _, Write as _},
    os::unix::{
        fs::{MetadataExt as _, PermissionsExt as _},
        net::{UnixListener, UnixStream},
    },
    path::PathBuf,
    time::Duration,
};

/// Far more than a command line.
const MAX_BYTES: u64 = 256 * 1024;
const PATIENCE: Duration = Duration::from_secs(5);
const TAKEN: &[u8] = b"taken";

pub enum Start {
    /// Another program does it.
    Sent,
    /// This is the first one, or the other does not answer. `None`: the next starts will be on their own.
    Alone(Option<Receiver>),
}

/// Takes the command lines of later starts until it is dropped.
pub struct Receiver {
    socket: PathBuf,
    inode: u64,
}

impl Drop for Receiver {
    fn drop(&mut self) {
        // Another program may have its own there already.
        if fs::metadata(&self.socket).is_ok_and(|there| there.ino() == self.inode) {
            _ = fs::remove_file(&self.socket);
        }
    }
}

/// The folder belongs to the user, who alone can open it.
fn socket(name: &str) -> Option<PathBuf> {
    let folder = PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?);
    folder.is_absolute().then(|| folder.join(format!("{name}.sock")))
}

/// `name`: of the program. `received` runs in a thread of its own.
pub fn start(name: &str, arguments: &[String], received: impl Fn(Vec<String>) + Send + 'static) -> Start {
    let Some(socket) = socket(name) else {
        return Start::Alone(None);
    };
    match send(&socket, arguments) {
        Ok(()) => return Start::Sent,
        // Nobody listens any more: the program before ended badly.
        Err(error) if error.kind() == io::ErrorKind::ConnectionRefused => _ = fs::remove_file(&socket),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        // It is there but does not answer.
        Err(_) => return Start::Alone(None),
    }
    Start::Alone(listen(socket, received).ok())
}

fn send(socket: &PathBuf, arguments: &[String]) -> io::Result<()> {
    let mut stream = UnixStream::connect(socket)?;
    stream.set_read_timeout(Some(PATIENCE))?;
    stream.set_write_timeout(Some(PATIENCE))?;
    // An argument cannot hold a NUL.
    stream.write_all(arguments.join("\0").as_bytes())?;
    stream.shutdown(std::net::Shutdown::Write)?;
    let mut answer = Vec::new();
    stream.take(TAKEN.len() as u64).read_to_end(&mut answer)?;
    if answer == TAKEN {
        Ok(())
    } else {
        Err(io::ErrorKind::InvalidData.into())
    }
}

fn listen(socket: PathBuf, received: impl Fn(Vec<String>) + Send + 'static) -> io::Result<Receiver> {
    let listener = UnixListener::bind(&socket)?;
    fs::set_permissions(&socket, fs::Permissions::from_mode(0o600))?;
    let inode = fs::metadata(&socket)?.ino();
    std::thread::Builder::new().name("starts".into()).spawn(move || {
        for stream in listener.incoming().flatten() {
            if let Ok(arguments) = take(stream) {
                received(arguments);
            }
        }
    })?;
    Ok(Receiver { socket, inode })
}

fn take(mut stream: UnixStream) -> io::Result<Vec<String>> {
    stream.set_read_timeout(Some(PATIENCE))?;
    let mut line = String::new();
    (&stream).take(MAX_BYTES).read_to_string(&mut line)?;
    stream.write_all(TAKEN)?;
    Ok(line.split('\0').map(str::to_owned).collect())
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use super::*;

    #[test]
    fn a_later_start_hands_its_command_line_over() {
        let folder = tempfile::tempdir().unwrap();
        let socket = folder.path().join("test.sock");
        let (sender, lines) = mpsc::channel();
        let receiver = listen(socket.clone(), move |line| sender.send(line).unwrap()).unwrap();
        let line = ["/home/alice".to_owned(), "é à.rrdp".to_owned(), String::new()];
        send(&socket, &line).unwrap();
        assert_eq!(lines.recv_timeout(PATIENCE).unwrap(), line);
        drop(receiver);
        assert!(!socket.exists());
    }
}
