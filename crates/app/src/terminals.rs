//! Connecting to an SSH server: sign-in, key of the server, its questions, until its window opens. Then the same again
//! when the user wants a lost connection back.

use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    rc::Rc,
};

use credentials::Kind;
use dialogs::{AskAnswer, Asked, AskedField, HostKeyQuestion, Progress};
use gpui_kit::*;
use rdpfile::{Protocol, Server, SshSignIn};
use ssh::{Event, Events, Failure, FailureKind, HostKey, Questions, Request, Session, SignIn, Size, Terminal};
use terminal::{Link, TerminalHandle};
use tokio::sync::oneshot;
use ui_kit::i18n::tr;
use zeroize::Zeroizing;

use crate::{
    client::{Client, answer},
    connection::Attempt,
    demo,
    groups::same_server,
    handle::Handle,
    log_file,
    sessions::Open,
    texts,
};

/// The name of the preference.
const TEXT_SIZE: &str = "terminal text size";
/// A passphrase belongs to a key, not to a user.
pub(crate) const KEY_USER: &str = "key";

/// One terminal, through all its connections.
pub(crate) struct Shell {
    attempt: Rc<Attempt>,
    host: String,
    port: u16,
    terminal: Terminal,
    /// Not always that of the saved server: a file does not say where it is.
    key_file: RefCell<PathBuf>,
    /// The keys the user has already did not do. Then what the saved server says is asked for.
    own_keys_refused: Cell<bool>,
    /// The key of the server the user said yes to, for the next try.
    trusted: RefCell<Option<String>>,
    /// The user asked for a new connection: the end of this one is not the end of the window.
    again: Cell<bool>,
    /// What was used last.
    known: RefCell<Option<Known>>,
    /// Dropping it disconnects.
    session: RefCell<Option<Session>>,
    /// Since its window opened.
    id: Cell<Option<u64>>,
    /// `None` before it opened, and once it closed.
    window: RefCell<Option<TerminalHandle>>,
    /// The user said no to a question of this connection: no need to tell that it failed.
    given_up: Cell<bool>,
}

#[derive(Clone)]
struct Known {
    username: String,
    sign_in: SignIn,
    /// Once the server accepted it.
    remember: bool,
}

impl Shell {
    fn new(attempt: Rc<Attempt>) -> Option<Self> {
        let (host, port) = ssh::split_address(&attempt.settings.address)?;
        let key_file = match &attempt.protocol {
            Protocol::Ssh(SshSignIn::Key(path)) => path.into(),
            _ => PathBuf::new(),
        };
        Some(Self {
            host: host.to_owned(),
            port,
            terminal: Terminal::new(Size::default()),
            key_file: RefCell::new(key_file),
            own_keys_refused: Cell::default(),
            trusted: RefCell::default(),
            again: Cell::default(),
            known: RefCell::default(),
            session: RefCell::default(),
            id: Cell::default(),
            window: RefCell::default(),
            given_up: Cell::default(),
            attempt,
        })
    }

    fn address(&self) -> String {
        ssh::join_address(&self.host, self.port)
    }

    fn window(&self) -> Option<TerminalHandle> {
        self.window.borrow().clone()
    }

    fn is_closed(&self) -> bool {
        self.id.get().is_some() && self.window.borrow().is_none()
    }

    fn server(&self) -> Option<&Server> {
        self.attempt.server.as_ref()
    }

    /// What was saved for this server.
    fn saved(&self, kind: Kind) -> Option<credentials::Saved> {
        credentials::load(kind, &self.server()?.id).ok().flatten()
    }
}

/// `&` marks an access key in our captions.
fn plain(text: &str) -> String {
    text.replace('&', "&&")
}

impl Client {
    pub(crate) fn connect_terminal(&mut self, attempt: Attempt, cx: &mut Context<Self>) {
        let address = attempt.settings.address.clone();
        let Some(shell) = Shell::new(Rc::new(attempt)) else {
            let text = tr(
                "L’adresse de ce serveur SSH n’est pas valable : {}",
                "The address of this SSH server is not valid: {}",
            )
            .replace("{}", &address);
            let done = answer(cx, |this: &mut Self, _: Option<()>, cx| this.stop_working(cx));
            return dialogs::message(self.owner(), texts::title(), &text, done, cx);
        };
        log_file::hide(&shell.host);
        self.find_shell_sign_in(Rc::new(shell), None, cx);
    }

    fn shell_owner(&self, shell: &Shell) -> isize {
        shell.window().map_or_else(|| self.owner(), |window| window.hwnd())
    }

