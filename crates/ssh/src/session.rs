//! One connection and its shell.

use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex, OnceLock, PoisonError,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use alacritty_terminal::vte::ansi::Processor;
use russh::{
    Channel, ChannelMsg, ChannelReadHalf, ChannelWriteHalf, Disconnect, Preferred, Pty,
    client::{self, Handle, Msg},
    keys::{Algorithm, HashAlg, PublicKeyOrCertificate},
};
use tokio::{
    net::TcpStream,
    runtime::Runtime,
    sync::{mpsc, oneshot, watch},
    time::{sleep_until, timeout},
};
use zeroize::Zeroizing;

use crate::{
    Failure, FailureKind, FileError, Files, Measure, OwnKeys, Size, Terminal,
    files::{self, Door},
    measure::{Counted, Meter, measure},
    sign_in,
};

const CONNECTS_IN: Duration = Duration::from_secs(15);
/// A connection that says nothing for this long is asked whether it is still there, three times.
const SILENCE: Duration = Duration::from_secs(15);
/// The goodbye waits no longer than this for the network.
const LEAVES_IN: Duration = Duration::from_secs(2);
/// To say who it is, and to answer the first question about the user. Some servers look up a name meanwhile.
pub(crate) const ANSWERS_IN: Duration = Duration::from_secs(30);
const MAX_BANNER: usize = 8 * 1024;

/// Awaitable from any executor.
pub type Events = mpsc::UnboundedReceiver<Event>;

pub struct Request {
    pub host: String,
    pub port: u16,
    pub username: String,
    pub sign_in: SignIn,
}

#[derive(Clone)]
pub enum SignIn {
    Password(Zeroizing<String>),
    /// Only the signature goes to the server, never the key nor its passphrase.
    Key {
        file: PathBuf,
        passphrase: Option<Zeroizing<String>>,
    },
    /// The keys of the agent of this computer.
    Agent,
    /// Whatever key the user has already, as `ssh` does.
    Own(OwnKeys),
}

/// What the server proves to be.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HostKey {
    /// Such as `ssh-ed25519`.
    pub algorithm: String,
    /// As `ssh-keygen` writes it: `SHA256:` and base64.
    pub fingerprint: String,
}

#[derive(Clone, Debug)]
pub struct Question {
    pub text: String,
    /// Not a secret: the answer can be shown while the user types.
    pub visible: bool,
}

/// Asked by the server, such as a code to use once.
#[derive(Clone, Debug, Default)]
pub struct Questions {
    pub title: String,
    pub text: String,
    pub questions: Vec<Question>,
    /// Not asked by the server: a key of this computer has to be opened. An empty answer goes on without it.
    pub passphrase: Option<Passphrase>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Passphrase {
    /// The name of its file, without the folder.
    pub key: String,
    /// The last answer was wrong.
    pub again: bool,
}

pub enum Event {
    /// Asked once for each connection. Dropping `reply` refuses.
    HostKey { key: HostKey, reply: oneshot::Sender<bool> },
    /// One answer for each question. Dropping `reply` gives up.
    Questions {
        asked: Questions,
        reply: oneshot::Sender<Vec<Zeroizing<String>>>,
    },
    /// The shell is there.
    Connected,
    /// Not sent again before [`Terminal::read`].
    Changed,
    /// See [`Session::measure`].
    Measured(Measure),
    /// Last event. `None`: the shell ended, or the user closed the session.
    Ended(Option<Failure>),
}

pub(crate) type Outgoing = mpsc::UnboundedSender<Command>;

pub(crate) enum Command {
    Data(Vec<u8>),
    /// Of the terminal itself. The counter goes down once it is sent.
    Answer(Vec<u8>, Arc<AtomicUsize>),
    Resize(Size),
}

/// A running session. Dropping it disconnects.
pub struct Session {
    stop: watch::Sender<bool>,
    pace: watch::Sender<Option<Duration>>,
    doors: mpsc::UnboundedSender<Door>,
}

/// One for every session: they mostly wait.
fn runtime() -> std::io::Result<&'static Runtime> {
    static RUNTIME: OnceLock<Runtime> = OnceLock::new();
    // Two at once would build two, and one too many cannot be dropped everywhere.
    static BUILDING: Mutex<()> = Mutex::new(());
    let _building = BUILDING.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(runtime) = RUNTIME.get() {
        return Ok(runtime);
    }
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .thread_name("ssh-worker")
        .enable_all()
        .build()?;
    Ok(RUNTIME.get_or_init(|| runtime))
}

