//! The files of the other computer, over the connection of its terminal (SFTP).
//!
//! What arrives never stands under its own name before all of it is there, on neither side: it is written beside, then
//! takes its place. And the names come from the other computer: they never choose a folder of this one.

use std::{
    collections::HashSet,
    io,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicU32, Ordering},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use futures_util::{StreamExt as _, TryStreamExt as _, stream};
use russh::{ChannelMsg, client::Handle};
use russh_sftp::{
    client::{Config, SftpSession, error::Error, fs::Metadata},
    protocol::{FileAttributes, OpenFlags, SftpString, StatusCode},
};
use tokio::{
    io::{AsyncReadExt as _, AsyncWriteExt as _},
    runtime,
    sync::{mpsc, oneshot, watch},
    time::timeout,
};

use crate::session::Client;

const OPENS_IN: Duration = Duration::from_secs(20);
/// For one answer. On a slow line, several megabytes wait in front of it.
const ANSWERS_IN: u64 = 120;
const PIECE: usize = 128 * 1024;
/// On a slow line, each file mostly waits for answers: that many wait together.
const TOGETHER: usize = 16;
/// Pieces on their way at once. With those of 32 KB of the library, it fills the window of an OpenSSH server.
const ON_THE_WAY: usize = 64;
/// How often the progress is told.
const PACE: Duration = Duration::from_millis(100);
/// Of folders in folders, and of files in one transfer: a server could go on for ever.
const DEEPEST: usize = 64;
const MOST: usize = 200_000;
/// Links whose target is looked up, in one folder.
const LINKS: usize = 200;

/// On the other computer. Not always text.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct RemotePath(Vec<u8>);

impl RemotePath {
    /// Where the user arrives.
    pub fn home() -> Self {
        Self(b".".to_vec())
    }

    pub fn join(&self, name: &[u8]) -> Self {
        let mut path = self.0.clone();
        if !path.ends_with(b"/") {
            path.push(b'/');
        }
        path.extend_from_slice(name);
        Self(path)
    }

    /// `None` at the top.
    pub fn parent(&self) -> Option<Self> {
        let path = self.0.strip_suffix(b"/").unwrap_or(&self.0);
        let cut = path.iter().rposition(|byte| *byte == b'/')?;
        Some(Self(path[..cut.max(1)].to_vec()))
    }

    fn name(&self) -> &[u8] {
        self.0.rsplit(|byte| *byte == b'/').next().unwrap_or_default()
    }

    /// For the screen.
    pub fn shown(&self) -> String {
        shown(&self.0)
    }
}

impl From<&RemotePath> for SftpString {
    fn from(path: &RemotePath) -> Self {
        path.0.clone().into()
    }
}

/// Without what could make a name look like another one: control characters, and those that turn the text around.
fn shown(name: &[u8]) -> String {
    let turns = |c: char| matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
    let name = String::from_utf8_lossy(name);
    name.chars()
        .map(|c| if c.is_control() || turns(c) { '\u{fffd}' } else { c })
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub path: RemotePath,
    /// For the screen.
    pub name: String,
    pub is_folder: bool,
    pub size: u64,
}

#[derive(Clone, Debug)]
pub struct Folder {
    /// From the top.
    pub path: RemotePath,
    /// Folders first, then by name.
    pub entries: Vec<Entry>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileErrorKind {
    /// The server does not offer files.
    NotOffered,
    Denied,
    Missing,
    /// The connection is over, or does not answer.
    Lost,
    /// On this computer.
    Local,
    Other,
}

#[derive(Clone, Debug)]
pub struct FileError {
    pub kind: FileErrorKind,
    pub detail: String,
}

impl FileError {
    fn new(kind: FileErrorKind, detail: impl Into<String>) -> Self {
        Self {
            kind,
            detail: detail.into(),
        }
    }