    /// `refused`: what was wrong with the last one.
    fn find_shell_sign_in(&mut self, shell: Rc<Shell>, refused: Option<FailureKind>, cx: &mut Context<Self>) {
        let Protocol::Ssh(way) = shell.attempt.protocol.clone() else {
            return self.stop_working(cx);
        };
        let known = shell.known.borrow().clone();
        if let (Some(known), None) = (&known, refused) {
            return self.open_shell(shell, known.clone(), cx);
        }
        let username = known.map_or_else(|| shell.attempt.settings.username.clone(), |known| known.username);
        let own_keys = || {
            let can_try = !shell.own_keys_refused.get() && refused.is_none() && !shell.attempt.flags.prompts();
            let keys = self.own_keys.clone().filter(|_| can_try && !username.is_empty())?;
            Some(Known {
                username: username.clone(),
                sign_in: SignIn::Own(keys),
                remember: false,
            })
        };
        let sign_in = match &way {
            SshSignIn::Password => {
                let saved = shell
                    .saved(Kind::Saved)
                    // Another name than the saved one is a choice of the user.
                    .filter(|saved| username.is_empty() || username == saved.username)
                    .filter(|_| refused.is_none() && !shell.attempt.flags.prompts());
                let Some(saved) = saved else {
                    // As `ssh` does, before it asks for a password.
                    if let Some(known) = own_keys() {
                        return self.open_shell(shell, known, cx);
                    }
                    return self.ask_shell_sign_in(shell, way, username, refused, cx);
                };
                let known = Known {
                    username: saved.username,
                    sign_in: SignIn::Password(saved.password),
                    remember: false,
                };
                return self.open_shell(shell, known, cx);
            }
            SshSignIn::Key(_) if shell.key_file.borrow().as_os_str().is_empty() => {
                if let Some(known) = own_keys() {
                    return self.open_shell(shell, known, cx);
                }
                return self.choose_shell_key(shell, cx);
            }
            SshSignIn::Key(_) => SignIn::Key {
                file: shell.key_file.borrow().clone(),
                passphrase: shell.saved(Kind::Key).map(|saved| saved.password),
            },
            SshSignIn::Agent => SignIn::Agent,
        };
        if refused.is_some() || username.is_empty() {
            return self.ask_shell_sign_in(shell, way, username, refused, cx);
        }
        let known = Known {
            username,
            sign_in,
            remember: false,
        };
        self.open_shell(shell, known, cx);
    }

    fn ask_shell_sign_in(
        &mut self,
        shell: Rc<Shell>,
        way: SshSignIn,
        username: String,
        refused: Option<FailureKind>,
        cx: &mut Context<Self>,
    ) {
        let asks_password = way == SshSignIn::Password;
        let asks_passphrase = refused == Some(FailureKind::KeyLocked);
        let asks_username = asks_password || username.is_empty();
        let tried = match shell.known.borrow().as_ref().map(|known| &known.sign_in) {
            Some(SignIn::Key { passphrase, .. }) => passphrase.is_some(),
            _ => true,
        };
        let mut fields = Vec::with_capacity(2);
        if asks_username {
            fields.push(AskedField {
                caption: tr("Nom d’&utilisateur :", "&User name:").into(),
                visible: true,
                required: true,
                value: username.clone(),
            });
        }
        if asks_password || asks_passphrase {
            let caption = if asks_password {
                tr("Mot de &passe :", "&Password:")
            } else {
                tr("&Phrase secrète de la clé :", "&Passphrase of the key:")
            };
            fields.push(AskedField {
                caption: caption.into(),
                ..AskedField::default()
            });
        }
        let can_remember = shell.server().is_some() && !shell.attempt.flags.is_public();
        let remember = match (asks_password, asks_passphrase, cfg!(windows)) {
            (true, _, true) => tr(
                "&Enregistrer le mot de passe dans Windows",
                "&Save the password in Windows",
            ),
            (true, _, false) => tr(
                "&Enregistrer le mot de passe dans le trousseau",
                "&Save the password in the keyring",
            ),
            (_, true, true) => tr(
                "&Enregistrer la phrase secrète dans Windows",
                "Sa&ve the passphrase in Windows",
            ),
            (_, true, false) => tr(
                "&Enregistrer la phrase secrète dans le trousseau",
                "Sa&ve the passphrase in the keyring",
            ),
            _ => tr("&Retenir cet utilisateur", "&Remember this user"),
        };
        let remark = match refused {
            Some(FailureKind::KeyLocked) if tried => tr(
                "Cette phrase secrète n’ouvre pas la clé.",
                "This passphrase does not open the key.",
            ),
            Some(FailureKind::KeyLocked) | None => "",
            Some(_) => tr(
                "L’utilisateur ou le mot de passe n’est pas le bon.",
                "The user name or the password is wrong.",
            ),
        };
        let asked = Asked {
            heading: tr("Connexion à {}", "Connect to {}").replace("{}", &shell.host).into(),
            text: SharedString::default(),
            fields,
            remember: can_remember.then_some(remember),
            remark: remark.into(),
        };
        let owner = self.shell_owner(&shell);
        let done = answer(cx, move |this: &mut Self, given: Option<AskAnswer>, cx| {
            let Some(AskAnswer { answers, remember }) = given else {
                return this.shell_given_up(&shell, cx);
            };
            let mut answers = answers.into_iter();
            let username = if asks_username {
                answers.next().unwrap_or_default().trim().to_owned()
            } else {
                username
            };
            let secret = answers.next();
            let sign_in = match way {
                SshSignIn::Password => SignIn::Password(secret.unwrap_or_default()),
                SshSignIn::Key(_) => SignIn::Key {
                    file: shell.key_file.borrow().clone(),
                    passphrase: secret.or_else(|| shell.saved(Kind::Key).map(|saved| saved.password)),
                },
                SshSignIn::Agent => SignIn::Agent,
            };
            let known = Known {
                username,
                sign_in,
                remember,
            };
            this.open_shell(shell, known, cx);
        });
        dialogs::ask(owner, "SSH", asked, done, cx);
    }