/// The window always hears about the end, even when a library panics.
struct End {
    events: mpsc::UnboundedSender<Event>,
    terminal: Terminal,
    outgoing: Outgoing,
    failure: Option<Failure>,
}

impl Drop for End {
    fn drop(&mut self) {
        self.terminal.detach(&self.outgoing);
        // Fails once nobody listens any more.
        _ = self.events.send(Event::Ended(self.failure.take()));
    }
}

impl Session {
    /// Returns at once; the connection goes on in background threads. The shell writes to `terminal`, which keeps what
    /// it held.
    pub fn start(request: Request, terminal: &Terminal) -> std::io::Result<(Self, Events)> {
        let runtime = runtime()?;
        let (events, receiver) = mpsc::unbounded_channel();
        let (outgoing, commands) = mpsc::unbounded_channel();
        let (stop, mut stopped) = watch::channel(false);
        let (pace, paced) = watch::channel(None);
        let (doors, asked) = mpsc::unbounded_channel();
        terminal.attach(outgoing.clone(), events.clone());
        let end = End {
            events: events.clone(),
            terminal: terminal.clone(),
            outgoing,
            failure: Some(Failure::new(FailureKind::Protocol, "the session stopped unexpectedly")),
        };
        let terminal = terminal.clone();
        runtime.spawn(async move {
            // All of it, for its end to be told.
            let mut end = end;
            let ended = tokio::select! {
                result = run(request, &terminal, &events, commands, paced, asked) => result,
                // Also when the session is dropped.
                _ = stopped.wait_for(|stop| *stop) => Ok(()),
            };
            end.failure = ended.err();
        });
        Ok((Self { stop, pace, doors }, receiver))
    }

    /// Asks the server for an answer this often once the user is signed in, and sends [`Event::Measured`]. `None`,
    /// as at the start: never.
    pub fn measure(&self, every: Option<Duration>) {
        self.pace.send_replace(every);
    }

    /// Opens a way to the files of the other computer, in this connection. From any executor.
    pub fn files(&self) -> impl Future<Output = Result<Files, FileError>> + use<> {
        let (door, opened) = oneshot::channel();
        // Dropped once the connection is over, and so is the answer.
        _ = self.doors.send(door);
        async move { opened.await.unwrap_or_else(|_| Err(FileError::lost())) }
    }

    pub fn disconnect(&self) {
        self.stop.send_replace(true);
    }
}

/// How far a server came to show who it is.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Met {
    No,
    /// The user is asked, and may take the time.
    Asked,
    Answered,
}

/// Ends when a server that has to say something does not.
async fn silent(mut met: watch::Receiver<Met>) {
    if timeout(ANSWERS_IN, met.wait_for(|met| *met != Met::No)).await.is_ok() {
        _ = met.wait_for(|met| *met == Met::Answered).await;
        tokio::time::sleep(ANSWERS_IN).await;
    }
}

/// The library goes on by itself, for one while a program there does not read: without this, its connection could stay
/// after the window closed.
struct Cut(std::net::TcpStream);

impl Drop for Cut {
    fn drop(&mut self) {
        // Fails when it is over already.
        _ = self.0.shutdown(std::net::Shutdown::Both);
    }
}

pub(crate) struct Client {
    pub(crate) events: mpsc::UnboundedSender<Event>,
    pub(crate) terminal: Terminal,
    pub(crate) shown: usize,
    pub(crate) met: watch::Sender<Met>,
}

impl client::Handler for Client {
    type Error = russh::Error;