    pub(crate) fn lost() -> Self {
        Self::new(FileErrorKind::Lost, "the connection is over")
    }
}

impl From<Error> for FileError {
    fn from(error: Error) -> Self {
        let kind = match &error {
            Error::Status(status) => match status.status_code {
                StatusCode::PermissionDenied => FileErrorKind::Denied,
                StatusCode::NoSuchFile => FileErrorKind::Missing,
                StatusCode::NoConnection | StatusCode::ConnectionLost => FileErrorKind::Lost,
                _ => FileErrorKind::Other,
            },
            Error::IO(_) | Error::Timeout | Error::UnexpectedBehavior(_) => FileErrorKind::Lost,
            _ => FileErrorKind::Other,
        };
        Self::new(kind, shown(error.to_string().as_bytes()))
    }
}

fn local(error: &io::Error) -> FileError {
    FileError::new(FileErrorKind::Local, error.to_string())
}

/// While data goes to the server or comes from it.
fn remote(error: &io::Error) -> FileError {
    let inner = error.get_ref().and_then(|inner| inner.downcast_ref::<Error>());
    inner.cloned().map_or_else(
        || FileError::new(FileErrorKind::Other, shown(error.to_string().as_bytes())),
        FileError::from,
    )
}

/// How a transfer goes. The last three end it.
#[derive(Clone, Debug)]
pub enum Progress {
    Working {
        /// Of the file, for the screen.
        name: String,
        done: u64,
        total: u64,
    },
    Done {
        files: usize,
        /// Links and special files, which are left out.
        skipped: usize,
        /// The folder of this computer, for what came here.
        place: Option<PathBuf>,
    },
    /// These are there already. Nothing was sent.
    Exist(Vec<String>),
    Failed {
        name: String,
        error: FileError,
    },
}

/// Dropping it stops: what is not complete is taken away.
pub struct Transfer {
    progress: mpsc::UnboundedReceiver<Progress>,
    stop: Arc<watch::Sender<()>>,
}

/// Ends a transfer from elsewhere: [`Transfer::next`] then gives `None`, once what is not complete is taken away.
pub struct Stop(Arc<watch::Sender<()>>);

impl Stop {
    pub fn now(self) {
        self.0.send_replace(());
    }
}

impl Transfer {
    /// `None` after the end. From any executor.
    // Not a public field: a closure would take that one alone, and drop the rest.
    pub async fn next(&mut self) -> Option<Progress> {
        self.progress.recv().await
    }

    pub fn stop(&self) -> Stop {
        Stop(self.stop.clone())
    }
}

/// Asks the connection for a channel of its own.
pub(crate) type Door = oneshot::Sender<Result<Files, FileError>>;

/// Usable from any executor. It ends with the connection.
#[derive(Clone)]
pub struct Files {
    sftp: Arc<SftpSession>,
    runtime: runtime::Handle,
}

/// Opens the doors that are asked for, as long as the connection lives.
pub(crate) async fn serve(
    handle: &Handle<Client>,
    mut doors: mpsc::UnboundedReceiver<Door>,
) -> std::convert::Infallible {
    while let Some(door) = doors.recv().await {
        let files = timeout(OPENS_IN, open(handle)).await;
        let late = || Err(FileError::new(FileErrorKind::Lost, "no answer in time"));
        // The window may be closed.
        _ = door.send(files.unwrap_or_else(|_| late()));
    }
    std::future::pending().await
}

async fn open(handle: &Handle<Client>) -> Result<Files, FileError> {
    let refused = |detail: String| FileError::new(FileErrorKind::NotOffered, detail);
    let channel = handle.channel_open_session().await;
    let mut channel = channel.map_err(|error| match error {
        russh::Error::ChannelOpenFailure(_) => refused(error.to_string()),
        _ => FileError::lost(),
    })?;
    let asked = channel.request_subsystem(true, "sftp").await;
    asked.map_err(|_| FileError::lost())?;
    loop {
        match channel.wait().await {
            Some(ChannelMsg::Success) => break,
            Some(ChannelMsg::Failure | ChannelMsg::Close) => return Err(refused("no SFTP on this server".into())),
            None => return Err(FileError::lost()),
            Some(_) => {}
        }
    }
    let config = Config {
        request_timeout_secs: ANSWERS_IN,
        max_concurrent_writes: ON_THE_WAY,
        ..Config::default()
    };
    let sftp = SftpSession::new_with_config(channel.into_stream(), config).await;
    Ok(Files {
        // A server may start the program and have it say nothing.
        sftp: Arc::new(sftp.map_err(|error| refused(error.to_string()))?),
        runtime: runtime::Handle::current(),
    })
}

fn is_folder(attributes: &Metadata) -> bool {
    attributes.file_type().is_dir()
}

impl Files {
    pub async fn list(&self, folder: &RemotePath) -> Result<Folder, FileError> {
        let (sftp, folder) = (self.sftp.clone(), folder.clone());
        // The library counts the time with this runtime.
        let listing = self.runtime.spawn(async move { list(&sftp, &folder).await });
        listing.await.unwrap_or_else(|_| Err(FileError::lost()))
    }