    /// For a server of a file, which only says that it wants a key.
    fn choose_shell_key(&mut self, shell: Rc<Shell>, cx: &mut Context<Self>) {
        let title = tr("Choisir une clé privée", "Choose a private key");
        let chosen = win::dialogs::open_key(self.shell_owner(&shell), title, None);
        cx.spawn(async move |this, cx| {
            let chosen = chosen.await;
            _ = this.update(cx, |this, cx| match chosen {
                Ok(Some(path)) => {
                    *shell.key_file.borrow_mut() = path;
                    this.find_shell_sign_in(shell, None, cx);
                }
                Ok(None) => this.shell_given_up(&shell, cx),
                Err(error) => {
                    log::error!("the file dialog does not open: {error}");
                    this.shell_given_up(&shell, cx);
                }
            });
        })
        .detach();
    }

    fn open_shell(&mut self, shell: Rc<Shell>, known: Known, cx: &mut Context<Self>) {
        // Its window may have closed during a question.
        if shell.is_closed() {
            return;
        }
        log_file::hide(&known.username);
        log::info!("connecting to an SSH server");
        let request = Request {
            host: shell.host.clone(),
            port: shell.port,
            username: known.username.clone(),
            sign_in: known.sign_in.clone(),
        };
        *shell.known.borrow_mut() = Some(known);
        shell.given_up.set(false);
        let (session, events) = match Session::start(request, &shell.terminal) {
            Ok(started) => started,
            Err(error) => {
                let failure = Failure {
                    kind: FailureKind::Protocol,
                    detail: error.to_string(),
                };
                return self.shell_ended(shell, Some(failure), cx);
            }
        };
        *shell.session.borrow_mut() = Some(session);
        let progress = match shell.window() {
            Some(window) => {
                window.set_link(Link::Connecting, cx);
                None
            }
            None => {
                let cancelled = {
                    let shell = shell.clone();
                    // The last event ends the attempt.
                    Box::new(move |_: &mut App| {
                        if let Some(session) = &*shell.session.borrow() {
                            session.disconnect();
                        }
                    })
                };
                Some(dialogs::progress(self.owner(), &shell.host, cancelled, cx))
            }
        };
        cx.spawn(async move |this, cx| follow(shell, events, progress, this, cx).await)
            .detach();
    }

    fn check_host_key(&mut self, shell: Rc<Shell>, key: HostKey, reply: oneshot::Sender<bool>, cx: &mut Context<Self>) {
        let address = shell.address();
        let known = match self.store.as_ref().map(|store| store.host_key(&address)).transpose() {
            Ok(known) => known.flatten(),
            // Not as if it were the first time: the user would accept any key.
            Err(error) => {
                log::error!("the keys of the servers cannot be read: {error}");
                shell.given_up.set(true);
                let text = texts::error(
                    "Les clés des serveurs connus ne peuvent pas être lues. La connexion est refusée par prudence.",
                    "The keys of the known servers cannot be read. The connection is refused to be safe.",
                    &error,
                );
                return self.tell(&text, cx);
            }
        };
        let is_trusted = shell.trusted.borrow().as_ref() == Some(&key.fingerprint);
        if is_trusted || known.as_deref() == Some(&key.fingerprint) {
            _ = reply.send(true);
            return;
        }
        let asked = HostKeyQuestion {
            host: address.clone(),
            algorithm: key.algorithm,
            fingerprint: key.fingerprint.clone(),
            known,
        };
        let owner = self.shell_owner(&shell);
        let done = answer(cx, move |this: &mut Self, yes: Option<()>, _| {
            if yes.is_some() {
                *shell.trusted.borrow_mut() = Some(key.fingerprint.clone());
            }
            // Closing the question means no.
            if yes.is_none() {
                shell.given_up.set(true);
            } else if !shell.attempt.flags.is_public()
                && let Some(Err(error)) = this
                    .store
                    .as_ref()
                    .map(|store| store.set_host_key(&address, &key.fingerprint))
            {
                log::warn!("the key of the server is not remembered: {error}");
            }
            // Without a listener any more, the connection is over already.
            _ = reply.send(yes.is_some());
        });
        dialogs::host_key(owner, asked, done, cx);
    }

