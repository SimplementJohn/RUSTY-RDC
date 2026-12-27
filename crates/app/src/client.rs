//! The main window and what its controls do.

use std::{path::PathBuf, time::Instant};

use credentials::Kind;
use dialogs::{AudioChoice, Format, ResourceChoice, SignInAnswer};
use dock::Dock;
use gpui_kit::*;
use launcher::{Card, Environment, Launcher, LauncherEvent, Tab, UpdateState, Updates};
use rdpfile::{DisplaySize, Document, Group, Settings, Store};
use ssh::OwnKeys;
use ui_kit::i18n::tr;
use win::{monitors::Monitor, single_instance::Receiver};

use crate::{
    add_on,
    arguments::{Arguments, BadArgument},
    connection::Flags,
    demo, desktop,
    groups::{self, Shown},
    install, log_file,
    opened::Opened,
    servers::Editing,
    sessions::{Sessions, Starts},
    texts, updates,
};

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
    /// The file whose servers the Servers tab shows.
    pub(crate) opened: Option<Opened>,
    /// Instead of the file: a saved server.
    pub(crate) editing: Option<Editing>,
    /// The settings of a computer that worked and is not saved.
    pub(crate) offer: Option<Document>,
    pub(crate) last_check: Option<Instant>,
    /// `None` when the program was started to connect at once.
    launcher: Option<OpenLauncher>,
    /// The user name we wrote into the launcher ourselves: another computer may replace it.
    pub(crate) suggested_username: String,
    launcher_opens: bool,
    /// From "Connect" until the session opens. Windows come and go meanwhile, without ending the program.
    pub(crate) working: bool,
    /// This gateway refused the last sign-in: a saved one is not tried again.
    pub(crate) gateway_refused: Option<String>,
    /// For the connections of the main window.
    pub(crate) flags: Flags,
    pub(crate) sessions: Sessions,
    /// The files the user is being asked about.
    pub(crate) asking: Vec<File>,
    /// Takes the later starts of the program, unless each start is on its own.
    pub(crate) receiver: Option<Receiver>,
    /// The SSH keys the user has already.
    pub(crate) own_keys: Option<OwnKeys>,
}

/// Where OpenSSH looks for them.
fn own_keys() -> Option<OwnKeys> {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })?;
    Some(OwnKeys {
        folder: PathBuf::from(home).join(".ssh"),
        agent: true,
    })
}

struct OpenLauncher {
    window: AnyWindowHandle,
    view: Entity<Launcher>,
    hwnd: isize,
    /// While sessions are open, until the user asks for it.
    hidden: bool,
}

/// Keeps the client alive as long as the program.
struct Running {
    _client: Entity<Client>,
}

impl Global for Running {}

impl Client {
    pub fn start(
        arguments: Arguments,
        problem: Option<BadArgument>,
        store: Option<Store>,
        starts: Option<Starts>,
        cx: &mut App,
    ) {
        let client = cx.new(|_| Self::new(arguments, store));
        cx.on_window_closed({
            let client = client.downgrade();
            move |cx, id| {
                _ = client.update(cx, |client, cx| client.window_closed(id, cx));
            }
        })
        .detach();
        client.update(cx, |client, cx| {
            if let Some(starts) = starts {
                client.follow_starts(starts, cx);
            }
            client.follow_rusty_files(cx);
            client.open_first_window(problem, cx);
            client.forget_first_line();
        });
        cx.set_global(Running { _client: client });
    }

    /// Without a window.
    pub(crate) fn new(arguments: Arguments, store: Option<Store>) -> Self {
        Self {
            updates: Updates {
                version: updates::version_and_architecture().into(),
                automatic: !add_on::is_running() && store.as_ref().is_none_or(updates::are_automatic),
                is_add_on: add_on::is_running(),
                donations: updater::DONATION_URL.is_some(),
                installed: arguments.demo.is_none() && install::is_installed(),
                ..Updates::default()
            },
            flags: Flags::of(&arguments),
            arguments,
            store,
            document: Document::default(),
            file: None,
            cards: Vec::new(),
            opened: None,
            editing: None,
            offer: None,
            last_check: None,
            launcher: None,
            suggested_username: String::new(),
            launcher_opens: false,
            working: false,
            gateway_refused: None,
            sessions: Sessions::default(),
            asking: Vec::new(),
            receiver: None,
            // Never those of the computer that runs the tests.
            own_keys: if cfg!(test) { None } else { own_keys() },
        }
    }

