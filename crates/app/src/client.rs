//! The launcher window, and one connection at a time: sign-in, progress, certificate, session, and back.

use std::{path::PathBuf, rc::Rc, time::Instant};

use credentials::Kind;
use dialogs::{AudioChoice, Progress, ResourceChoice, SignInAnswer};
use engine::{CertificateInfo, CertificateReply, Event, Events, Failure, FailureKind, Request, Session, SignIn};
use gpui_kit::*;
use launcher::{Card, Environment, Launcher, LauncherEvent, Tab, UpdateState, Updates};
use rdpfile::{DisplaySize, Document, GatewayUsage, Server, Settings, Store};
use session::SessionHandle;
use ui_kit::i18n::tr;
use win::monitors::Monitor;

use crate::{
    arguments::{Arguments, BadArgument},
    demo, desktop, install, log_file,
    servers::{self, Editing},
    texts, updates,
};

/// The name of the preference.
const UDP: &str = "udp";

pub struct Client {
    pub(crate) arguments: Arguments,
    /// `None` in the demo.
    pub(crate) store: Option<Store>,
    pub(crate) updates: Updates,
    /// What was loaded, with the keys the launcher does not show.
    pub(crate) document: Document,
    /// The `.rdp` file "Save" writes to. `None`: our own settings.
    pub(crate) file: Option<PathBuf>,
    /// The saved servers, in the order of the user.
    pub(crate) cards: Vec<Card>,
    /// Instead of the file: a saved server.
    pub(crate) editing: Option<Editing>,
    /// The settings of a computer that worked and is not saved.
    pub(crate) offer: Option<Document>,
    pub(crate) last_check: Option<Instant>,
    /// `None` when the program was started to connect at once.
    launcher: Option<OpenLauncher>,
    /// The user name we wrote into the launcher ourselves: another computer may replace it.
    suggested_username: String,
    /// From "Connect" until the session is over. Windows come and go meanwhile, without ending the program.
    working: bool,
    /// The gateway refused the last sign-in: a saved one is not tried again.
    gateway_refused: bool,
}

struct OpenLauncher {
    window: AnyWindowHandle,
    view: Entity<Launcher>,
    hwnd: isize,
}

/// Keeps the client alive as long as the program.
struct Running {
    _client: Entity<Client>,
}

impl Global for Running {}

/// One try to connect: what the user asked for, before the sign-in is known.
struct Attempt {
    settings: Settings,
    document: Document,
    /// The saved one, when it comes from there.
    server: Option<Server>,
}

/// Sign-ins to keep once the server accepted them.
#[derive(Default)]
struct ToSave {
    server: Option<SignIn>,
    gateway: Option<SignIn>,
}

impl Client {
    pub fn start(arguments: Arguments, problem: Option<BadArgument>, store: Option<Store>, cx: &mut App) {
        let client = cx.new(|_| Self::new(arguments, store));
        cx.on_window_closed({
            let client = client.downgrade();
            move |cx, _| {
                _ = client.update(cx, |client, cx| client.quit_when_done(cx));
            }
        })
        .detach();
        client.update(cx, |client, cx| client.open_first_window(problem, cx));
        cx.set_global(Running { _client: client });
    }

    /// Without a window.
    pub(crate) fn new(arguments: Arguments, store: Option<Store>) -> Self {
        Self {
            updates: Updates {
                version: updates::version_and_architecture().into(),
                automatic: store.as_ref().is_none_or(updates::are_automatic),
                donations: updater::DONATION_URL.is_some(),
                installed: arguments.demo.is_none() && install::is_installed(),
                ..Updates::default()
            },
            arguments,
            store,
            document: Document::default(),
            file: None,
            cards: Vec::new(),
            editing: None,
            offer: None,
            last_check: None,
            launcher: None,
            suggested_username: String::new(),
            working: false,
            gateway_refused: false,
        }
    }

    fn quit_when_done(&mut self, cx: &mut Context<Self>) {
        if !self.working && cx.windows().is_empty() {
            cx.quit();
        }
    }

