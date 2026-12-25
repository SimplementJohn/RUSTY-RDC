//! One attempt to connect at a time: sign-in, progress, certificate, until the window of the session opens.

use std::rc::Rc;

use credentials::Kind;
use dialogs::{Progress, SignInAnswer};
use engine::{CertificateInfo, CertificateReply, Event, Events, Failure, FailureKind, Request, Session, SignIn};
use gpui_kit::*;
use rdpfile::{Document, GatewayUsage, Protocol, Server, Settings};
use session::SessionHandle;
use win::monitors::Monitor;

use crate::{
    arguments::Arguments,
    client::{Client, answer, same_address},
    desktop,
    handle::Handle,
    log_file,
    sessions::Open,
    texts,
};

/// The name of the preference.
const UDP: &str = "udp";
/// The charts that stay on the screen.
const PINS: &str = "pinned stats";

/// One try to connect: what the user asked for, before the sign-in is known.
pub(crate) struct Attempt {
    pub protocol: Protocol,
    pub settings: Settings,
    pub document: Document,
    /// The saved one, when it comes from there.
    pub server: Option<Server>,
    /// Its place in the open group.
    pub member: Option<u64>,
    /// A `.rdp` file, which only "Save" changes.
    pub from_file: bool,
    pub flags: Flags,
}

/// What the command line asks for that no file says.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Flags {
    admin: bool,
    public: bool,
    prompt: bool,
    restricted_admin: bool,
    remote_guard: bool,
}

impl Flags {
    pub fn of(arguments: &Arguments) -> Self {
        Self {
            admin: arguments.admin,
            public: arguments.public,
            prompt: arguments.prompt,
            restricted_admin: arguments.restricted_admin,
            remote_guard: arguments.remote_guard,
        }
    }

    /// Nothing is remembered.
    pub fn is_public(self) -> bool {
        self.public
    }

    /// For a password, whatever is saved.
    pub fn prompts(self) -> bool {
        self.prompt
    }
}

/// Sign-ins to keep once the server accepted them.
#[derive(Default)]
struct ToSave {
    server: Option<SignIn>,
    gateway: Option<SignIn>,
}

impl Client {
    pub(crate) fn connect(&mut self, cx: &mut Context<Self>) {
        let settings = self.settings(cx);
        // At another address it is not that server any more, and its password must not go there.
        let server = self.editing.as_ref().map(|editing| &editing.server);
        let server = server.filter(|server| same_address(server.address(), &settings.address));
        let attempt = Attempt {
            protocol: Protocol::Rdp,
            server: server.cloned(),
            member: None,
            document: self.current_document(&settings),
            settings,
            // The settings of a saved server are not those of the user either.
            from_file: self.file.is_some() || self.editing.is_some(),
            flags: self.flags,
        };
        self.try_to_connect(attempt, cx);
    }

    /// To the session that is open already, if there is one.
    pub(crate) fn connect_server(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.switch_to_server(id, cx) {
            return;
        }
        let Some(card) = self.card(id) else { return };
        let attempt = Attempt {
            protocol: card.server.protocol.clone(),
            settings: Settings::from_document(&card.server.document),
            document: card.server.document.clone(),
            server: Some(card.server),
            member: None,
            from_file: false,
            flags: self.flags,
        };
        self.try_to_connect(attempt, cx);
    }

    /// After the attempt in progress.
    pub(crate) fn connect_when_free(&mut self, attempt: Attempt, cx: &mut Context<Self>) {
        if self.working {
            self.sessions.waiting.push_back(attempt);
        } else {
            self.try_to_connect(attempt, cx);
        }
    }

    fn try_to_connect(&mut self, attempt: Attempt, cx: &mut Context<Self>) {
        if self.working {
            return self.show_pending(cx);
        }
        let settings = &attempt.settings;
        if settings.address.trim().is_empty() {
            return self.tell(&texts::request_error(&engine::RequestError::NoAddress), cx);
        }
        for name in [&settings.address, &settings.username, &settings.gateway.host] {
            log_file::hide(name);
        }
        if let Some(server) = &attempt.server {
            log_file::hide(&server.name);
        }
        self.sessions.attempting = attempt.member;
        self.working = true;
        self.set_busy(true, cx);
        if attempt.protocol.is_ssh() {
            return self.connect_terminal(attempt, cx);
        }
        self.find_sign_in(Rc::new(attempt), false, cx);
    }