    fn window_closed(&mut self, id: WindowId, cx: &mut Context<Self>) {
        let closed = |launcher: &mut OpenLauncher| launcher.window.window_id() == id;
        if self.launcher.take_if(closed).is_some() {
            self.leave_server(cx);
            self.close_file(cx);
        }
        self.quit_when_done(cx);
    }

    /// A dialog of the attempt in progress may be behind a session in full screen.
    pub(crate) fn show_pending(&self, cx: &mut Context<Self>) {
        let mut known: Vec<isize> = self.launcher.iter().map(|launcher| launcher.hwnd).collect();
        for open in &self.sessions.open {
            known.extend(open.handle.windows(cx));
        }
        cx.defer(move |cx| {
            let dialogs = cx
                .windows()
                .into_iter()
                .filter(|window| window.downcast::<Dock>().is_none());
            let mut dialogs: Vec<isize> = dialogs
                .filter_map(|window| window.update(cx, |_, window, _| win::window::hwnd(window)).ok())
                .collect();
            dialogs.retain(|hwnd| !known.contains(hwnd));
            cx.spawn(async move |_| dialogs.into_iter().for_each(win::foreground::bring))
                .detach();
        });
    }

    pub(crate) fn quit_when_done(&mut self, cx: &mut Context<Self>) {
        // The dock only comes with sessions, and goes with the program.
        let only_dock = cx.windows().iter().all(|window| window.downcast::<Dock>().is_some());
        if !self.working && !self.launcher_opens && self.sessions.are_over() && only_dock {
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
        if self.arguments.demo.is_none() && !self.updates.is_add_on {
            self.refresh_installation(cx);
            // What an update left behind. The old program may still be closing: then the next start does it.
            if let Ok(program) = crate::install::program() {
                updater::clean_up(&updater::Paths::beside(&program));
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
        if self.arguments.demo_terminal {
            return self.show_demo_terminal(cx);
        }
        if let Some(tab) = self.arguments.demo {
            self.document = demo::document();
            if self.arguments.demo_update {
                self.updates.state = UpdateState::Ready("9.9.9".into());
            }
            if self.arguments.demo_file {
                let (group, path) = demo::file();
                self.open_in_servers(group, path, cx);
            }
            self.open_launcher(tab, None, cx);
            if self.arguments.demo_download {
                self.show_demo_download(cx);
            }
            if self.arguments.demo_dock {
                self.show_demo_dock(cx);
            }
            return;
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
        if let Some(path) = self.arguments.file.clone() {
            let read = if self.arguments.edit {
                read_file_to_edit(&path)
            } else {
                read_file(&path)
            };
            match read {
                Ok(File::Group(group)) if !self.arguments.edit => {
                    return self.ask_about_group(group, self.flags, cx);
                }
                Ok(File::Group(group)) => {
                    self.open_in_servers(group, path, cx);
                    return self.open_launcher(Some(Tab::Servers), None, cx);
                }
                Ok(File::One(document)) if !self.arguments.edit => {
                    let arguments = self.arguments.clone();
                    return self.ask_about_file(document, &arguments, cx);
                }
                Ok(File::One(document)) => {
                    self.document = document;
                    self.file = Some(path);
                }
                Err(error) => warning = Some(cannot_open(&error)),
            }
            return self.open_launcher(Some(Tab::General), warning, cx);
        }
        if self.arguments.server.is_some() {
            return self.connect(cx);
        }
        self.open_launcher(Some(Tab::General), warning, cx);
    }

    /// What it says is done: it is not for the windows and the connections that follow.
    fn forget_first_line(&mut self) {
        let arguments = &mut self.arguments;
        if arguments.server.take().is_some() || (arguments.file.take().is_some() && !arguments.edit) {
            self.flags = Flags::default();
        }
        (arguments.width, arguments.height) = (None, None);
        (arguments.full_screen, arguments.all_monitors) = (false, false);
    }

    /// The settings of the document, with those of the command line on top.
    fn first_settings(&self) -> Settings {
        self.settings_for(&self.document, &self.arguments)
    }

    pub(crate) fn settings_for(&self, document: &Document, arguments: &Arguments) -> Settings {
        let mut settings = Settings::from_document(document);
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
        if std::mem::replace(&mut self.launcher_opens, true) {
            return;
        }
        let mut settings = self.first_settings();
        if self.arguments.demo.is_none() && settings.username.is_empty() {
            settings.username = self.known_username(&settings.address).unwrap_or_default();
            self.suggested_username.clone_from(&settings.username);
        }
        let environment = self.environment(&settings.address);
        let updates = self.updates.clone();
        let (cards, file) = self.shown_servers();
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
                launcher.set_file(file, cx);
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
                this.launcher_opens = false;
                this.launcher = Some(OpenLauncher {
                    window,
                    view,
                    hwnd,
                    hidden: false,
                });
                this.show_updates(cx);
                if let Some(warning) = warning {
                    this.tell(&warning, cx);
                }
            });
        })
        .detach();
    }