    async fn check_server_key(&mut self, key: &PublicKeyOrCertificate) -> Result<bool, Self::Error> {
        // Certificates are not asked for: nothing here could check who signed them.
        let PublicKeyOrCertificate::PublicKey { key, .. } = key else {
            return Ok(false);
        };
        let (reply, answer) = oneshot::channel();
        let key = HostKey {
            algorithm: key.algorithm().to_string(),
            fingerprint: key.fingerprint(HashAlg::Sha256).to_string(),
        };
        self.met.send_replace(Met::Asked);
        _ = self.events.send(Event::HostKey { key, reply });
        let is_trusted = answer.await.unwrap_or(false);
        self.met.send_replace(Met::Answered);
        Ok(is_trusted)
    }

    /// Shown before the shell. A server nobody signed in to yet writes text, and nothing else.
    async fn auth_banner(&mut self, banner: &str, _: &mut client::Session) -> Result<(), Self::Error> {
        let left = MAX_BANNER.saturating_sub(self.shown);
        let text: String = banner
            .chars()
            .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
            .take(left)
            .collect();
        self.shown += banner.len();
        self.terminal.show(&text.replace('\n', "\r\n"));
        Ok(())
    }
}

pub(crate) fn config() -> client::Config {
    let mut preferred = Preferred::DEFAULT;
    // SHA-1 can be forged.
    preferred
        .key
        .to_mut()
        .retain(|algorithm| !matches!(algorithm, Algorithm::Rsa { hash: None }));
    // The library lets nobody else build one at once.
    let mut config = client::Config::default();
    config.keepalive_interval = Some(SILENCE);
    config.keepalive_max = 3;
    config.preferred = preferred;
    config
}

async fn connect(host: &str, port: u16) -> Result<TcpStream, Failure> {
    let unreachable = |detail: String| Failure::new(FailureKind::Unreachable, detail);
    let connecting = async {
        let addresses = tokio::net::lookup_host((host, port)).await;
        let addresses = addresses.map_err(|error| Failure::resolve(&error))?;
        let mut last = Failure::new(FailureKind::Unknown, "the name has no address");
        for address in addresses {
            match TcpStream::connect(address).await {
                Ok(stream) => return Ok(stream),
                Err(error) => last = unreachable(error.to_string()),
            }
        }
        Err(last)
    };
    let stream = timeout(CONNECTS_IN, connecting).await;
    let stream = stream.map_err(|_| unreachable("no answer in time".into()))??;
    // Every key goes at once.
    if let Err(error) = stream.set_nodelay(true) {
        log::warn!("the connection waits to send small pieces: {error}");
    }
    Ok(stream)
}

fn with_cut(stream: TcpStream) -> std::io::Result<(TcpStream, Cut)> {
    let stream = stream.into_std()?;
    let cut = Cut(stream.try_clone()?);
    Ok((TcpStream::from_std(stream)?, cut))
}

async fn run(
    request: Request,
    terminal: &Terminal,
    events: &mpsc::UnboundedSender<Event>,
    commands: mpsc::UnboundedReceiver<Command>,
    pace: watch::Receiver<Option<Duration>>,
    doors: mpsc::UnboundedReceiver<Door>,
) -> Result<(), Failure> {
    // Before anything goes out: a file or an agent that is missing says so at once.
    let identity = sign_in::prepare(request.sign_in, &request.host).await?;
    let stream = connect(&request.host, request.port).await?;
    let (stream, _cut) = with_cut(stream).map_err(|error| Failure::new(FailureKind::Unreachable, error.to_string()))?;
    let meter = Arc::<Meter>::default();
    let stream = Counted {
        stream,
        meter: meter.clone(),
    };
    let (met, meeting) = watch::channel(Met::No);
    let client = Client {
        events: events.clone(),
        terminal: terminal.clone(),
        shown: 0,
        met,
    };
    let mut handle = tokio::select! {
        handle = client::connect_stream(Arc::new(config()), stream, client) => handle?,
        () = silent(meeting) => return Err(Failure::new(FailureKind::Unreachable, "the server does not answer")),
    };
    sign_in::authenticate(&mut handle, &request.username, identity, events).await?;

    let ended = tokio::select! {
        ended = shell(&handle, terminal, events, commands) => ended,
        never = measure(&handle, events, pace, &meter) => match never {},
        never = files::serve(&handle, doors) => match never {},
    };
    let goodbye = async {
        _ = handle.disconnect(Disconnect::ByApplication, "", "").await;
        // Until it is sent.
        _ = (&mut handle).await;
    };
    // The connection may be gone already.
    _ = timeout(LEAVES_IN, goodbye).await;
    ended
}