    /// Into this folder there, with what is in the folders. Without `replace`, it ends with [`Progress::Exist`] when one
    /// of the names is taken.
    pub fn send(&self, paths: Vec<PathBuf>, folder: RemotePath, replace: bool) -> Transfer {
        self.start(|sftp, tell| async move { send(&sftp, paths, &folder, replace, &tell).await })
    }

    /// Into this folder here. What is there already keeps its name, and the new one gets a number.
    pub fn fetch(&self, paths: Vec<RemotePath>, folder: PathBuf) -> Transfer {
        self.start(|sftp, tell| async move { fetch(&sftp, paths, folder, &tell).await })
    }

    fn start<F>(&self, work: impl FnOnce(Arc<SftpSession>, Teller) -> F) -> Transfer
    where
        F: Future<Output = Result<Progress, (String, FileError)>> + Send + 'static,
    {
        let (sender, progress) = mpsc::unbounded_channel();
        let (stop, mut stopped) = watch::channel(());
        let sftp = self.sftp.clone();
        let left = Arc::new(Mutex::new(Vec::new()));
        let work = work(
            sftp.clone(),
            Teller {
                sender: sender.clone(),
                left: left.clone(),
            },
        );
        self.runtime.spawn(async move {
            let ended = tokio::select! {
                ended = work => Some(ended),
                // Asked for, or nobody holds it any more.
                _ = stopped.changed() => None,
            };
            // The work is over or dropped: nothing is added any more.
            let unfinished = std::mem::take(&mut *left.lock().unwrap_or_else(PoisonError::into_inner));
            for unfinished in unfinished {
                match unfinished {
                    Unfinished::There(path) => _ = sftp.remove_file(&path).await,
                    Unfinished::Here(path) => _ = tokio::fs::remove_file(path).await,
                }
            }
            let last = match ended {
                Some(Ok(progress)) => progress,
                Some(Err((name, error))) => Progress::Failed { name, error },
                None => return,
            };
            _ = sender.send(last);
        });
        Transfer {
            progress,
            stop: Arc::new(stop),
        }
    }
}

/// To take away when the transfer stops.
#[derive(Clone, PartialEq)]
enum Unfinished {
    There(RemotePath),
    Here(PathBuf),
}

struct Teller {
    sender: mpsc::UnboundedSender<Progress>,
    left: Arc<Mutex<Vec<Unfinished>>>,
}

impl Teller {
    /// Before it is made: the transfer may stop at any time.
    fn begins(&self, unfinished: &Unfinished) {
        self.left().push(unfinished.clone());
    }

    fn is_done(&self, unfinished: &Unfinished) {
        self.left().retain(|other| other != unfinished);
    }

    fn left(&self) -> std::sync::MutexGuard<'_, Vec<Unfinished>> {
        self.left.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Counts what goes through, and tells it now and then.
struct Meter<'a> {
    tell: &'a Teller,
    total: u64,
    /// How much went through, and when it was told.
    done: Mutex<(u64, Option<Instant>)>,
}

impl<'a> Meter<'a> {
    fn new(tell: &'a Teller, sizes: impl Iterator<Item = u64>) -> Self {
        Self {
            tell,
            total: sizes.sum(),
            done: Mutex::default(),
        }
    }