    /// Owner of the dialogs, 0 without a launcher to see.
    pub(crate) fn owner(&self) -> isize {
        let launcher = self.launcher.as_ref().filter(|launcher| !launcher.hidden);
        launcher.map_or(0, |launcher| launcher.hwnd)
    }

    pub(crate) fn has_launcher(&self) -> bool {
        self.launcher.is_some()
    }

    /// To the front, on this tab. Opens it when the user had closed it, on General unless told otherwise.
    pub(crate) fn show_launcher(&mut self, tab: Option<Tab>, cx: &mut Context<Self>) {
        let Some(launcher) = &mut self.launcher else {
            return self.open_launcher(tab.or(Some(Tab::General)), None, cx);
        };
        launcher.hidden = false;
        let hwnd = launcher.hwnd;
        if let Some(tab) = tab {
            self.show_tab(tab, cx);
        }
        self.refresh_environment(cx);
        cx.spawn(async move |_, _| {
            win::window::set_visible(hwnd, true);
            win::foreground::bring(hwnd);
        })
        .detach();
    }

    /// Out of the way of a session.
    pub(crate) fn hide_launcher(&mut self, cx: &mut Context<Self>) {
        if let Some(launcher) = &mut self.launcher {
            launcher.hidden = true;
            let hwnd = launcher.hwnd;
            cx.spawn(async move |_, _| win::window::set_visible(hwnd, false))
                .detach();
        }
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

    pub(crate) fn change_settings(&self, change: impl FnOnce(&mut Settings), cx: &mut Context<Self>) {
        let mut settings = self.settings(cx);
        change(&mut settings);
        self.set_settings(settings, cx);
    }

    pub(crate) fn set_busy(&self, busy: bool, cx: &mut Context<Self>) {
        if let Some(launcher) = &self.launcher {
            launcher.view.update(cx, |view, cx| view.set_busy(busy, cx));
        }
    }

    /// The titles follow the language.
    pub(crate) fn rename_windows(&self, cx: &mut Context<Self>) {
        let launcher = self.launcher.as_ref().map(|launcher| launcher.window);
        let open = self.sessions.open.iter();
        let sessions: Vec<_> = open.map(|open| (open.handle.clone(), open.name.clone())).collect();
        // The click that chose the language is still being handled there.
        cx.defer(move |cx| {
            if let Some(launcher) = launcher {
                _ = launcher.update(cx, |_, window, _| window.set_window_title(texts::title()));
            }
            for (session, name) in sessions {
                session.set_name(&name, cx);
            }
        });
    }

    pub(crate) fn show_updates(&self, cx: &mut Context<Self>) {
        if let Some(launcher) = &self.launcher {
            let updates = self.updates.clone();
            launcher.view.update(cx, |view, cx| view.set_updates(updates, cx));
        }
        self.show_dock(cx);
    }

    pub(crate) fn show_servers(&self, cx: &mut Context<Self>) {
        if let Some(launcher) = &self.launcher {
            let (cards, file) = self.shown_servers();
            launcher.view.update(cx, |view, cx| {
                view.set_servers(cards, cx);
                view.set_file(file, cx);
            });
        }
        self.show_dock(cx);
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
    pub(crate) fn monitor(&self) -> Monitor {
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
        if self.file_event(event, cx) {
            return;
        }
        let demo = self.arguments.demo.is_some();
        match event {
            LauncherEvent::Help => dialogs::usage(self.owner(), cx),
            LauncherEvent::LanguageChanged => self.save_language(cx),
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
                if let Some(Err(error)) = self.store.as_ref().map(|store| self.save_look(store, *appearance)) {
                    log::warn!("the look is not saved: {error}");
                }
                // From the look of Rusty Files to one of ours, or back: the theme may change too.
                if ui_kit::host::is_present() {
                    ui_kit::host::changed(cx);
                }
            }
            LauncherEvent::AddServer => self.add_server(cx),
            LauncherEvent::MakeGroup => self.make_group(cx),
            LauncherEvent::ImportServers if !demo => self.choose_lists(cx),
            LauncherEvent::ImportServers => self.review_import(demo::import(), cx),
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
            LauncherEvent::FavoriteServer(id) => self.favorite_server(id, cx),
            LauncherEvent::DeleteServer(id) => self.delete_server(id, cx),
            LauncherEvent::OrderServers(ids) => self.order_servers(ids, cx),
            LauncherEvent::KeepServer => self.keep_server(cx),
            LauncherEvent::LeaveServer => self.leave_server(cx),
            LauncherEvent::OpenLogs => match log_file::folder() {
                Some(folder) => win::process::open_folder(folder),
                None => self.tell(tr("Aucun journal n’a pu être créé.", "No log could be created."), cx),
            },
            LauncherEvent::Install => self.ask_to_install(cx),
            LauncherEvent::ChooseDefault => self.ask_to_open_rdp_files(cx),
            LauncherEvent::Connect => self.connect(cx),
            LauncherEvent::EditSignIn => self.edit_sign_in(cx),
            LauncherEvent::DeleteSignIn => self.delete_sign_in(cx),
            LauncherEvent::Save => self.save(cx),
            LauncherEvent::SaveAs => self.save_as(cx),
            LauncherEvent::Open => self.open_file(cx),
            LauncherEvent::AutomaticUpdates(on) => self.set_automatic_updates(*on, cx),
            LauncherEvent::CheckForUpdates => self.check_for_updates(cx),
            LauncherEvent::Restart => self.restart(cx),
            // Only with a file.
            LauncherEvent::ConnectFile
            | LauncherEvent::StartServer(_)
            | LauncherEvent::AddSavedServers
            | LauncherEvent::CloseFile => {}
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
    pub(crate) fn current_document(&self, settings: &Settings) -> Document {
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
        if let Some(editing) = &self.editing {
            // A copy: "Save" goes on writing to the saved server.
            let server = rdpfile::Server {
                document: self.current_document(&self.settings(cx)),
                ..editing.server.clone()
            };
            return self.write_server_file(server, true, cx);
        }
        let (shown, count) = self.savable(cx);
        if count < 2 {
            return self.save_computer_as(cx);
        }
        // One `.rdp` file cannot hold them: the user may mean all of them.
        let done = answer(cx, move |this: &mut Self, format: Option<Format>, cx| match format {
            Some(Format::Every(_)) => this.make_group_with(shown, cx),
            Some(_) => {
                let title = tr("Enregistrer sous", "Save As");
                let chosen = win::dialogs::save_for_windows(this.owner(), title, this.file.clone());
                this.save_to_chosen(chosen, cx);
            }
            None => {}
        });
        dialogs::format(self.owner(), vec![Format::Every(count), Format::Windows], done, cx);
    }

    /// What the tabs show, unless it is exactly a saved server, and how many computers there are with those.
    pub(crate) fn savable(&self, cx: &App) -> (Option<Shown>, usize) {
        let settings = self.settings(cx);
        if settings.address.trim().is_empty() {
            return (None, self.cards.len());
        }
        let document = self.current_document(&settings);
        let mut is_saved = false;
        // The tabs are about a remote desktop.
        for card in self.cards.iter().filter(|card| !card.server.protocol.is_ssh()) {
            let saved = Settings::from_document(&card.server.document);
            let mut asked = settings.clone();
            // The tabs only suggest the name.
            if asked.username.trim().is_empty() {
                asked.username.clone_from(&saved.username);
            }
            if same_address(&saved.address, &asked.address) {
                asked.address.clone_from(&saved.address);
            }
            if asked == saved {
                return (None, self.cards.len());
            }
            let mut asked_document = document.clone();
            asked.apply_to(&mut asked_document);
            is_saved |= groups::is_same(&card.server, &rdpfile::Server::new(asked_document));
        }
        let shown = Shown {
            server: rdpfile::Server::new(document),
            // The same connection with other settings: the user sees it, and does not get it twice unasked.
            chosen: !is_saved,
        };
        (Some(shown), self.cards.len() + usize::from(!is_saved))
    }

    fn save_computer_as(&mut self, cx: &mut Context<Self>) {
        let title = tr("Enregistrer sous", "Save As");
        let chosen = win::dialogs::save_rdp(self.owner(), title, self.file.clone());
        self.save_to_chosen(chosen, cx);
    }

    fn save_to_chosen(
        &mut self,
        chosen: impl Future<Output = win::Result<Option<PathBuf>>> + 'static,
        cx: &mut Context<Self>,
    ) {
        self.with_chosen_file(chosen, cx, |this, path, cx| {
            this.file = Some(path);
            this.save(cx);
        });
    }

    /// `working` meanwhile: no second dialog, no connection, and the program outlives its window until the answer.
    pub(crate) fn with_chosen_file<T: 'static>(
        &mut self,
        chosen: impl Future<Output = win::Result<Option<T>>> + 'static,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, T, &mut Context<Self>) + 'static,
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
                    Ok(Some(chosen)) => then(this, chosen, cx),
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
                this.stop_working(cx);
            });
        })
        .detach();
    }

    /// In the tabs.
    pub(crate) fn show_file(&mut self, document: Document, path: PathBuf, cx: &mut Context<Self>) {
        let settings = Settings::from_document(&document);
        self.close_file(cx);
        self.editing = None;
        self.show_editing(None, cx);
        self.document = document;
        self.file = Some(path);
        self.suggested_username.clear();
        self.set_settings(settings, cx);
        self.refresh_environment(cx);
    }

    fn open_file(&mut self, cx: &mut Context<Self>) {
        let chosen = win::dialogs::open_rdp(self.owner(), tr("Ouvrir", "Open"));
        self.with_chosen_file(chosen, cx, |this, path, cx| match read_file(&path) {
            Ok(File::One(document)) => {
                this.show_file(document, path, cx);
                this.show_tab(Tab::General, cx);
            }
            Ok(File::Group(group)) => {
                this.open_in_servers(group, path, cx);
                this.show_tab(Tab::Servers, cx);
            }
            Err(error) => this.tell(&cannot_open(&error), cx),
        });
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

/// What a `.rdp` or `.rrdp` file holds.
#[derive(Clone, PartialEq, Eq)]
pub(crate) enum File {
    One(Document),
    Group(Group),
}

pub(crate) fn read_file(path: &std::path::Path) -> Result<File, String> {
    let size = std::fs::metadata(path).map_err(|error| error.to_string())?.len();
    // A wrong file must not fill the memory.
    if size > Group::MAX_BYTES {
        return Err(tr("Le fichier est trop grand.", "The file is too large.").into());
    }
    let bytes = std::fs::read(path).map_err(|error| error.to_string())?;
    let read = if Group::is_group(&bytes) {
        Group::from_bytes(&bytes).map(File::Group)
    } else {
        Document::from_bytes(&bytes).map(File::One)
    };
    read.map_err(|error| error.to_string())
}

/// `/edit`: a `.rrdp` file with one computer is a group to add others to. An `.rdp` file has room for one only.
pub(crate) fn read_file_to_edit(path: &std::path::Path) -> Result<File, String> {
    let is_ours = path.extension().is_some_and(|end| end.eq_ignore_ascii_case("rrdp"));
    Ok(match read_file(path)? {
        File::One(document) if is_ours => File::Group(Group {
            name: path.file_stem().unwrap_or_default().to_string_lossy().into_owned(),
            members: vec![rdpfile::Member {
                server: rdpfile::Server::new(document),
                picture: None,
            }],
        }),
        file => file,
    })
}

pub(crate) fn cannot_open(error: &dyn std::fmt::Display) -> String {
    texts::error(
        "Ce fichier de connexion ne peut pas être ouvert.",
        "This connection file cannot be opened.",
        error,
    )
}

pub(crate) fn cannot_save(error: &dyn std::fmt::Display) -> String {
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