    fn answer_questions(
        &mut self,
        shell: Rc<Shell>,
        asked: Questions,
        reply: oneshot::Sender<Vec<Zeroizing<String>>>,
        cx: &mut Context<Self>,
    ) {
        let fields = asked.questions.iter().map(|question| AskedField {
            caption: if asked.passphrase.is_some() {
                tr("&Phrase secrète de la clé :", "&Passphrase of the key:").into()
            } else if question.text.is_empty() {
                tr("Mot de &passe :", "&Password:").into()
            } else {
                plain(&question.text)
            },
            visible: question.visible,
            ..AskedField::default()
        });
        let (heading, text) = match &asked.passphrase {
            Some(passphrase) => {
                let wrong = tr(
                    "Cette phrase secrète n’ouvre pas la clé.",
                    "This passphrase does not open the key.",
                );
                let other = tr(
                    "Laissez vide pour vous connecter autrement.",
                    "Leave it empty to sign in another way.",
                );
                let heading = tr("Votre clé {} est protégée", "Your key {} is protected");
                let text = passphrase.again.then_some(wrong).into_iter().chain([other]);
                (heading.replace("{}", &passphrase.key), text.collect::<Vec<_>>())
            }
            // Whose words these are: the server could ask for anything.
            None => {
                let text = [asked.title.as_str(), asked.text.as_str()];
                let text = text.into_iter().filter(|text| !text.is_empty());
                (
                    tr("{} demande :", "{} asks:").replace("{}", &shell.host),
                    text.collect(),
                )
            }
        };
        let asked = Asked {
            heading: heading.into(),
            text: text.join("\n").into(),
            fields: fields.collect(),
            ..Asked::default()
        };
        let owner = self.shell_owner(&shell);
        let done = answer(cx, move |_: &mut Self, given: Option<AskAnswer>, _| match given {
            // Without a listener any more, the connection is over already.
            Some(given) => _ = reply.send(given.answers),
            None => shell.given_up.set(true),
        });
        dialogs::ask(owner, "SSH", asked, done, cx);
    }

    fn shell_connected(&mut self, shell: &Rc<Shell>, cx: &mut Context<Self>) {
        self.remember_shell(shell, cx);
        if let (Some(id), Some(window)) = (shell.id.get(), shell.window()) {
            log::info!("the terminal is connected again");
            window.set_link(Link::Connected, cx);
            return self.set_connected(id, true, cx);
        }
        log::info!("the terminal opens");
        self.hide_launcher(cx);
        let member = shell.attempt.member;
        let id = member.unwrap_or_else(|| self.sessions.new_id());
        let of_group = member.and_then(|id| self.sessions.member(id));
        let name = of_group.map(|member| &member.server).or(shell.server());
        let name = name.map_or(shell.host.as_str(), Server::title).to_owned();
        let server = shell.server().map(|server| server.id.clone());
        let this = cx.weak_entity();
        let place = self.place_for_new(cx);
        let monitor = place.as_ref().and_then(|place| place.monitor);
        let options = terminal::Options {
            title: texts::terminal_title(&name).into(),
            face: self.face_of(member, server.as_deref()),
            show: place.map(|place| place.show()),
            text_size: self.text_size(),
            set_text_size: self.text_size_setter(cx),
            switch: Rc::new({
                let this = this.clone();
                move |tile, cx| _ = this.update(cx, |this, cx| this.switch_to_tile(tile, cx))
            }),
            arranged: Rc::new({
                let this = this.clone();
                move |cx| _ = this.update(cx, |this, cx| this.arranged(id, cx))
            }),
            reconnect: Rc::new({
                let (this, shell) = (this.clone(), Rc::downgrade(shell));
                move |cx| {
                    let Some(shell) = shell.upgrade() else { return };
                    if let Some(session) = &*shell.session.borrow() {
                        // Its end starts the next one.
                        shell.again.set(true);
                        return session.disconnect();
                    }
                    _ = this.update(cx, |this, cx| this.find_shell_sign_in(shell, None, cx));
                }
            }),
            files: Rc::new({
                let shell = Rc::downgrade(shell);
                move |_| {
                    let shell = shell.upgrade()?;
                    let opening = shell.session.borrow().as_ref()?.files();
                    Some(Box::pin(opening) as _)
                }
            }),
            downloads: Rc::new(win::process::downloads),
            measure: Rc::new({
                let shell = Rc::downgrade(shell);
                move |every, _| {
                    let Some(shell) = shell.upgrade() else { return };
                    if let Some(session) = &*shell.session.borrow() {
                        session.measure(every);
                    }
                }
            }),
        };
        let ended = Box::new({
            let shell = shell.clone();
            move |cx: &mut App| {
                shell.window.borrow_mut().take();
                shell.session.borrow_mut().take();
                shell.known.borrow_mut().take();
                _ = this.update(cx, |this, cx| this.session_ended(id, None, cx));
            }
        });
        let handle = terminal::open(shell.terminal.clone(), options, ended, cx);
        handle.set_fullscreen(monitor.is_some(), cx);
        shell.id.set(Some(id));
        *shell.window.borrow_mut() = Some(handle.clone());
        let open = Open {
            id,
            handle: Handle::Ssh(handle),
            host: shell.host.clone(),
            name,
            server,
            connected: true,
        };
        self.add_session(open, cx);
        // Free for another connection.
        self.stop_working(cx);
    }