    /// The attempt is over: back to the launcher, or the end when there is nothing left.
    pub(crate) fn stop_working(&mut self, cx: &mut Context<Self>) {
        self.working = false;
        self.sessions.attempting = None;
        self.set_busy(false, cx);
        self.refresh_environment(cx);
        while !self.working
            && let Some(next) = self.sessions.waiting.pop_front()
        {
            self.try_to_connect(next, cx);
        }
        // The dialog that led here may still be open: its end calls this again.
        self.after_sessions(cx);
    }

    /// `refused`: the server did not accept the last one.
    fn find_sign_in(&mut self, attempt: Rc<Attempt>, refused: bool, cx: &mut Context<Self>) {
        let settings = &attempt.settings;
        if !refused && !settings.always_ask_credentials && !attempt.flags.prompt {
            let wanted = &settings.username;
            // Another name than the saved one is a choice of the user.
            let load = |kind, host: &str| {
                let saved = credentials::load(kind, host).ok().flatten();
                saved.filter(|saved| wanted.is_empty() || wanted.eq_ignore_ascii_case(&saved.username))
            };
            let of_server = attempt.server.as_ref().and_then(|server| load(Kind::Saved, &server.id));
            if let Some(saved) = of_server.or_else(|| load(Kind::Server, &settings.address)) {
                let sign_in = SignIn {
                    username: saved.username,
                    password: saved.password,
                };
                return self.find_gateway_sign_in(attempt, sign_in, ToSave::default(), cx);
            }
        }
        let (host, username) = (settings.address.clone(), settings.username.clone());
        let done = answer(
            cx,
            move |this: &mut Self, given: Option<SignInAnswer>, cx| match given {
                Some(given) => {
                    let to_save = ToSave {
                        server: given.remember.then(|| given.sign_in.clone()),
                        gateway: None,
                    };
                    this.find_gateway_sign_in(attempt, given.sign_in, to_save, cx);
                }
                None => this.stop_working(cx),
            },
        );
        dialogs::sign_in(self.owner(), &host, &username, refused, done, cx);
    }

    fn find_gateway_sign_in(
        &mut self,
        attempt: Rc<Attempt>,
        sign_in: SignIn,
        mut to_save: ToSave,
        cx: &mut Context<Self>,
    ) {
        let gateway = &attempt.settings.gateway;
        let host = gateway.host.trim().to_owned();
        if !matches!(gateway.usage, GatewayUsage::Use { .. }) || host.is_empty() {
            return self.start_session(attempt, sign_in, None, to_save, cx);
        }
        let refused = self
            .gateway_refused
            .take()
            .is_some_and(|refused| same_address(&refused, &host));
        if !refused {
            if let Ok(Some(saved)) = credentials::load(Kind::Gateway, &host) {
                let saved = SignIn {
                    username: saved.username,
                    password: saved.password,
                };
                return self.start_session(attempt, sign_in, Some(saved), to_save, cx);
            }
            if gateway.share_credentials {
                return self.start_session(attempt, sign_in, None, to_save, cx);
            }
        }
        let done = answer(
            cx,
            move |this: &mut Self, given: Option<SignInAnswer>, cx| match given {
                Some(given) => {
                    to_save.gateway = given.remember.then(|| given.sign_in.clone());
                    this.start_session(attempt, sign_in, Some(given.sign_in), to_save, cx);
                }
                None => this.stop_working(cx),
            },
        );
        dialogs::sign_in(self.owner(), &host, "", refused, done, cx);
    }