async fn shell(
    handle: &Handle<Client>,
    terminal: &Terminal,
    events: &mpsc::UnboundedSender<Event>,
    commands: mpsc::UnboundedReceiver<Command>,
) -> Result<(), Failure> {
    let mut channel: Channel<Msg> = handle.channel_open_session().await?;
    let size = terminal.size();
    let modes = [
        (Pty::IUTF8, 1),
        (Pty::TTY_OP_ISPEED, 115_200),
        (Pty::TTY_OP_OSPEED, 115_200),
    ];
    let (width, height) = pixels(size);
    channel
        .request_pty(
            true,
            "xterm-256color",
            size.columns.into(),
            size.lines.into(),
            width,
            height,
            &modes,
        )
        .await?;
    granted(&mut channel, "a terminal").await?;
    // Most servers ignore it, which is fine.
    channel.set_env(false, "COLORTERM", "truecolor").await?;
    channel.request_shell(true).await?;
    granted(&mut channel, "a shell").await?;
    _ = events.send(Event::Connected);

    let (reader, writer) = channel.split();
    tokio::select! {
        ended = read(reader, terminal) => ended,
        // Only ends with an error: the terminal keeps its side open.
        ended = write(&writer, commands, size) => ended,
    }
}

fn pixels(size: Size) -> (u32, u32) {
    (
        u32::from(size.columns) * u32::from(size.cell.0),
        u32::from(size.lines) * u32::from(size.cell.1),
    )
}

async fn granted(channel: &mut Channel<Msg>, what: &str) -> Result<(), Failure> {
    loop {
        match channel.wait().await {
            Some(ChannelMsg::Success) => return Ok(()),
            Some(ChannelMsg::Failure | ChannelMsg::Close) | None => {
                return Err(Failure::new(
                    FailureKind::Protocol,
                    format!("the server does not give {what}"),
                ));
            }
            Some(_) => {}
        }
    }
}

async fn read(mut channel: ChannelReadHalf, terminal: &Terminal) -> Result<(), Failure> {
    let mut parser: Processor = Processor::new();
    let mut ended = false;
    loop {
        // A program that announced a whole picture and does not finish it.
        let late = parser.sync_timeout().sync_timeout();
        let message = tokio::select! {
            message = channel.wait() => message,
            () = async { sleep_until(late.unwrap_or_else(std::time::Instant::now).into()).await }, if late.is_some() => {
                terminal.end_update(&mut parser);
                continue;
            }
        };
        match message {
            Some(ChannelMsg::Data { data } | ChannelMsg::ExtendedData { data, .. }) => {
                terminal.feed(&mut parser, &data);
            }
            Some(ChannelMsg::ExitStatus { .. } | ChannelMsg::ExitSignal { .. } | ChannelMsg::Eof) => ended = true,
            Some(ChannelMsg::Close) => return Ok(()),
            // Without a goodbye, the connection was cut.
            None if ended => return Ok(()),
            None => return Err(Failure::new(FailureKind::Lost, "the connection was closed")),
            Some(_) => {}
        }
    }
}

async fn write(
    channel: &ChannelWriteHalf<Msg>,
    mut commands: mpsc::UnboundedReceiver<Command>,
    mut size: Size,
) -> Result<(), Failure> {
    while let Some(command) = commands.recv().await {
        match command {
            Command::Data(bytes) => channel.data_bytes(bytes).await?,
            Command::Answer(bytes, waiting) => {
                let length = bytes.len();
                channel.data_bytes(bytes).await?;
                // Set back to 0 by a new connection meanwhile.
                _ = waiting.try_update(Ordering::SeqCst, Ordering::SeqCst, |all| {
                    Some(all.saturating_sub(length))
                });
            }
            Command::Resize(new) if new != size => {
                size = new;
                let (width, height) = pixels(size);
                channel
                    .window_change(size.columns.into(), size.lines.into(), width, height)
                    .await?;
            }
            Command::Resize(_) => {}
        }
    }
    std::future::pending().await
}