    fn open_first_window(&mut self, problem: Option<BadArgument>, cx: &mut Context<Self>) {
        if let Some(problem) = problem {
            return self.tell(&texts::bad_argument(&problem), cx);
        }
        if self.arguments.help {
            return dialogs::usage(0, cx);
        }
        if self.arguments.list_monitors {
            let text = texts::monitors(&win::monitors::all());
            return dialogs::message(0, texts::title(), &text, Box::new(|_, _| {}), cx);
        }
        if self.arguments.uninstall {
            return self.ask_to_uninstall(cx);
        }
        if self.arguments.demo.is_none() {
            self.refresh_installation(cx);
            // What an update left behind. The old program may still be closing: then the next start does it.
            if let Ok(paths) = updater::Paths::current() {
                updater::clean_up(&paths);
            }
            self.follow_updates(cx);
        }

        self.reload_servers(cx);
        let mut warning = None;
        if self.arguments.demo_stats {
            session::open_stats_demo(texts::title().into(), cx);
            cx.on_window_closed(|cx, _| cx.quit()).detach();
            return;
        }
        if let Some(tab) = self.arguments.demo {
            self.document = demo::document();
            if self.arguments.demo_update {
                self.updates.state = UpdateState::Ready("9.9.9".into());
            }
            return self.open_launcher(tab, None, cx);
        }
        if let Some(path) = self.arguments.file.clone() {
            match read_file(&path) {
                Ok(document) => {
                    self.document = document;
                    self.file = Some(path);
                    if !self.arguments.edit {
                        return self.connect_with_file(cx);
                    }
                }
                Err(error) => warning = Some(cannot_open(&error)),
            }
            return self.open_launcher(Some(Tab::General), warning, cx);
        }
        if let Some(store) = &self.store {
            match store.load() {
                Ok(document) => self.document = document,
                Err(error) => {
                    warning = Some(texts::error(
                        "Vos réglages enregistrés ne peuvent pas être lus. RUSTY-RDC démarre avec les réglages par \
                         défaut.",
                        "Your saved settings cannot be read. RUSTY-RDC starts with the default settings.",
                        &error,
                    ));
                }
            }
        }
        if self.arguments.server.is_some() {
            return self.connect(cx);
        }
        let tab = if self.arguments.edit {
            Some(Tab::General)
        } else {
            servers::first_tab(&self.cards)
        };
        self.open_launcher(tab, warning, cx);
    }

    /// The settings of the document, with those of the command line on top.
    fn first_settings(&self) -> Settings {
        let mut settings = Settings::from_document(&self.document);
        let arguments = &self.arguments;
        if let Some(server) = &arguments.server {
            settings.address.clone_from(server);
            settings.username = self.known_username(server).unwrap_or_default();
        }
        if arguments.full_screen {
            settings.display = DisplaySize::FullScreen;
        } else if arguments.width.is_some() || arguments.height.is_some() {
            settings.all_monitors = false;
            settings.display = DisplaySize::Fixed {
                width: arguments.width.unwrap_or(1280),
                height: arguments.height.unwrap_or(720),
            };
        }
        settings.all_monitors |= arguments.all_monitors;
        settings
    }

    // The launcher window.