    fn start_session(
        &mut self,
        attempt: Rc<Attempt>,
        sign_in: SignIn,
        gateway_sign_in: Option<SignIn>,
        to_save: ToSave,
        cx: &mut Context<Self>,
    ) {
        let current = self.monitor();
        let mut all = win::monitors::all();
        if all.is_empty() {
            all.push(current);
        }
        let (desktop, monitors) = desktop::choose(&attempt.settings, &attempt.document, &all, current);
        let username = sign_in.username.clone();
        log_file::hide(&username);
        log::info!(
            "connecting: {} monitor(s), gateway: {}",
            monitors.len().max(1),
            matches!(attempt.settings.gateway.usage, GatewayUsage::Use { .. })
        );
        let started = Session::start(Request {
            settings: attempt.settings.clone(),
            document: attempt.document.clone(),
            sign_in: Some(sign_in),
            gateway_sign_in,
            desktop,
            admin: attempt.flags.admin,
            public: attempt.flags.public,
            restricted_admin: attempt.flags.restricted_admin,
            remote_guard: attempt.flags.remote_guard,
            udp: self.uses_udp(),
        });
        let (session, events) = match started {
            Ok(started) => started,
            Err(error) => {
                let done = answer(cx, |this: &mut Self, _: Option<()>, cx| this.stop_working(cx));
                return dialogs::message(self.owner(), texts::title(), &texts::request_error(&error), done, cx);
            }
        };
        let session = Rc::new(session);
        let cancelled = {
            let session = session.clone();
            // The engine answers with its last event, which ends the attempt.
            Box::new(move |_: &mut App| session.disconnect())
        };
        let progress = dialogs::progress(self.owner(), &attempt.settings.address, cancelled, cx);
        let connection = Connection {
            id: None,
            attempt,
            session,
            progress: Some(progress),
            monitors,
            username,
            to_save,
        };
        cx.spawn(async move |this, cx| connection.follow(events, this, cx).await)
            .detach();
    }

    fn certificate(
        &mut self,
        attempt: &Attempt,
        info: CertificateInfo,
        reply: impl FnOnce(CertificateReply) + 'static,
        cx: &mut Context<Self>,
    ) {
        // A gateway and a computer of the same name are two different things. No computer name contains a slash.
        let host = if info.gateway {
            format!("gateway/{}", attempt.settings.gateway.host.trim())
        } else {
            attempt.settings.address.clone()
        };
        let trusted = self.store.as_ref().and_then(|store| store.trusted_fingerprint(&host));
        if trusted.is_some_and(|trusted| trusted.eq_ignore_ascii_case(&info.fingerprint)) {
            return reply(CertificateReply::Accept);
        }
        let fingerprint = info.fingerprint.clone();
        let public = attempt.flags.public;
        let done = answer(cx, move |this: &mut Self, given, _| {
            // Closing the question means no.
            let (answer, remember) = given.unwrap_or((CertificateReply::Reject, false));
            if answer == CertificateReply::Accept
                && remember
                && !public
                && let Some(Err(error)) = this.store.as_ref().map(|store| store.trust(&host, &fingerprint))
            {
                log::warn!("the certificate is not remembered: {error}");
            }
            reply(answer);
        });
        dialogs::certificate(self.owner(), info, done, cx);
    }

    /// On until the user turns it off.
    fn uses_udp(&self) -> bool {
        let choice = self.store.as_ref().and_then(|store| store.preference(UDP));
        choice.as_deref() != Some("off")
    }

    fn pins(&self) -> session::Pins {
        let saved = self.store.as_ref().and_then(|store| store.preference(PINS));
        session::Pins::read(saved.as_deref().unwrap_or_default())
    }

    fn pins_setter(&self, cx: &Context<Self>) -> session::SetPins {
        let this = cx.weak_entity();
        Rc::new(move |pins, cx| {
            _ = this.update(cx, |this, _| {
                let saved = this
                    .store
                    .as_ref()
                    .map(|store| store.set_preference(PINS, &pins.write()));
                if let Some(Err(error)) = saved {
                    log::warn!("the pinned charts are not saved: {error}");
                }
            });
        })
    }

