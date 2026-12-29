//! A small SSH server with a made-up account, and a shell that only knows a few words.

use std::{
    borrow::Cow,
    collections::HashMap,
    net::SocketAddr,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use anyhow::Context as _;
use russh::{
    Channel, ChannelId, MethodKind, MethodSet, Pty,
    keys::{Algorithm, PrivateKey, PublicKey, ssh_key::LineEnding},
    server::{
        Auth, ChannelOpenHandle, Config, Handler, Msg, PublicKeyOffer, Response, Session, VerifiedPublicKey,
        start_stream,
    },
};
use tokio::sync::{Notify, watch};

use crate::{PASSWORD, USERNAME, files::Disk};

/// The second proof of [`Accepts::PasswordAndCode`].
pub const CODE: &str = "123456";
/// What the shell says first.
pub const PROMPT: &str = "demo$ ";
/// Bytes that the word `flood` brings.
pub const FLOOD: usize = 32 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Accepts {
    #[default]
    Password,
    /// The password too, but as the answer to a question.
    Questions,
    /// Both proofs, one after the other.
    PasswordAndCode,
    /// The key of [`SshServer::start`].
    Key,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SshSeen {
    SignedIn,
    Terminal { name: String, columns: u32, lines: u32 },
    Resize { columns: u32, lines: u32 },
    Data(Vec<u8>),
    Left,
}

/// A private key made up now, as OpenSSH writes it.
pub fn new_key() -> anyhow::Result<String> {
    let key = PrivateKey::random(&mut russh::keys::key::safe_rng(), Algorithm::Ed25519).context("make a key")?;
    Ok(key.to_openssh(LineEnding::LF).context("write the key")?.to_string())
}

type Journal = Arc<Mutex<Vec<SshSeen>>>;

/// Stops when dropped.
pub struct SshServer {
    address: SocketAddr,
    fingerprint: String,
    journal: Journal,
    home: tempfile::TempDir,
    cut: Arc<Notify>,
    stop: watch::Sender<bool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl SshServer {
    /// Listens on a free port, with a new key of its own. `key`: the public key it knows, as OpenSSH writes it.
    pub fn start(accepts: Accepts, key: Option<&str>) -> anyhow::Result<Self> {
        let known = key.map(PublicKey::from_openssh).transpose().context("read the key")?;
        let own = PrivateKey::random(&mut russh::keys::key::safe_rng(), Algorithm::Ed25519).context("make a key")?;
        let fingerprint = own.fingerprint(russh::keys::HashAlg::Sha256).to_string();
        let mut config = Config::default();
        config.keys = vec![own];
        config.auth_rejection_time = Duration::from_millis(1);
        config.auth_rejection_time_initial = Some(Duration::ZERO);
        let config = Arc::new(config);

        let listener = std::net::TcpListener::bind("127.0.0.1:0").context("listen")?;
        listener.set_nonblocking(true).context("listen")?;
        let address = listener.local_addr().context("listen")?;
        let journal = Journal::default();
        let cut = Arc::new(Notify::new());
        let (stop, mut stopped) = watch::channel(false);
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .context("start the runtime")?;
        let home = tempfile::tempdir().context("make the home folder")?;
        let shell = Shell {
            accepts,
            known,
            journal: journal.clone(),
            password_given: false,
            line: Vec::new(),
            channels: HashMap::new(),
            typed: None,
            home: home.path().into(),
        };
        let thread = std::thread::Builder::new()
            .name("test-ssh-server".into())
            .spawn({
                let cut = cut.clone();
                move || {
                    runtime.block_on(async move {
                        let Ok(listener) = tokio::net::TcpListener::from_std(listener) else {
                            return;
                        };
                        loop {
                            let accepted = tokio::select! {
                                accepted = listener.accept() => accepted,
                                _ = stopped.wait_for(|stop| *stop) => return,
                            };
                            let Ok((stream, _)) = accepted else { return };
                            let (config, shell, cut) = (config.clone(), shell.clone(), cut.clone());
                            tokio::spawn(async move {
                                let journal = shell.journal.clone();
                                if let Ok((_handle, serve)) = start_stream(config, stream, shell).await {
                                    tokio::select! {
                                        _ = serve => {}
                                        // Without a goodbye: the stream goes with the future.
                                        () = cut.notified() => {}
                                    }
                                }
                                note(&journal, SshSeen::Left);
                            });
                        }
                    });
                    runtime.shutdown_background();
                }
            })
            .context("start the server thread")?;
        Ok(Self {
            address,
            fingerprint,
            journal,
            home,
            cut,
            stop,
            thread: Some(thread),
        })
    }

    pub fn address(&self) -> SocketAddr {
        self.address
    }

    /// Of its key, as `ssh-keygen` writes it.
    pub fn fingerprint(&self) -> &str {
        &self.fingerprint
    }

    /// What the client finds in `/home/demo`.
    pub fn home(&self) -> &Path {
        self.home.path()
    }

    /// What the server received since the last call.
    pub fn seen(&self) -> Vec<SshSeen> {
        std::mem::take(&mut *self.journal.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// Stops answering without a goodbye.
    pub fn drop_connection(&self) {
        self.cut.notify_waiters();
    }
}

impl Drop for SshServer {
    fn drop(&mut self) {
        self.stop.send_replace(true);
        if let Some(thread) = self.thread.take() {
            _ = thread.join();
        }
    }
}

fn note(journal: &Journal, seen: SshSeen) {
    journal.lock().unwrap_or_else(PoisonError::into_inner).push(seen);
}

struct Shell {
    accepts: Accepts,
    known: Option<PublicKey>,
    journal: Journal,
    password_given: bool,
    line: Vec<u8>,
    /// Before anybody says what they are for.
    channels: HashMap<ChannelId, Channel<Msg>>,
    /// The channel that is typed in. What comes on the others is for the files.
    typed: Option<ChannelId>,
    home: PathBuf,
}

impl Clone for Shell {
    /// For another client.
    fn clone(&self) -> Self {
        Self {
            accepts: self.accepts,
            known: self.known.clone(),
            journal: self.journal.clone(),
            password_given: self.password_given,
            line: self.line.clone(),
            channels: HashMap::new(),
            typed: None,
            home: self.home.clone(),
        }
    }
}

fn only(method: MethodKind, partial_success: bool) -> Auth {
    Auth::Reject {
        proceed_with_methods: Some(MethodSet::from(&[method][..])),
        partial_success,
    }
}

fn question(text: &'static str, visible: bool) -> Auth {
    Auth::Partial {
        name: Cow::Borrowed("Sign-in"),
        instructions: Cow::Borrowed(""),
        prompts: Cow::Owned(vec![(Cow::Borrowed(text), visible)]),
    }
}

impl Shell {
    fn refuse(&self) -> Auth {
        let method = match self.accepts {
            Accepts::Password => MethodKind::Password,
            Accepts::PasswordAndCode if !self.password_given => MethodKind::Password,
            Accepts::PasswordAndCode | Accepts::Questions => MethodKind::KeyboardInteractive,
            Accepts::Key => MethodKind::PublicKey,
        };
        only(method, false)
    }

    fn say(&self, channel: ChannelId, text: &str, session: &mut Session) -> Result<(), russh::Error> {
        session.data(channel, text.as_bytes().to_vec())
    }

    fn run(&mut self, channel: ChannelId, session: &mut Session) -> Result<(), russh::Error> {
        let line = String::from_utf8_lossy(&std::mem::take(&mut self.line)).into_owned();
        self.say(channel, "\r\n", session)?;
        match line.as_str() {
            "exit" => {
                session.exit_status_request(channel, 0)?;
                session.eof(channel)?;
                return session.close(channel);
            }
            "flood" => {
                let row = "The quick brown fox jumps over the lazy dog 0123456789\r\n".repeat(512);
                let handle = session.handle();
                // Not from here: the server has to go on reading.
                tokio::spawn(async move {
                    for _ in 0..FLOOD / row.len() {
                        if handle.data(channel, row.clone().into_bytes()).await.is_err() {
                            return;
                        }
                    }
                    _ = handle.data(channel, format!("done\r\n{PROMPT}").into_bytes()).await;
                });
                return Ok(());
            }
            "colours" => self.say(channel, "\x1b[31mred\x1b[0m\r\n", session)?,
            "" => {}
            other => self.say(channel, &format!("you said {other}\r\n"), session)?,
        }
        self.say(channel, PROMPT, session)
    }
}

impl Handler for Shell {
    type Error = russh::Error;

    async fn auth_none(&mut self, _: &str) -> Result<Auth, Self::Error> {
        Ok(self.refuse())
    }

    async fn auth_password(&mut self, user: &str, password: &str) -> Result<Auth, Self::Error> {
        let right = user == USERNAME && password == PASSWORD;
        Ok(match self.accepts {
            Accepts::Password if right => Auth::Accept,
            Accepts::PasswordAndCode if right => {
                self.password_given = true;
                only(MethodKind::KeyboardInteractive, true)
            }
            _ => self.refuse(),
        })
    }

    /// Before the client signs anything.
    async fn auth_publickey_offered(&mut self, user: &str, offer: PublicKeyOffer<'_>) -> Result<Auth, Self::Error> {
        let known = self
            .known
            .as_ref()
            .is_some_and(|known| known.key_data() == offer.public_key.key_data());
        Ok(if self.accepts == Accepts::Key && user == USERNAME && known {
            Auth::Accept
        } else {
            self.refuse()
        })
    }

    async fn auth_publickey(&mut self, user: &str, key: VerifiedPublicKey<'_>) -> Result<Auth, Self::Error> {
        let known = self
            .known
            .as_ref()
            .is_some_and(|known| known.key_data() == key.public_key.key_data());
        Ok(if self.accepts == Accepts::Key && user == USERNAME && known {
            Auth::Accept
        } else {
            self.refuse()
        })
    }

    async fn auth_keyboard_interactive<'a>(
        &'a mut self,
        user: &str,
        _: &str,
        response: Option<Response<'a>>,
    ) -> Result<Auth, Self::Error> {
        let (text, visible, right) = match self.accepts {
            Accepts::Questions => ("Password:", false, PASSWORD),
            Accepts::PasswordAndCode if self.password_given => ("Code:", true, CODE),
            _ => return Ok(self.refuse()),
        };
        let Some(mut response) = response else {
            return Ok(question(text, visible));
        };
        let given = response.next();
        Ok(if user == USERNAME && given.as_deref() == Some(right.as_bytes()) {
            Auth::Accept
        } else {
            self.refuse()
        })
    }

    async fn auth_succeeded(&mut self, _: &mut Session) -> Result<(), Self::Error> {
        note(&self.journal, SshSeen::SignedIn);
        Ok(())
    }

    async fn channel_open_session(
        &mut self,
        channel: Channel<Msg>,
        reply: ChannelOpenHandle,
        _: &mut Session,
    ) -> Result<(), Self::Error> {
        self.channels.insert(channel.id(), channel);
        reply.accept().await;
        Ok(())
    }

    async fn subsystem_request(
        &mut self,
        channel: ChannelId,
        name: &str,
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        let Some(opened) = self.channels.remove(&channel).filter(|_| name == "sftp") else {
            return session.channel_failure(channel);
        };
        session.channel_success(channel)?;
        russh_sftp::server::run(opened.into_stream(), Disk::new(self.home.clone())).await;
        Ok(())
    }

    async fn pty_request(
        &mut self,
        channel: ChannelId,
        name: &str,
        columns: u32,
        lines: u32,
        _: u32,
        _: u32,
        _: &[(Pty, u32)],
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        let name = name.to_owned();
        note(&self.journal, SshSeen::Terminal { name, columns, lines });
        session.channel_success(channel)
    }

    async fn shell_request(&mut self, channel: ChannelId, session: &mut Session) -> Result<(), Self::Error> {
        // It would fill up: the data comes to `data`.
        self.channels.remove(&channel);
        self.typed = Some(channel);
        session.channel_success(channel)?;
        self.say(channel, PROMPT, session)
    }

    async fn window_change_request(
        &mut self,
        _: ChannelId,
        columns: u32,
        lines: u32,
        _: u32,
        _: u32,
        _: &mut Session,
    ) -> Result<(), Self::Error> {
        note(&self.journal, SshSeen::Resize { columns, lines });
        Ok(())
    }

    async fn data(&mut self, channel: ChannelId, data: &[u8], session: &mut Session) -> Result<(), Self::Error> {
        if self.typed != Some(channel) {
            return Ok(());
        }
        note(&self.journal, SshSeen::Data(data.to_vec()));
        for byte in data {
            match byte {
                b'\r' => self.run(channel, session)?,
                0x7f => {
                    if self.line.pop().is_some() {
                        self.say(channel, "\x08 \x08", session)?;
                    }
                }
                byte if *byte >= b' ' => {
                    self.line.push(*byte);
                    session.data(channel, vec![*byte])?;
                }
                _ => {}
            }
        }
        Ok(())
    }
}