    /// Only what worked is worth keeping.
    fn remember_shell(&mut self, shell: &Shell, cx: &mut Context<Self>) {
        let Some(known) = shell.known.borrow().clone().filter(|known| known.remember) else {
            return;
        };
        if let Some(known) = &mut *shell.known.borrow_mut() {
            known.remember = false;
        }
        let Some(server) = shell.server() else { return };
        // It may have become another server since this terminal opened, or be gone: the password is not for that one.
        let is_still_there = self.card(&server.id).is_some_and(|card| {
            let username = |server: &Server| server.document.str("username").unwrap_or_default().to_owned();
            let now = username(&card.server);
            card.server.protocol == server.protocol
                && same_server(&card.server, server)
                && (now == username(server) || now == known.username)
        });
        if !is_still_there {
            return;
        }
        let saved = match &known.sign_in {
            SignIn::Password(password) => credentials::save(Kind::Saved, &server.id, &known.username, password),
            SignIn::Key {
                passphrase: Some(passphrase),
                ..
            } => credentials::save(Kind::Key, &server.id, KEY_USER, passphrase),
            _ => Ok(()),
        };
        if let Err(error) = saved {
            log::warn!("a sign-in is not saved: {error}");
        }
        self.remember_username(&server.id, &known.username, cx);
    }

    /// The user closed a question.
    fn shell_given_up(&mut self, shell: &Shell, cx: &mut Context<Self>) {
        if shell.is_closed() {
            return;
        }
        match shell.window() {
            Some(window) => {
                let failure = Failure {
                    kind: FailureKind::Lost,
                    detail: String::new(),
                };
                window.set_link(Link::Lost(failure), cx);
            }
            None => self.stop_working(cx),
        }
    }

    fn shell_ended(&mut self, shell: Rc<Shell>, failure: Option<Failure>, cx: &mut Context<Self>) {
        shell.session.borrow_mut().take();
        if shell.is_closed() {
            return;
        }
        let window = shell.window();
        if shell.again.take()
            && let Some(window) = &window
        {
            if let Some(id) = shell.id.get() {
                self.set_connected(id, false, cx);
            }
            window.set_link(Link::Connecting, cx);
            return self.find_shell_sign_in(shell, None, cx);
        }
        let Some(failure) = failure else {
            log::info!("the shell is over");
            return match window {
                Some(window) => window.close(cx),
                None => self.stop_working(cx),
            };
        };
        log::warn!("the SSH connection failed, {:?}: {}", failure.kind, failure.detail);
        if let Some(id) = shell.id.get() {
            self.set_connected(id, false, cx);
        }
        if shell.given_up.get() {
            return self.shell_given_up(&shell, cx);
        }
        if failure.kind == FailureKind::NoKey {
            shell.own_keys_refused.set(true);
            shell.known.borrow_mut().take();
            return self.find_shell_sign_in(shell, None, cx);
        }
        if matches!(failure.kind, FailureKind::SignIn | FailureKind::KeyLocked) {
            return self.find_shell_sign_in(shell, Some(failure.kind), cx);
        }
        match window {
            Some(window) => window.set_link(Link::Lost(failure), cx),
            None => {
                let done = answer(cx, |this: &mut Self, _: Option<()>, cx| this.stop_working(cx));
                dialogs::ssh_failure(self.owner(), &shell.host, &failure, done, cx);
            }
        }
    }

    fn text_size(&self) -> f32 {
        let saved = self.store.as_ref().and_then(|store| store.preference(TEXT_SIZE));
        let saved = saved.and_then(|saved| saved.parse().ok());
        saved.unwrap_or(terminal::DEFAULT_SIZE)
    }