    fn add(&self, name: &str, bytes: u64) {
        let mut done = self.done.lock().unwrap_or_else(PoisonError::into_inner);
        done.0 += bytes;
        if done.1.is_none_or(|last| last.elapsed() >= PACE) {
            done.1 = Some(Instant::now());
            _ = self.tell.sender.send(Progress::Working {
                name: name.to_owned(),
                done: done.0,
                // One that grows meanwhile.
                total: self.total.max(done.0),
            });
        }
    }
}

async fn list(sftp: &SftpSession, folder: &RemotePath) -> Result<Folder, FileError> {
    let path = RemotePath(sftp.canonicalize(folder).await?.into_bytes());
    let mut entries = Vec::new();
    let mut links = 0;
    for entry in sftp.read_dir(&path).await? {
        let name = entry.file_name().into_bytes();
        // Not a name: it would lead somewhere else.
        if name.is_empty() || name.contains(&b'/') {
            continue;
        }
        let place = path.join(&name);
        let mut attributes = entry.metadata();
        if attributes.file_type().is_symlink() && links < LINKS {
            links += 1;
            attributes = sftp.metadata(&place).await.unwrap_or(attributes);
        }
        entries.push(Entry {
            name: shown(&name),
            path: place,
            is_folder: is_folder(&attributes),
            size: attributes.len(),
        });
    }
    entries.sort_by_cached_key(|entry| (!entry.is_folder, entry.name.to_lowercase()));
    Ok(Folder { path, entries })
}

// To the other computer.

struct Outgoing {
    from: PathBuf,
    to: RemotePath,
    name: String,
    /// `None` for a folder.
    size: Option<u64>,
}

/// What there is to send. A folder comes before what is in it.
fn look_through(paths: Vec<PathBuf>, folder: &RemotePath) -> Result<(Vec<Outgoing>, usize), (String, FileError)> {
    let mut found: Vec<Outgoing> = Vec::new();
    let mut skipped = 0;
    let mut waiting: Vec<_> = paths.into_iter().map(|path| (path, folder.clone(), 0)).collect();
    waiting.reverse();
    while let Some((from, into, depth)) = waiting.pop() {
        let Some(name) = from.file_name().and_then(|name| name.to_str()).map(str::to_owned) else {
            skipped += 1;
            continue;
        };
        let failed = |error: &io::Error| (name.clone(), local(error));
        // One that the user drops is meant. Further down, a link could lead back up.
        let about = if depth == 0 {
            std::fs::metadata(&from)
        } else {
            std::fs::symlink_metadata(&from)
        };
        let about = about.map_err(|error| failed(&error))?;
        let to = into.join(name.as_bytes());
        if about.is_dir() && depth < DEEPEST {
            for inside in std::fs::read_dir(&from).map_err(|error| failed(&error))? {
                let inside = inside.map_err(|error| failed(&error))?;
                waiting.push((inside.path(), to.clone(), depth + 1));
            }
        } else if !about.is_file() {
            skipped += 1;
            continue;
        }
        let size = about.is_file().then_some(about.len());
        found.push(Outgoing { from, to, name, size });
        if found.len() > MOST {
            return Err((String::new(), FileError::new(FileErrorKind::Local, "too many files")));
        }
    }
    Ok((found, skipped))
}

async fn send(
    sftp: &SftpSession,
    paths: Vec<PathBuf>,
    folder: &RemotePath,
    replace: bool,
    tell: &Teller,
) -> Result<Progress, (String, FileError)> {
    let there = sftp.canonicalize(folder).await;
    let folder = RemotePath(there.map_err(|error| (folder.shown(), error.into()))?.into_bytes());
    if !replace {
        let names: Vec<_> = paths
            .iter()
            .filter_map(|path| Some(path.file_name()?.to_str()?.to_owned()))
            .collect();
        let asked = names.into_iter().map(|name| {
            let place = folder.join(name.as_bytes());
            async move { sftp.symlink_metadata(&place).await.is_ok().then_some(name) }
        });
        let asked = stream::iter(asked).buffered(TOGETHER);
        let taken: Vec<_> = asked.filter_map(async |taken| taken).collect().await;
        if !taken.is_empty() {
            return Ok(Progress::Exist(taken));
        }
    }
    let looked = tokio::task::spawn_blocking(move || look_through(paths, &folder)).await;
    let (found, skipped) = looked.map_err(|_| (String::new(), FileError::lost()))??;
    let meter = Meter::new(tell, found.iter().filter_map(|one| one.size));
    let failed = |one: &Outgoing, error| (one.name.clone(), error);
    // Those that were not there: nothing in them has to be looked for.
    let mut new = HashSet::new();
    let (files, folders): (Vec<_>, Vec<_>) = found.into_iter().partition(|one| one.size.is_some());
    for one in folders {
        if make_folder(sftp, &one.to).await.map_err(|error| failed(&one, error))? {
            new.insert(one.to.clone());
        }
    }
    let (meter, new) = (&meter, &new);
    let count = files.len();
    // Owned: the compiler cannot follow borrowed ones through the stream.
    stream::iter(files)
        .map(|one| async move {
            let is_new = one.to.parent().is_some_and(|folder| new.contains(&folder));
            put(sftp, &one, is_new, meter)
                .await
                .map_err(|error| failed(&one, error))
        })
        .buffer_unordered(TOGETHER)
        .try_collect::<()>()
        .await?;
    Ok(Progress::Done {
        files: count,
        skipped,
        place: None,
    })
}

/// Returns whether it was not there.
async fn make_folder(sftp: &SftpSession, path: &RemotePath) -> Result<bool, FileError> {
    match sftp.create_dir(path).await {
        Ok(()) => Ok(true),
        Err(_) if sftp.metadata(path).await.is_ok_and(|there| is_folder(&there)) => Ok(false),
        Err(error) => Err(error.into()),
    }
}

/// Different each time, so that two transfers do not write to the same file.
fn beside(name: &str) -> String {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    let count = COUNT.fetch_add(1, Ordering::Relaxed);
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    format!(".{name}.{:x}{count:x}.part", now.as_nanos() as u64)
}

/// `is_new`: nothing has that name yet.
async fn put(sftp: &SftpSession, one: &Outgoing, is_new: bool, meter: &Meter<'_>) -> Result<(), FileError> {
    let mut to = one.to.clone();
    let mut rights = FileAttributes::empty();
    let there = if is_new { None } else { sftp.metadata(&to).await.ok() };
    if let Some(there) = &there {
        if is_folder(there) {
            return Err(FileError::new(FileErrorKind::Other, "there is a folder with this name"));
        }
        // What a link leads to is replaced, not the link. Its rights stay.
        to = RemotePath(sftp.canonicalize(&to).await?.into_bytes());
        rights.permissions = there.permissions.map(|rights| rights & 0o777);
    }
    let folder = to.parent().unwrap_or_else(RemotePath::home);
    let part = folder.join(beside(&String::from_utf8_lossy(to.name())).as_bytes());

    let mut from = tokio::fs::File::open(&one.from).await.map_err(|error| local(&error))?;
    let flags = OpenFlags::WRITE | OpenFlags::CREATE | OpenFlags::EXCLUDE;
    let unfinished = Unfinished::There(part.clone());
    meter.tell.begins(&unfinished);
    // Secret from the start, when the one it replaces is.
    let mut file = sftp
        .open_with_flags_and_attributes(&part, flags, rights.clone())
        .await?;
    let mut piece = vec![0; PIECE];
    loop {
        let read = from.read(&mut piece).await.map_err(|error| local(&error))?;
        if read == 0 {
            break;
        }
        file.write_all(&piece[..read]).await.map_err(|error| remote(&error))?;
        meter.add(&one.name, read as u64);
    }
    // Until the server has confirmed all of it.
    file.close().await.map_err(|error| remote(&error))?;
    if rights.permissions.is_some() {
        // The server may have taken some of them away at first.
        _ = sftp.set_metadata(&part, rights).await;
    }
    if !sftp.posix_rename(&part, &to).await? {
        // From here on, what stops leaves files with other names, never none.
        meter.tell.is_done(&unfinished);
        let old = folder.join(beside("old").as_bytes());
        if there.is_some() {
            sftp.rename(&to, &old).await?;
        }
        if let Err(error) = sftp.rename(&part, &to).await {
            if there.is_some() {
                _ = sftp.rename(&old, &to).await;
            }
            _ = sftp.remove_file(&part).await;
            return Err(error.into());
        }
        if there.is_some() {
            sftp.remove_file(&old).await?;
        }
    }
    meter.tell.is_done(&unfinished);
    Ok(())
}

// To this computer.

/// Names that Windows gives to devices, with any ending.
fn is_device(name: &str) -> bool {
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    let numbered = |start: &str| {
        let rest = stem.strip_prefix(start);
        rest.is_some_and(|rest| {
            matches!(
                rest,
                "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        })
    };
    matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$") || numbered("COM") || numbered("LPT")
}

/// A name for this computer: it never leads out of its folder, nor to a device.
fn safe_name(name: &[u8]) -> String {
    let name: String = shown(name)
        .chars()
        .map(|c| {
            if matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' | '\u{fffd}') {
                '_'
            } else {
                c
            }
        })
        .collect();
    // Windows drops these from the end.
    let kept = name.trim_end_matches(['.', ' ']);
    let mut name = format!("{kept}{}", "_".repeat(name.len() - kept.len()));
    // File systems take 255 units, and `part` needs some.
    while name.encode_utf16().count() > 200 || name.len() > 200 {
        name.pop();
    }
    let name = name.trim_end_matches(['.', ' ']);
    if name.is_empty() || is_device(name) {
        return format!("_{name}");
    }
    name.to_owned()
}

/// With a number when something has that name. Case does not make a difference on Windows.
fn free_name(folder: &Path, name: &str, taken: &HashSet<String>) -> String {
    let is_free = |name: &str| !taken.contains(&name.to_lowercase()) && folder.join(name).symlink_metadata().is_err();
    if is_free(name) {
        return name.to_owned();
    }
    let (stem, ending) = match name.rfind('.') {
        Some(dot) if dot > 0 => name.split_at(dot),
        _ => (name, ""),
    };
    (2_u32..)
        .map(|number| format!("{stem} ({number}){ending}"))
        .find(|name| is_free(name))
        .unwrap_or_else(|| name.to_owned())
}

struct Incoming {
    from: RemotePath,
    to: PathBuf,
    name: String,
    /// `None` for a folder.
    size: Option<u64>,
}

async fn look_there(
    sftp: &SftpSession,
    paths: Vec<RemotePath>,
    folder: &Path,
) -> Result<(Vec<Incoming>, usize), (String, FileError)> {
    let mut found: Vec<Incoming> = Vec::new();
    let mut skipped = 0;
    let mut taken = HashSet::new();
    let mut waiting = Vec::new();
    let asked = paths.into_iter().map(|path| async move {
        let about = sftp.metadata(&path).await;
        let about = about.map_err(|error| (shown(path.name()), FileError::from(error)))?;
        Ok((path, about))
    });
    let mut asked = stream::iter(asked).buffered(TOGETHER);
    while let Some((path, about)) = asked.try_next().await? {
        let name = free_name(folder, &safe_name(path.name()), &taken);
        taken.insert(name.to_lowercase());
        waiting.push((path, folder.join(&name), about, 0));
    }
    waiting.reverse();
    while let Some((from, to, about, depth)) = waiting.pop() {
        let name = shown(from.name());
        if is_folder(&about) && depth < DEEPEST {
            let inside = sftp
                .read_dir(&from)
                .await
                .map_err(|error| (name.clone(), error.into()))?;
            let mut taken = HashSet::new();
            for entry in inside {
                let inner = entry.file_name().into_bytes();
                if inner.is_empty() || inner.contains(&b'/') {
                    skipped += 1;
                    continue;
                }
                let here = free_name(&to, &safe_name(&inner), &taken);
                taken.insert(here.to_lowercase());
                waiting.push((from.join(&inner), to.join(here), entry.metadata(), depth + 1));
                if waiting.len() > MOST {
                    return Err((name, FileError::new(FileErrorKind::Other, "too many files")));
                }
            }
        } else if !about.file_type().is_file() {
            // A link could lead back up, and a device never ends.
            skipped += 1;
            continue;
        }
        let size = (!is_folder(&about)).then(|| about.len());
        found.push(Incoming { from, to, name, size });
        if found.len() > MOST {
            return Err((String::new(), FileError::new(FileErrorKind::Other, "too many files")));
        }
    }
    Ok((found, skipped))
}

async fn fetch(
    sftp: &SftpSession,
    paths: Vec<RemotePath>,
    folder: PathBuf,
    tell: &Teller,
) -> Result<Progress, (String, FileError)> {
    let (found, skipped) = look_there(sftp, paths, &folder).await?;
    let meter = Meter::new(tell, found.iter().filter_map(|one| one.size));
    let failed = |one: &Incoming, error| (one.name.clone(), error);
    let (files, folders): (Vec<_>, Vec<_>) = found.into_iter().partition(|one| one.size.is_some());
    for one in folders {
        let made = tokio::fs::create_dir(&one.to).await;
        made.map_err(|error| failed(&one, local(&error)))?;
    }
    let meter = &meter;
    let count = files.len();
    // Owned: the compiler cannot follow borrowed ones through the stream.
    stream::iter(files)
        .map(|one| async move { get(sftp, &one, meter).await.map_err(|error| failed(&one, error)) })
        .buffer_unordered(TOGETHER)
        .try_collect::<()>()
        .await?;
    Ok(Progress::Done {
        files: count,
        skipped,
        place: Some(folder),
    })
}

async fn get(sftp: &SftpSession, one: &Incoming, meter: &Meter<'_>) -> Result<(), FileError> {
    let mut from = sftp.open(&one.from).await?;
    let name = one.to.file_name().unwrap_or_default().to_string_lossy();
    let part = one.to.with_file_name(beside(&name));
    let unfinished = Unfinished::Here(part.clone());
    meter.tell.begins(&unfinished);
    let options = tokio::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&part)
        .await;
    let mut file = options.map_err(|error| local(&error))?;
    let mut piece = vec![0; PIECE];
    loop {
        let read = from.read(&mut piece).await.map_err(|error| remote(&error))?;
        if read == 0 {
            break;
        }
        file.write_all(&piece[..read]).await.map_err(|error| local(&error))?;
        meter.add(&one.name, read as u64);
    }
    file.flush().await.map_err(|error| local(&error))?;
    // Closed before it gets its name.
    drop(file.into_std().await);
    // Another program may have taken the name since: `rename` would replace its file.
    let (part, to) = (part, one.to.clone());
    let named = tokio::task::spawn_blocking(move || {
        if to.symlink_metadata().is_ok() {
            return Err(io::Error::from(io::ErrorKind::AlreadyExists));
        }
        std::fs::rename(part, to)
    });
    let named = named.await.unwrap_or_else(|error| Err(io::Error::other(error)));
    named.map_err(|error| local(&error))?;
    meter.tell.is_done(&unfinished);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_from_there_stays_in_its_folder() {
        for (name, wanted) in [
            (&b"notes.txt"[..], "notes.txt"),
            (b"..", "__"),
            (b".", "_"),
            (b"", "_"),
            (b"..\\..\\evil.exe", ".._.._evil.exe"),
            (b"C:evil", "C_evil"),
            (b"file.txt:stream", "file.txt_stream"),
            (b"con", "_con"),
            (b"Nul.txt", "_Nul.txt"),
            (b"com1.log", "_com1.log"),
            (b"common", "common"),
            (b"end. .", "end___"),
            (b"a\nb\xff", "a_b_"),
            ("txt.\u{202e}exe".as_bytes(), "txt._exe"),
        ] {
            assert_eq!(safe_name(name), wanted, "{name:?}");
        }
        assert!(safe_name("é".repeat(400).as_bytes()).len() <= 200);
    }

    #[test]
    fn a_name_that_is_taken_gets_a_number() {
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(folder.path().join("a.txt"), "").unwrap();
        let taken = HashSet::from(["b".to_owned()]);
        assert_eq!(free_name(folder.path(), "a.txt", &taken), "a (2).txt");
        assert_eq!(free_name(folder.path(), "B", &taken), "B (2)");
        assert_eq!(free_name(folder.path(), ".profile", &taken), ".profile");
    }

    #[test]
    fn paths_go_up_and_down() {
        let home = RemotePath(b"/home/demo".to_vec());
        assert_eq!(home.join(b"a").shown(), "/home/demo/a");
        let top = home.parent().unwrap().parent().unwrap();
        assert_eq!(top.shown(), "/");
        assert_eq!(top.join(b"etc").shown(), "/etc");
        assert_eq!(top.parent(), None);
    }
}
