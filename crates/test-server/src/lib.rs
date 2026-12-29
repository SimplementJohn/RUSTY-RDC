//! A small RDP server for the tests, and one for SSH in [`ssh`], bound to 127.0.0.1, with a made-up account.

mod desktop;
mod files;
pub mod ssh;

use std::net::SocketAddr;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;

use anyhow::Context as _;
use ironrdp::pdu::gcc::ChannelName;
use ironrdp::pdu::rdp::capability_sets::server_codecs_capabilities;
use ironrdp::pdu::rdp::server_error_info::ProtocolIndependentCode;
use ironrdp::server::{
    Credentials, ErrorInfo, ErrorInfoDisconnectHandle, RdpServer, ServerAutoReconnect, ServerEvent, TlsIdentityCtx,
};
use tokio::net::TcpListener;
use tokio::sync::{Notify, Semaphore, mpsc, oneshot, watch};

use crate::desktop::{Desktop, Input};

pub const USERNAME: &str = "demo";
pub const PASSWORD: &str = "demo-only";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Seen {
    Connected,
    Key {
        scancode: u8,
        extended: bool,
        pressed: bool,
    },
    /// The press of a character: UTF-16.
    Character(u16),
    MouseMove {
        x: u16,
        y: u16,
    },
    Resize {
        width: u16,
        height: u16,
    },
}

/// What the client did, shared by the server's handlers.
type Journal = Arc<Mutex<Vec<Seen>>>;

/// Stops when dropped.
pub struct TestServer {
    address: SocketAddr,
    journal: Journal,
    cut: Arc<Notify>,
    disconnect: ErrorInfoDisconnectHandle,
    events: mpsc::UnboundedSender<ServerEvent>,
    /// The nonsense is only sent while somebody could learn that it was.
    nonsense: Mutex<Option<oneshot::Receiver<()>>>,
    stop: watch::Sender<bool>,
    thread: Option<JoinHandle<()>>,
}

impl TestServer {
    /// Listens on a free port. The picture is a gradient that moves `updates_per_second` times a second.
    pub fn start(width: u16, height: u16, updates_per_second: u32) -> anyhow::Result<Self> {
        anyhow::ensure!(width > 0 && height > 0, "the desktop needs a size");
        let listener = std::net::TcpListener::bind("127.0.0.1:0").context("listen")?;
        listener.set_nonblocking(true).context("listen")?;
        let address = listener.local_addr().context("listen")?;

        let journal = Journal::default();
        let cut = Arc::new(Notify::new());
        let (stop, stopped) = watch::channel(false);
        let (ready, started) = std::sync::mpsc::channel();

        let desktop = Desktop::new((width, height), updates_per_second, journal.clone());
        let input = Input(journal.clone());
        let size = desktop.size_setter();
        // `RdpServer` cannot move between threads: its own thread builds it, and reports back.
        let thread = std::thread::Builder::new()
            .name("test-server".into())
            .spawn({
                let cut = cut.clone();
                move || {
                    let built =
                        build_runtime().and_then(|runtime| Ok((runtime, build_server(address, desktop, input)?)));
                    let (runtime, server) = match built {
                        Ok(built) => built,
                        Err(error) => return drop(ready.send(Err(error))),
                    };
                    let handles = (server.error_info_disconnect_handle(), server.event_sender().clone());
                    if ready.send(Ok(handles)).is_ok() {
                        runtime.block_on(serve(server, listener, &cut, stopped, || {
                            size.send_replace((width, height));
                        }));
                    }
                }
            })
            .context("start the server thread")?;
        let (disconnect, events) = started.recv().context("the server thread stopped")??;

        Ok(Self {
            address,
            journal,
            cut,
            disconnect,
            events,
            nonsense: Mutex::default(),
            stop,
            thread: Some(thread),
        })
    }

    pub fn address(&self) -> SocketAddr {
        self.address
    }