    fn open_launcher(&mut self, tab: Option<Tab>, warning: Option<String>, cx: &mut Context<Self>) {
        let mut settings = self.first_settings();
        if self.arguments.demo.is_none() && settings.username.is_empty() {
            settings.username = self.known_username(&settings.address).unwrap_or_default();
            self.suggested_username.clone_from(&settings.username);
        }
        let environment = self.environment(&settings.address);
        let updates = self.updates.clone();
        let cards = self.cards.clone();
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::centered(None, Launcher::window_size(false), cx)),
            titlebar: Some(TitlebarOptions {
                title: Some(texts::title().into()),
                ..Default::default()
            }),
            // Shown once its frame and size are final.
            show: false,
            is_resizable: false,
            ..Default::default()
        };
        let opened = gpui_kit::open_window(options, cx, move |window, cx| {
            cx.new(|cx| {
                let mut launcher = Launcher::new(settings, environment, window, cx);
                launcher.set_updates(updates, cx);
                launcher.set_servers(cards, cx);
                launcher
            })
        });
        cx.spawn(async move |this, cx| {
            let (window, view) = match opened.await {
                Ok(opened) => opened,
                Err(error) => {
                    log::error!("the main window does not open: {error:#}");
                    cx.update(|cx| cx.quit());
                    return;
                }
            };
            let Ok((hwnd, width, height)) = window.update(cx, |_, window, cx| {
                let size = view.read(cx).size();
                let physical = |length: Pixels| (length.as_f32() * window.scale_factor()).round() as u32;
                (win::window::hwnd(window), physical(size.width), physical(size.height))
            }) else {
                return;
            };
            // Windows calls GPUI back in these: no update may be running.
            win::window::set_app_icon(hwnd);
            win::window::show_disabled_maximize(hwnd);
            // GPUI applies its own size only to windows it shows itself.
            win::window::set_client_size(hwnd, width, height);
            win::window::center(hwnd);
            if tab.is_some() {
                _ = window.update(cx, |_, window, cx| {
                    view.update(cx, |view, cx| view.show_options(tab, window, cx));
                });
            }
            win::window::set_visible(hwnd, true);
            _ = this.update(cx, |this, cx| {
                cx.subscribe(&view, |this, _, event, cx| this.launcher_event(event, cx))
                    .detach();
                this.launcher = Some(OpenLauncher { window, view, hwnd });
                this.show_updates(cx);
                if let Some(warning) = warning {
                    this.tell(&warning, cx);
                }
            });
        })
        .detach();
    }

    /// Owner of the dialogs, 0 without a launcher.
    pub(crate) fn owner(&self) -> isize {
        self.launcher.as_ref().map_or(0, |launcher| launcher.hwnd)
    }

    pub(crate) fn tell(&self, text: &str, cx: &mut Context<Self>) {
        dialogs::message(self.owner(), texts::title(), text, Box::new(|_, _| {}), cx);
    }

    pub(crate) fn settings(&self, cx: &App) -> Settings {
        match &self.launcher {
            Some(launcher) => launcher.view.read(cx).settings().clone(),
            None => self.first_settings(),
        }
    }

    pub(crate) fn set_settings(&self, settings: Settings, cx: &mut Context<Self>) {
        let Some(launcher) = &self.launcher else { return };
        let view = launcher.view.clone();
        _ = launcher.window.update(cx, |_, window, cx| {
            view.update(cx, |view, cx| view.set_settings(settings, window, cx));
        });
    }

    fn change_settings(&self, change: impl FnOnce(&mut Settings), cx: &mut Context<Self>) {
        let mut settings = self.settings(cx);
        change(&mut settings);
        self.set_settings(settings, cx);
    }

    fn set_busy(&self, busy: bool, cx: &mut Context<Self>) {
        if let Some(launcher) = &self.launcher {
            launcher.view.update(cx, |view, cx| view.set_busy(busy, cx));
        }
    }

    pub(crate) fn show_updates(&self, cx: &mut Context<Self>) {
        if let Some(launcher) = &self.launcher {
            let updates = self.updates.clone();
            launcher.view.update(cx, |view, cx| view.set_updates(updates, cx));
        }
    }

    pub(crate) fn show_servers(&self, cx: &mut Context<Self>) {
        if let Some(launcher) = &self.launcher {
            let cards = self.cards.clone();
            launcher.view.update(cx, |view, cx| view.set_servers(cards, cx));
        }
    }

    pub(crate) fn show_editing(&self, name: Option<SharedString>, cx: &mut Context<Self>) {
        if let Some(launcher) = &self.launcher {
            launcher.view.update(cx, |view, cx| view.set_editing(name, cx));
        }
    }

    pub(crate) fn show_offer(&self, cx: &mut Context<Self>) {
        if let Some(launcher) = &self.launcher {
            let address = self.offer.as_ref().and_then(|document| document.str("full address"));
            let address = address.map(|address| address.to_owned().into());
            launcher.view.update(cx, |view, cx| view.set_offer(address, cx));
        }
    }

    pub(crate) fn show_tab(&self, tab: Tab, cx: &mut Context<Self>) {
        let Some(launcher) = &self.launcher else { return };
        let view = launcher.view.clone();
        _ = launcher.window.update(cx, |_, window, cx| {
            view.update(cx, |view, cx| view.show_options(Some(tab), window, cx));
        });
    }

    fn environment(&self, address: &str) -> Environment {
        if self.arguments.demo.is_some() {
            return demo::environment();
        }
        let ours = self.store.iter().flat_map(Store::recent).map(|(host, _)| host);
        let mut recent: Vec<SharedString> = Vec::new();
        for host in ours.chain(win::registry::recent_servers()) {
            if !recent.iter().any(|known| known.eq_ignore_ascii_case(&host)) {
                recent.push(host.into());
            }
        }
        Environment {
            recent,
            has_saved_sign_in: {
                let (kind, host) = self.sign_in_place(address);
                matches!(credentials::load(kind, &host), Ok(Some(_)))
            },
            sizes: desktop::window_sizes(self.monitor()),
        }
    }

    pub(crate) fn refresh_environment(&self, cx: &mut Context<Self>) {
        if let Some(launcher) = &self.launcher {
            let environment = self.environment(&self.settings(cx).address);
            launcher
                .view
                .update(cx, |view, cx| view.set_environment(environment, cx));
        }
    }

    /// The monitor the launcher is on, else the main one.
    fn monitor(&self) -> Monitor {
        let under_launcher = self
            .launcher
            .as_ref()
            .and_then(|launcher| win::monitors::of_window(launcher.hwnd));
        under_launcher
            .or_else(|| win::monitors::all().first().copied())
            // Windows always has one, even without a screen.
            .unwrap_or(Monitor {
                left: 0,
                top: 0,
                width: 1920,
                height: 1080,
                primary: true,
                scale: 100,
            })
    }

    /// The user name last used for this computer, here or in mstsc.
    fn known_username(&self, address: &str) -> Option<String> {
        if let Ok(Some(saved)) = credentials::load(Kind::Server, address) {
            return Some(saved.username);
        }
        let recent = self.store.iter().flat_map(Store::recent);
        recent
            .into_iter()
            .find_map(|(host, username)| host.eq_ignore_ascii_case(address).then_some(username))
            .or_else(|| win::registry::username_hint(address))
            .or_else(|| credentials::mstsc_username(address))
            .filter(|username| !username.is_empty())
    }

    fn launcher_event(&mut self, event: &LauncherEvent, cx: &mut Context<Self>) {
        let demo = self.arguments.demo.is_some();
        match event {
            LauncherEvent::Help => dialogs::usage(self.owner(), cx),
            LauncherEvent::OpenProject => win::window::open_url(updater::REPOSITORY_URL),
            LauncherEvent::ReportProblem => win::window::open_url(&format!("{}/issues", updater::REPOSITORY_URL)),
            LauncherEvent::OpenRelease => {
                win::window::open_url(&format!("{}/releases/latest", updater::REPOSITORY_URL));
            }
            LauncherEvent::Donate => _ = updater::DONATION_URL.map(win::window::open_url),
            LauncherEvent::AudioSettings => self.audio_settings(cx),
            LauncherEvent::MoreResources => self.more_resources(cx),
            LauncherEvent::GatewaySettings => self.gateway_settings(cx),
            LauncherEvent::AddressChanged(address) if !demo => self.address_changed(address, cx),
            LauncherEvent::AddressChanged(_) => {}
            LauncherEvent::AppearanceChanged(appearance) => {
                if let Some(Err(error)) = self
                    .store
                    .as_ref()
                    .map(|store| updates::save_appearance(store, *appearance))
                {
                    log::warn!("the look is not saved: {error}");
                }
            }
            LauncherEvent::AddServer => self.add_server(cx),
            LauncherEvent::EditServer(id) => {
                if let Some(card) = self.card(id) {
                    self.edit(card, cx);
                }
            }
            // Everything below reads or changes something of this computer.
            _ if demo => self.tell(texts::demo(), cx),
            LauncherEvent::ConnectTo(address) => {
                // Not with the settings of a server that is being changed, and not into them.
                self.leave_server(cx);
                self.change_settings(|settings| settings.address.clone_from(address), cx);
                self.address_changed(address, cx);
                self.connect(cx);
            }
            LauncherEvent::ConnectServer(id) => self.connect_server(id, cx),
            LauncherEvent::DuplicateServer(id) => self.duplicate_server(id, cx),
            LauncherEvent::ExportServer(id) => self.export_server(id, cx),
            LauncherEvent::DeleteServer(id) => self.delete_server(id, cx),
            LauncherEvent::OrderServers(ids) => self.order_servers(ids, cx),
            LauncherEvent::KeepServer => self.keep_server(cx),
            LauncherEvent::LeaveServer => self.leave_server(cx),
            LauncherEvent::OpenLogs => match log_file::folder() {
                Some(folder) => win::process::open_folder(folder),
                None => self.tell(tr("Aucun journal n’a pu être créé.", "No log could be created."), cx),
            },
            LauncherEvent::Install => self.ask_to_install(cx),
            LauncherEvent::ChooseDefault => win::install::choose_default_program(),
            LauncherEvent::Connect => self.connect(cx),
            LauncherEvent::EditSignIn => self.edit_sign_in(cx),
            LauncherEvent::DeleteSignIn => self.delete_sign_in(cx),
            LauncherEvent::Save => self.save(cx),
            LauncherEvent::SaveAs => self.save_as(cx),
            LauncherEvent::Open => self.open_file(cx),
            LauncherEvent::AutomaticUpdates(on) => self.set_automatic_updates(*on, cx),
            LauncherEvent::CheckForUpdates => self.check_for_updates(cx),
            LauncherEvent::Restart => self.restart(cx),
        }
    }

    fn address_changed(&mut self, address: &str, cx: &mut Context<Self>) {
        let mut settings = self.settings(cx);
        if settings.username.is_empty() || settings.username == self.suggested_username {
            settings.username = self.known_username(address).unwrap_or_default();
            self.suggested_username.clone_from(&settings.username);
            self.set_settings(settings, cx);
        }
        self.refresh_environment(cx);
    }

    /// Where the sign-in of the tabs is saved.
    fn sign_in_place(&self, address: &str) -> (Kind, String) {
        match &self.editing {
            Some(editing) => (Kind::Saved, editing.server.id.clone()),
            None => (Kind::Server, address.to_owned()),
        }
    }

    fn edit_sign_in(&mut self, cx: &mut Context<Self>) {
        let settings = self.settings(cx);
        let (kind, host) = self.sign_in_place(&settings.address);
        let done = answer(cx, move |this: &mut Self, given: Option<SignInAnswer>, cx| {
            let Some(given) = given else { return };
            let saved = credentials::save(kind, &host, &given.sign_in.username, &given.sign_in.password);
            if let Err(error) = saved {
                this.tell(&cannot_save_sign_in(&error), cx);
            }
            this.suggested_username.clone_from(&given.sign_in.username);
            this.change_settings(|settings| settings.username = given.sign_in.username.clone(), cx);
            this.refresh_environment(cx);
        });
        dialogs::sign_in(self.owner(), &settings.address, &settings.username, false, done, cx);
    }

    fn delete_sign_in(&mut self, cx: &mut Context<Self>) {
        let (kind, host) = self.sign_in_place(&self.settings(cx).address);
        let done = answer(cx, move |this: &mut Self, yes: Option<()>, cx| {
            if yes.is_none() {
                return;
            }
            if let Err(error) = credentials::delete(kind, &host) {
                let text = texts::error(
                    "Les informations d’identification n’ont pas pu être supprimées.",
                    "The credentials could not be deleted.",
                    &error,
                );
                this.tell(&text, cx);
            }
            this.refresh_environment(cx);
        });
        let question = tr(
            "Voulez-vous supprimer les informations d’identification enregistrées pour cet ordinateur ?",
            "Do you want to delete the credentials saved for this computer?",
        );
        dialogs::confirm(self.owner(), texts::title(), question, done, cx);
    }

    // The dialogs of the tabs.

    fn audio_settings(&mut self, cx: &mut Context<Self>) {
        let settings = self.settings(cx);
        let current = AudioChoice {
            playback: settings.audio_playback,
            capture: settings.audio_capture,
            quality: settings.audio_quality,
        };
        let done = answer(cx, |this: &mut Self, choice: Option<AudioChoice>, cx| {
            let Some(choice) = choice else { return };
            this.change_settings(
                |settings| {
                    settings.audio_playback = choice.playback;
                    settings.audio_capture = choice.capture;
                    settings.audio_quality = choice.quality;
                },
                cx,
            );
        });
        dialogs::audio(self.owner(), current, done, cx);
    }

    fn more_resources(&mut self, cx: &mut Context<Self>) {
        let settings = self.settings(cx);
        let current = ResourceChoice {
            smart_cards: settings.smart_cards,
            webauthn: settings.webauthn,
            ports: settings.ports,
            drives: settings.drives,
        };
        let drives = if self.arguments.demo.is_some() {
            vec![('C', "Windows".into()), ('D', "Documents".into())]
        } else {
            win::drives::local()
        };
        let done = answer(cx, |this: &mut Self, choice: Option<ResourceChoice>, cx| {
            let Some(choice) = choice else { return };
            this.change_settings(
                |settings| {
                    settings.smart_cards = choice.smart_cards;
                    settings.webauthn = choice.webauthn;
                    settings.ports = choice.ports;
                    settings.drives = choice.drives;
                },
                cx,
            );
        });
        dialogs::resources(self.owner(), current, drives, done, cx);
    }

    fn gateway_settings(&mut self, cx: &mut Context<Self>) {
        let done = answer(cx, |this: &mut Self, gateway, cx| {
            if let Some(gateway) = gateway {
                this.change_settings(|settings| settings.gateway = gateway, cx);
            }
        });
        dialogs::gateway(self.owner(), self.settings(cx).gateway, done, cx);
    }

    // Files.

    /// The loaded document with the choices of the launcher.
    fn current_document(&self, settings: &Settings) -> Document {
        let mut document = self.document.clone();
        settings.apply_to(&mut document);
        document
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        let document = self.current_document(&self.settings(cx));
        if self.editing.is_some() {
            return self.save_editing(document, cx);
        }
        let saved = match (&self.file, &self.store) {
            (Some(file), _) => std::fs::write(file, document.to_bytes()).map_err(|error| error.to_string()),
            (None, Some(store)) => store.save(&document).map_err(|error| error.to_string()),
            (None, None) => Err(tr("Aucun dossier de réglages.", "No settings folder.").into()),
        };
        match saved {
            Ok(()) => self.document = document,
            Err(error) => self.tell(&cannot_save(&error), cx),
        }
    }

    fn save_as(&mut self, cx: &mut Context<Self>) {
        let title = tr("Enregistrer sous", "Save As");
        let chosen = win::dialogs::save_rdp(self.owner(), title, self.file.clone());
        self.with_chosen_file(chosen, cx, |this, path, cx| {
            if this.editing.is_some() {
                // A copy: "Save" goes on writing to the saved server.
                let document = rdpfile::without_our_keys(&this.current_document(&this.settings(cx)));
                if let Err(error) = std::fs::write(path, document.to_bytes()) {
                    this.tell(&cannot_save(&error), cx);
                }
                return;
            }
            this.file = Some(path);
            this.save(cx);
        });
    }

    /// `working` meanwhile: no second dialog, no connection, and the program outlives its window until the answer.
    pub(crate) fn with_chosen_file(
        &mut self,
        chosen: impl Future<Output = win::Result<Option<PathBuf>>> + 'static,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, PathBuf, &mut Context<Self>) + 'static,
    ) {
        if self.working {
            return;
        }
        self.working = true;
        cx.spawn(async move |this, cx| {
            let chosen = chosen.await;
            _ = this.update(cx, |this, cx| {
                this.working = false;
                match chosen {
                    Ok(Some(path)) => then(this, path, cx),
                    Ok(None) => {}
                    Err(error) => {
                        log::error!("the file dialog does not open: {error}");
                        let text = texts::error(
                            "La fenêtre de choix de fichier ne peut pas s’ouvrir.",
                            "The file dialog cannot open.",
                            &error,
                        );
                        this.tell(&text, cx);
                    }
                }
                this.quit_when_done(cx);
            });
        })
        .detach();
    }

    fn open_file(&mut self, cx: &mut Context<Self>) {
        let chosen = win::dialogs::open_rdp(self.owner(), tr("Ouvrir", "Open"));
        self.with_chosen_file(chosen, cx, |this, path, cx| match read_file(&path) {
            Ok(document) => {
                let settings = Settings::from_document(&document);
                this.editing = None;
                this.show_editing(None, cx);
                this.document = document;
                this.file = Some(path);
                this.suggested_username.clear();
                this.set_settings(settings, cx);
                this.refresh_environment(cx);
            }
            Err(error) => this.tell(&cannot_open(&error), cx),
        });
    }

    // Connecting.

    fn connect_with_file(&mut self, cx: &mut Context<Self>) {
        let text = texts::unknown_file(&self.first_settings());
        let done = answer(cx, |this: &mut Self, yes: Option<()>, cx| {
            if yes.is_some() {
                this.connect(cx);
            }
        });
        dialogs::confirm(0, texts::title(), &text, done, cx);
    }

    fn connect(&mut self, cx: &mut Context<Self>) {
        let settings = self.settings(cx);
        // At another address it is not that server any more, and its password must not go there.
        let server = self.editing.as_ref().map(|editing| &editing.server);
        let server = server.filter(|server| same_address(server.address(), &settings.address));
        let attempt = Attempt {
            server: server.cloned(),
            document: self.current_document(&settings),
            settings,
        };
        self.try_to_connect(attempt, cx);
    }

    fn connect_server(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(card) = self.card(id) else { return };
        let attempt = Attempt {
            settings: Settings::from_document(&card.server.document),
            document: card.server.document.clone(),
            server: Some(card.server),
        };
        self.try_to_connect(attempt, cx);
    }

    fn try_to_connect(&mut self, attempt: Attempt, cx: &mut Context<Self>) {
        if self.working {
            return;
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
        self.working = true;
        self.set_busy(true, cx);
        self.find_sign_in(Rc::new(attempt), false, cx);
    }

    /// Back to the launcher, or the end when there is none.
    fn stop_working(&mut self, cx: &mut Context<Self>) {
        self.working = false;
        self.set_busy(false, cx);
        self.refresh_environment(cx);
        // The dialog that led here may still be open: its end calls this again.
        self.quit_when_done(cx);
    }

    /// `refused`: the server did not accept the last one.
    fn find_sign_in(&mut self, attempt: Rc<Attempt>, refused: bool, cx: &mut Context<Self>) {
        let settings = &attempt.settings;
        if !refused && !settings.always_ask_credentials && !self.arguments.prompt {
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
        let refused = std::mem::take(&mut self.gateway_refused);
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
            admin: self.arguments.admin,
            public: self.arguments.public,
            restricted_admin: self.arguments.restricted_admin,
            remote_guard: self.arguments.remote_guard,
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
        let done = answer(cx, move |this: &mut Self, given, _| {
            // Closing the question means no.
            let (answer, remember) = given.unwrap_or((CertificateReply::Reject, false));
            if answer == CertificateReply::Accept
                && remember
                && !this.arguments.public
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
        self.gateway_refused = false;
        log::info!("the session opens");
        self.remember(connection, cx);
        if let Some(hwnd) = self.launcher.as_ref().map(|launcher| launcher.hwnd) {
            cx.spawn(async move |_, _| win::window::set_visible(hwnd, false))
                .detach();
        }
        let settings = connection.attempt.settings.clone();
        let host = settings.address.clone();
        let name = match &connection.attempt.server {
            Some(server) => server.title(),
            None => &host,
        };
        let options = session::Options {
            title: format!("{name} - {}", texts::title()).into(),
            settings,
            monitors: std::mem::take(&mut connection.monitors),
            all_monitors: win::monitors::all,
            udp: self.uses_udp(),
            set_udp: self.udp_setter(cx),
        };
        let this = cx.weak_entity();
        let ended = Box::new(move |failure, cx: &mut App| {
            _ = this.update(cx, |this, cx| this.session_ended(&host, failure, cx));
        });
        session::open(connection.session.clone(), options, ended, cx)
    }

    /// Only what worked is worth keeping, and nothing in public mode.
    fn remember(&mut self, connection: &mut Connection, cx: &mut Context<Self>) {
        let to_save = std::mem::take(&mut connection.to_save);
        if self.arguments.public {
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
        if server.is_some() {
            return;
        }
        if self.launcher.is_some() {
            self.offer_to_keep(connection.attempt.document.clone(), &connection.username, cx);
        }
        let Some(store) = &self.store else { return };
        if self.file.is_none() {
            let mut settings = settings.clone();
            settings.username.clone_from(&connection.username);
            let document = self.current_document(&settings);
            if let Err(error) = store.save(&document) {
                log::warn!("the settings are not saved: {error}");
            }
        }
        if self.suggested_username != connection.username {
            self.suggested_username.clone_from(&connection.username);
            let username = connection.username.clone();
            self.change_settings(|settings| settings.username = username, cx);
        }
    }

    fn session_ended(&mut self, host: &str, failure: Option<Failure>, cx: &mut Context<Self>) {
        let hwnd = self.owner();
        if hwnd != 0 {
            cx.spawn(async move |_, _| win::window::set_visible(hwnd, true))
                .detach();
        }
        self.check_again_after_session(cx);
        self.finish(host, failure, cx);
    }

    /// Before the session window opened.
    fn not_connected(&mut self, attempt: Rc<Attempt>, failure: Option<Failure>, cx: &mut Context<Self>) {
        match failure {
            Some(failure) if failure.kind == FailureKind::SignIn => {
                log::warn!("the sign-in is refused: {}", failure.detail);
                self.find_sign_in(attempt, true, cx);
            }
            failure => {
                self.gateway_refused = failure
                    .as_ref()
                    .is_some_and(|failure| failure.kind == FailureKind::Gateway);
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
                (event, Some(window)) => cx.update(|cx| window.handle(event, cx)),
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

/// The end of a dialog, back in the client.
pub(crate) fn answer<T: 'static>(
    cx: &Context<Client>,
    then: impl FnOnce(&mut Client, Option<T>, &mut Context<Client>) + 'static,
) -> dialogs::Done<T> {
    let client = cx.weak_entity();
    Box::new(move |given, cx| {
        _ = client.update(cx, |client, cx| then(client, given, cx));
    })
}

/// Case does not matter to a computer name.
pub(crate) fn same_address(a: &str, b: &str) -> bool {
    a.trim().eq_ignore_ascii_case(b.trim())
}

fn read_file(path: &std::path::Path) -> Result<Document, String> {
    /// Far more than any `.rdp` file: a wrong file must not fill the memory.
    const MAX_BYTES: u64 = 1024 * 1024;
    let size = std::fs::metadata(path).map_err(|error| error.to_string())?.len();
    if size > MAX_BYTES {
        return Err(tr("Le fichier est trop grand.", "The file is too large.").into());
    }
    let bytes = std::fs::read(path).map_err(|error| error.to_string())?;
    Document::from_bytes(&bytes).map_err(|error| error.to_string())
}

fn cannot_open(error: &dyn std::fmt::Display) -> String {
    texts::error(
        "Ce fichier de connexion ne peut pas être ouvert.",
        "This connection file cannot be opened.",
        error,
    )
}

fn cannot_save(error: &dyn std::fmt::Display) -> String {
    texts::error(
        "Les réglages n’ont pas pu être enregistrés.",
        "The settings could not be saved.",
        error,
    )
}

fn cannot_save_sign_in(error: &dyn std::fmt::Display) -> String {
    texts::error(
        "Les informations d’identification n’ont pas pu être enregistrées.",
        "The credentials could not be saved.",
        error,
    )
}