    fn udp_setter(&self, cx: &Context<Self>) -> session::SetUdp {
        let this = cx.weak_entity();
        Rc::new(move |on, cx| {
            _ = this.update(cx, |this, _| {
                let saved = this
                    .store
                    .as_ref()
                    .map(|store| store.set_preference(UDP, if on { "on" } else { "off" }));
                if let Some(Err(error)) = saved {
                    log::warn!("the choice of UDP is not saved: {error}");
                }
            });
        })
    }

    fn connected(&mut self, connection: &mut Connection, cx: &mut Context<Self>) -> SessionHandle {
        self.gateway_refused = None;
        log::info!("the session opens");
        self.remember(connection, cx);
        self.hide_launcher(cx);
        let member = connection.attempt.member;
        let id = member.unwrap_or_else(|| self.sessions.new_id());
        connection.id = Some(id);
        let settings = connection.attempt.settings.clone();
        let host = settings.address.clone();
        let server = connection.attempt.server.as_ref();
        let of_group = member.and_then(|id| self.sessions.member(id));
        let name = of_group.map(|member| &member.server).or(server);
        let name = name.map_or(host.as_str(), Server::title).to_owned();
        let server = server.map(|server| server.id.clone());
        let face = self.face_of(member, server.as_deref());
        let this = cx.weak_entity();
        let mut monitors = std::mem::take(&mut connection.monitors);
        // One desktop over several monitors keeps its own windows.
        let place = self.place_for_new(cx).filter(|_| monitors.len() <= 1);
        if let Some(place) = &place {
            monitors = place.monitor.into_iter().collect();
        }
        let options = session::Options {
            title: texts::session_title(&name).into(),
            settings,
            monitors,
            show: place.map(|place| place.show(false)),
            all_monitors: win::monitors::all,
            udp: self.uses_udp(),
            set_udp: self.udp_setter(cx),
            pins: self.pins(),
            set_pins: self.pins_setter(cx),
            face,
            switch: Rc::new({
                let this = this.clone();
                move |next, cx| _ = this.update(cx, |this, cx| this.switch_from(id, next, cx))
            }),
            arranged: Rc::new({
                let this = this.clone();
                move |cx| _ = this.update(cx, |this, cx| this.arranged(cx))
            }),
        };
        let ended = Box::new(move |failure, cx: &mut App| {
            _ = this.update(cx, |this, cx| this.session_ended(id, failure, cx));
        });
        let handle = session::open(connection.session.clone(), options, ended, cx);
        let open = Open {
            id,
            handle: Handle::Rdp(handle.clone()),
            host,
            name,
            server,
            connected: true,
        };
        self.add_session(open, cx);
        // Free for another connection.
        self.stop_working(cx);
        handle
    }

    /// Only what worked is worth keeping, and nothing in public mode.
    fn remember(&mut self, connection: &mut Connection, cx: &mut Context<Self>) {
        let to_save = std::mem::take(&mut connection.to_save);
        if connection.attempt.flags.public {
            return;
        }
        let settings = &connection.attempt.settings;
        let server = connection.attempt.server.as_ref();
        if let (Some(server), Some(sign_in)) = (server, &to_save.server) {
            self.remember_username(&server.id, &sign_in.username, cx);
        }
        let (kind, host) = server.map_or((Kind::Server, &settings.address), |server| (Kind::Saved, &server.id));
        for (kind, host, sign_in) in [
            (kind, host, to_save.server),
            (Kind::Gateway, &settings.gateway.host, to_save.gateway),
        ] {
            if let Some(sign_in) = sign_in
                && let Err(error) = credentials::save(kind, host, &sign_in.username, &sign_in.password)
            {
                log::warn!("a sign-in is not saved: {error}");
            }
        }
        let Some(store) = &self.store else { return };
        if let Err(error) = store.add_recent(&settings.address, &connection.username) {
            log::warn!("the computer is not remembered: {error}");
        }
        // As mstsc: an open file is only changed by "Save". The same goes for a saved server.
        if server.is_some() || connection.attempt.member.is_some() {
            return;
        }
        if self.has_launcher() {
            self.offer_to_keep(connection.attempt.document.clone(), &connection.username, cx);
        }
        let Some(store) = &self.store else { return };
        if !connection.attempt.from_file {
            let mut settings = settings.clone();
            settings.username.clone_from(&connection.username);
            // Not those of the tabs, which may have changed meanwhile.
            let mut document = connection.attempt.document.clone();
            settings.apply_to(&mut document);
            if let Err(error) = store.save(&document) {
                log::warn!("the settings are not saved: {error}");
            }
        }
        let shown = same_address(&self.settings(cx).address, &settings.address);
        if shown && self.suggested_username != connection.username {
            self.suggested_username.clone_from(&connection.username);
            let username = connection.username.clone();
            self.change_settings(|settings| settings.username = username, cx);
        }
    }