    fn text_size_setter(&self, cx: &Context<Self>) -> terminal::SetTextSize {
        let this = cx.weak_entity();
        Rc::new(move |size, cx| {
            _ = this.update(cx, |this, _| {
                let saved = this
                    .store
                    .as_ref()
                    .map(|store| store.set_preference(TEXT_SIZE, &size.to_string()));
                if let Some(Err(error)) = saved {
                    log::warn!("the size of the text is not saved: {error}");
                }
            });
        })
    }

    /// `--demo:terminal`: a made-up screen, over no connection at all.
    pub(crate) fn show_demo_terminal(&self, cx: &mut Context<Self>) {
        let terminal = Terminal::new(Size::default());
        terminal.show(&demo::terminal());
        let options = terminal::Options {
            title: texts::terminal_title(tr("Site web", "Web site")).into(),
            face: None,
            text_size: self.text_size(),
            set_text_size: Rc::new(|_, _| {}),
            switch: Rc::new(|_, _| {}),
            arranged: Rc::new(|_| {}),
            show: None,
            reconnect: Rc::new(|_| {}),
            measure: Rc::new(|_, _| {}),
            files: Rc::new(|_| None),
            downloads: Rc::new(|| None),
        };
        terminal::open(terminal, options, Box::new(|cx| cx.quit()), cx);
    }
}