    /// What the server received since the last call.
    pub fn seen(&self) -> Vec<Seen> {
        std::mem::take(&mut *self.journal.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// Cuts the TCP connection without a goodbye.
    pub fn drop_connection(&self) {
        self.cut.notify_waiters();
    }

    /// Says something in the channel of the dynamic channels that no client understands.
    pub fn talk_nonsense(&self) {
        let (completion, sent) = oneshot::channel();
        *self.nonsense.lock().unwrap_or_else(PoisonError::into_inner) = Some(sent);
        let permit = Arc::new(Semaphore::new(1))
            .try_acquire_owned()
            .expect("the semaphore is new");
        // Fails only when the server is gone, and the session with it.
        let _ = self.events.send(ServerEvent::StaticChannelWithCompletion {
            name: ChannelName::from_static(b"drdynvc\0"),
            payload: vec![0xff; 4],
            completion,
            permit,
            is_current: Box::new(|| true),
        });
    }

    /// Ends the session the way an administrator does: the client is told why.
    pub fn end_session(&self) {
        // Fails only when the server is gone, and the session with it.
        let _ = self.disconnect.disconnect(ErrorInfo::ProtocolIndependentCode(
            ProtocolIndependentCode::RpcInitiatedDisconnect,
        ));
    }
}

impl Drop for TestServer {
    fn drop(&mut self) {
        self.stop.send_replace(true);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn build_runtime() -> anyhow::Result<tokio::runtime::Runtime> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .context("start the runtime")
}

/// NLA over TLS, with a self-signed certificate made for this server.
fn build_server(address: SocketAddr, desktop: Desktop, input: Input) -> anyhow::Result<RdpServer> {
    // Fails when a provider is installed already, which is as good.
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();

    let certificate = rcgen::generate_simple_self_signed(vec!["test-server.example".into()])?;
    let directory = tempfile::tempdir()?;
    let (certificate_path, key_path) = (directory.path().join("cert.pem"), directory.path().join("key.pem"));
    std::fs::write(&certificate_path, certificate.cert.pem())?;
    std::fs::write(&key_path, certificate.signing_key.serialize_pem())?;
    let identity = TlsIdentityCtx::init_from_paths(&certificate_path, &key_path)?;

    // The client announces these two IronRDP codecs because the server's crate turns them on in the code both share,
    // but it cannot decode them: the picture would stay black.
    let codecs = server_codecs_capabilities(&["qoi:off", "qoiz:off"]).map_err(anyhow::Error::msg)?;
    let mut server = RdpServer::builder()
        .with_addr(address)
        .with_hybrid(identity.make_acceptor()?, identity.pub_key)
        .with_input_handler(input)
        .with_display_handler(desktop)
        .with_bitmap_codecs(codecs)
        // The server replaces these bits each time a client connects.
        .with_auto_reconnect_cookie(Some(ServerAutoReconnect {
            logon_id: 1,
            random_bits: [0; 16],
        }))
        .build();
    server.set_credentials(Some(Credentials {
        username: USERNAME.into(),
        password: PASSWORD.into(),
        domain: None,
    }));
    Ok(server)
}

/// One connection at a time, until stopped.
async fn serve(
    mut server: RdpServer,
    listener: std::net::TcpListener,
    cut: &Notify,
    mut stopped: watch::Receiver<bool>,
    reset_size: impl Fn(),
) {
    let Ok(listener) = TcpListener::from_std(listener) else {
        return;
    };
    loop {
        let stream = tokio::select! {
            _ = stopped.wait_for(|stopped| *stopped) => return,
            accepted = listener.accept() => match accepted {
                Ok((stream, _)) => stream,
                Err(_) => continue,
            },
        };
        let _ = stream.set_nodelay(true);
        // What the client before asked for is forgotten.
        reset_size();
        tokio::select! {
            _ = stopped.wait_for(|stopped| *stopped) => return,
            // Dropping the connection's future closes its socket with nothing said over RDP or TLS.
            () = cut.notified() => {}
            // Refused sign-ins and lost clients end here: the test sees them from the client's side.
            _ = server.run_connection(stream) => {}
        }
    }
}

#[cfg(test)]
mod tests;