    /// Before the session window opened.
    fn not_connected(&mut self, attempt: Rc<Attempt>, failure: Option<Failure>, cx: &mut Context<Self>) {
        match failure {
            Some(failure) if failure.kind == FailureKind::SignIn => {
                log::warn!("the sign-in is refused: {}", failure.detail);
                self.find_sign_in(attempt, true, cx);
            }
            failure => {
                let by_gateway = |failure: &Failure| failure.kind == FailureKind::Gateway;
                self.gateway_refused = failure
                    .as_ref()
                    .is_some_and(by_gateway)
                    .then(|| attempt.settings.gateway.host.clone());
                self.finish(&attempt.settings.address, failure, cx);
            }
        }
    }

    fn finish(&mut self, host: &str, failure: Option<Failure>, cx: &mut Context<Self>) {
        let Some(failure) = failure else {
            log::info!("the session is over");
            return self.stop_working(cx);
        };
        log::error!("the session failed, {:?}: {}", failure.kind, failure.detail);
        let done = answer(cx, |this: &mut Self, _: Option<()>, cx| this.stop_working(cx));
        dialogs::failure(self.owner(), host, &failure, done, cx);
    }
}

/// A connection in progress, until its session window closed.
struct Connection {
    /// Once its window is open.
    id: Option<u64>,
    attempt: Rc<Attempt>,
    session: Rc<Session>,
    /// Closes its window when dropped.
    progress: Option<Progress>,
    monitors: Vec<Monitor>,
    username: String,
    to_save: ToSave,
}

impl Connection {
    async fn follow(mut self, mut events: Events, client: WeakEntity<Client>, cx: &mut AsyncApp) {
        let mut window: Option<SessionHandle> = None;
        while let Some(event) = events.recv().await {
            match (event, &window) {
                (Event::Certificate { info, reply }, _) => {
                    let attempt = self.attempt.clone();
                    // Without a listener any more, the connection is over already.
                    let reply = move |answer| _ = reply.send(answer);
                    _ = client.update(cx, |client, cx| client.certificate(&attempt, info, reply, cx));
                }
                (Event::Connected, None) => {
                    self.progress = None;
                    window = client.update(cx, |client, cx| client.connected(&mut self, cx)).ok();
                }
                (event, Some(window)) => {
                    let connected = match event {
                        Event::Reconnecting { .. } => Some(false),
                        Event::Reconnected => Some(true),
                        _ => None,
                    };
                    if let (Some(connected), Some(id)) = (connected, self.id) {
                        _ = client.update(cx, |client, cx| client.set_connected(id, connected, cx));
                    }
                    cx.update(|cx| window.handle(event, cx));
                }
                (Event::Ended(failure), None) => return self.not_connected(failure, &client, cx),
                (_, None) => {}
            }
        }
        if window.is_none() {
            self.not_connected(None, &client, cx);
        }
    }

    fn not_connected(mut self, failure: Option<Failure>, client: &WeakEntity<Client>, cx: &mut AsyncApp) {
        self.progress = None;
        _ = client.update(cx, |client, cx| client.not_connected(self.attempt, failure, cx));
    }
}