/// Until this connection is over. Its window may stay.
async fn follow(
    shell: Rc<Shell>,
    mut events: Events,
    mut progress: Option<Progress>,
    client: WeakEntity<Client>,
    cx: &mut AsyncApp,
) {
    while let Some(event) = events.recv().await {
        let shell = shell.clone();
        match event {
            Event::HostKey { key, reply } => {
                _ = client.update(cx, |client, cx| client.check_host_key(shell, key, reply, cx));
            }
            Event::Questions { asked, reply } => {
                _ = client.update(cx, |client, cx| client.answer_questions(shell, asked, reply, cx));
            }
            Event::Connected => {
                drop(progress.take());
                _ = client.update(cx, |client, cx| client.shell_connected(&shell, cx));
            }
            Event::Ended(failure) => {
                drop(progress.take());
                _ = client.update(cx, |client, cx| client.shell_ended(shell, failure, cx));
                return;
            }
            event => {
                if let Some(window) = shell.window() {
                    cx.update(|cx| window.handle(event, cx));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use credentials::Kind;
    use gpui_kit::{AppContext as _, Entity, TestAppContext, VisualTestContext};
    use rdpfile::{Document, Protocol, Server, SshSignIn, Store, Value};
    use test_server::{
        PASSWORD, USERNAME,
        ssh::{Accepts, SshSeen, SshServer},
    };

    use crate::{arguments::Arguments, client::Client};

    /// What a test saves in the Credential Manager is removed, also when the test fails.
    struct Forget(String);

    impl Drop for Forget {
        fn drop(&mut self) {
            _ = credentials::delete(Kind::Saved, &self.0);
        }
    }

    fn client(cx: &mut TestAppContext, server: &SshServer, store: &Store) -> (Entity<Client>, String) {
        ui_kit::i18n::set_french(false);
        cx.update(gpui_kit::init);
        // The server runs in threads of its own.
        cx.executor().allow_parking();
        let mut saved = Server::new(Document::default());
        saved.protocol = Protocol::Ssh(SshSignIn::Password);
        saved
            .document
            .set("full address", Value::Str(server.address().to_string()));
        saved.document.set("username", Value::Str(USERNAME.into()));
        store.save_server(&saved).unwrap();
        let client = cx.new(|_| Client::new(Arguments::default(), Some(store.clone())));
        client.update(cx, |client, cx| client.reload_servers(cx));
        (client, saved.id)
    }

    fn until(cx: &mut TestAppContext, what: &str, mut done: impl FnMut(&mut TestAppContext) -> bool) {
        for _ in 0..2000 {
            cx.run_until_parked();
            if done(cx) {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("waited for {what}, {} windows", cx.windows().len());
    }

    /// The last window, once there are so many.
    fn window(cx: &mut TestAppContext, count: usize) -> VisualTestContext {
        until(cx, "a window", |cx| cx.windows().len() == count);
        let last = *cx.windows().last().unwrap();
        VisualTestContext::from_window(last, cx)
    }

    #[gpui_kit::test]
    fn a_terminal_opens_comes_back_after_a_cut_and_ends_with_its_shell(cx: &mut TestAppContext) {
        let server = SshServer::start(Accepts::Password, None).unwrap();
        let folder = tempfile::tempdir().unwrap();
        let store = Store::new(folder.path().into(), None);
        let (client, id) = client(cx, &server, &store);
        let _forget = Forget(id.clone());
        let address = server.address().to_string();
        client.update(cx, |client, cx| client.connect_server(&id, cx));

        let mut question = window(cx, 1);
        question.simulate_input("wrong");
        question.simulate_keystrokes("enter");
        // Its key is new here.
        let mut question = window(cx, 2);
        let progress = cx.windows()[0];
        question.simulate_keystrokes("alt-y");
        until(cx, "the key kept", |_| store.host_key(&address).unwrap().is_some());
        assert_eq!(store.host_key(&address).unwrap().as_deref(), Some(server.fingerprint()));
        // Asked again, and only for the password: the key is known now.
        until(cx, "the question", |cx| !cx.windows().contains(&progress));
        let mut question = window(cx, 1);
        question.simulate_input(PASSWORD);
        question.simulate_keystrokes("alt-s enter");
        let connected = |cx: &mut TestAppContext, wanted: bool| {
            client.read_with(cx, |client, _| {
                let open = &client.sessions.open;
                open.len() == 1 && open[0].connected == wanted && !client.working
            })
        };
        until(cx, "the terminal", |cx| connected(cx, true));
        // Then the dock.
        let shown = cx.windows();
        let mut terminal = VisualTestContext::from_window(shown[0], cx);
        let saved = credentials::load(Kind::Saved, &id).unwrap().unwrap();
        assert_eq!((saved.username.as_str(), saved.password.as_str()), (USERNAME, PASSWORD));

        server.drop_connection();
        until(cx, "the cut", |cx| connected(cx, false));
        // Without any question.
        terminal.simulate_keystrokes("enter");
        until(cx, "the connection again", |cx| connected(cx, true));
        assert_eq!(cx.windows(), shown);

        terminal.simulate_input("exit");
        terminal.simulate_keystrokes("enter");
        until(cx, "the end", |cx| {
            client.read_with(cx, |client, _| client.sessions.open.is_empty())
        });
        until(cx, "the window gone", |cx| !cx.windows().contains(&shown[0]));
        let signed_in = server.seen().iter().filter(|seen| **seen == SshSeen::SignedIn).count();
        assert_eq!(signed_in, 2);
    }

    #[gpui_kit::test]
    fn the_user_can_ask_for_a_new_connection(cx: &mut TestAppContext) {
        let server = SshServer::start(Accepts::Password, None).unwrap();
        let folder = tempfile::tempdir().unwrap();
        let store = Store::new(folder.path().into(), None);
        let (client, id) = client(cx, &server, &store);
        let _forget = Forget(id.clone());
        store
            .set_host_key(&server.address().to_string(), server.fingerprint())
            .unwrap();
        credentials::save(Kind::Saved, &id, USERNAME, PASSWORD).unwrap();
        client.update(cx, |client, cx| client.connect_server(&id, cx));
        let mut signed_in = 0;
        let is_there = |client: &Client| client.sessions.open.len() == 1 && client.sessions.open[0].connected;
        until(cx, "the terminal", |cx| {
            client.read_with(cx, |client, _| is_there(client) && !client.working)
        });
        let session = client.read_with(cx, |client, _| client.sessions.open[0].id);
        client.update(cx, |client, cx| client.ask_remote(session, dock::Remote::Reconnect, cx));
        until(cx, "the second connection", |cx| {
            // What it saw since the last time.
            signed_in += server.seen().iter().filter(|seen| **seen == SshSeen::SignedIn).count();
            signed_in == 2 && client.read_with(cx, |client, _| is_there(client))
        });
        client.read_with(cx, |client, _| {
            assert_eq!(client.sessions.open[0].id, session, "the same window")
        });
    }

    #[gpui_kit::test]
    fn a_password_is_asked_once_the_keys_of_the_user_did_not_do(cx: &mut TestAppContext) {
        let server = SshServer::start(Accepts::Password, None).unwrap();
        let folder = tempfile::tempdir().unwrap();
        let store = Store::new(folder.path().into(), None);
        let (client, id) = client(cx, &server, &store);
        let _forget = Forget(id.clone());
        let key = test_server::ssh::new_key().unwrap();
        std::fs::write(folder.path().join("id_ed25519"), key).unwrap();
        client.update(cx, |client, cx| {
            client.own_keys = Some(ssh::OwnKeys {
                folder: folder.path().into(),
                agent: false,
            });
            client.connect_server(&id, cx);
        });
        // The key of the server comes first: a key of the user was on its way.
        let mut question = window(cx, 2);
        let progress = cx.windows()[0];
        question.simulate_keystrokes("alt-y");
        until(cx, "the password", |cx| !cx.windows().contains(&progress));
        let mut question = window(cx, 1);
        question.simulate_input(PASSWORD);
        question.simulate_keystrokes("enter");
        until(cx, "the terminal", |cx| {
            client.read_with(cx, |client, _| client.sessions.open.len() == 1 && !client.working)
        });
        let signed_in = server.seen().iter().filter(|seen| **seen == SshSeen::SignedIn).count();
        assert_eq!(signed_in, 1);
    }

    #[gpui_kit::test]
    fn the_sessions_share_one_window_until_the_user_separates_them(cx: &mut TestAppContext) {
        let servers = [(); 3].map(|()| SshServer::start(Accepts::Password, None).unwrap());
        let folder = tempfile::tempdir().unwrap();
        let store = Store::new(folder.path().into(), None);
        let mut ids = Vec::new();
        let mut last = None;
        for server in &servers {
            let (client, id) = client(cx, server, &store);
            credentials::save(Kind::Saved, &id, USERNAME, PASSWORD).unwrap();
            let address = server.address().to_string();
            store.set_host_key(&address, server.fingerprint()).unwrap();
            ids.push(Forget(id));
            last = Some(client);
        }
        // The last one knows all three.
        let client = last.unwrap();
        for (count, id) in ids.iter().enumerate() {
            client.update(cx, |client, cx| client.connect_server(&id.0, cx));
            until(cx, "a terminal", |cx| {
                client.read_with(cx, |client, _| {
                    client.sessions.open.len() == count + 1 && !client.working
                })
            });
        }
        let on_screen = |cx: &mut TestAppContext| -> Vec<usize> {
            client.read_with(cx, |client, cx| {
                let place = |id: &str| ids.iter().position(|known| known.0 == id).unwrap();
                let open = client.sessions.open.iter();
                let seen = open.filter(|open| !client.is_hidden(open, cx));
                seen.map(|open| place(open.server.as_deref().unwrap())).collect()
            })
        };
        assert_eq!(on_screen(cx), [2], "the new one takes the place");
        client.update(cx, |client, cx| assert!(client.switch_to_server(&ids[0].0, cx)));
        assert_eq!(on_screen(cx), [0]);

        // The end of one that is hidden changes nothing.
        let close = |cx: &mut TestAppContext, index: usize| {
            let handle = client.read_with(cx, |client, _| {
                let mut open = client.sessions.open.iter();
                let found = open.find(|open| open.server.as_ref() == Some(&ids[index].0));
                found.unwrap().handle.clone()
            });
            cx.update(|cx| handle.close(cx));
            cx.run_until_parked();
        };
        close(cx, 1);
        assert_eq!(on_screen(cx), [0]);

        client.update(cx, |client, cx| client.set_separate(true, cx));
        assert_eq!(on_screen(cx), [0, 2]);
        assert_eq!(store.preference("separate windows").as_deref(), Some("on"));
        client.update(cx, |client, cx| client.set_separate(false, cx));
        assert_eq!(on_screen(cx), [0]);
        assert_eq!(store.preference("separate windows").as_deref(), Some("off"));

        // The end of the one on the screen shows the next.
        close(cx, 0);
        assert_eq!(on_screen(cx), [2]);
        client.read_with(cx, |client, _| {
            assert_eq!(client.sessions.active, client.sessions.shown);
        });
        close(cx, 2);
        assert_eq!(on_screen(cx), Vec::<usize>::new());
    }

    #[gpui_kit::test]
    fn the_modes_are_read_again(cx: &mut TestAppContext) {
        let folder = tempfile::tempdir().unwrap();
        let store = Store::new(folder.path().into(), None);
        let modes = |cx: &mut TestAppContext| {
            let client = cx.new(|_| Client::new(Arguments::default(), Some(store.clone())));
            client.update(cx, |client, _| {
                client.read_modes();
                (client.sessions.separate, client.sessions.outside)
            })
        };
        assert_eq!(modes(cx), (false, false), "one window, with the dock in it");
        store.set_preference("separate windows", "on").unwrap();
        store.set_preference("dock in window", "off").unwrap();
        assert_eq!(modes(cx), (true, true));
    }

    #[gpui_kit::test]
    fn a_changed_key_is_refused_by_default(cx: &mut TestAppContext) {
        let server = SshServer::start(Accepts::Password, None).unwrap();
        let folder = tempfile::tempdir().unwrap();
        let store = Store::new(folder.path().into(), None);
        let (client, id) = client(cx, &server, &store);
        let _forget = Forget(id.clone());
        credentials::save(Kind::Saved, &id, USERNAME, PASSWORD).unwrap();
        let address = server.address().to_string();
        store.set_host_key(&address, "SHA256:former").unwrap();
        client.update(cx, |client, cx| client.connect_server(&id, cx));
        // Over the progress.
        let mut question = window(cx, 2);
        question.simulate_keystrokes("enter");
        until(cx, "the end", |cx| client.read_with(cx, |client, _| !client.working));
        assert_eq!(store.host_key(&address).unwrap().as_deref(), Some("SHA256:former"));
        assert!(client.read_with(cx, |client, _| client.sessions.open.is_empty()));
        assert!(cx.windows().is_empty(), "nothing more to say");
        assert!(credentials::load(Kind::Saved, &id).unwrap().is_some());
    }
}
