//! The main window: collapsed form, and the option tabs. It edits [`Settings`] and asks `app` for the rest.

mod banner;
mod layout;
mod pages;
mod servers;
mod sign_in;
mod strip;

use std::rc::Rc;

use gpui_kit::*;
use rdpfile::Settings;
use ui_kit::{
    host::LookChanged,
    i18n::tr,
    theme,
    widgets::{Handler, TextField, TextFieldEvent, button, disclosure, label, tabs},
};

use layout::{place, x, y};
pub use servers::Card;

/// Facts from outside the settings, so that `--demo` and tests can fake them.
#[derive(Clone, Debug, Default)]
pub struct Environment {
    pub recent: Vec<SharedString>,
    /// A sign-in is saved for the current address.
    pub has_saved_sign_in: bool,
    /// Window sizes the display slider offers, smallest first. Full screen comes after the last.
    pub sizes: Vec<(u16, u16)>,
}

/// What the GitHub tab shows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Updates {
    /// Of the running program, with its architecture.
    pub version: SharedString,
    pub automatic: bool,
    pub state: UpdateState,
    /// This is the installed program, not a downloaded copy.
    pub installed: bool,
    /// Rusty Files installed this program as an add-on, and updates it.
    pub is_add_on: bool,
    /// The project has a Buy Me a Coffee page.
    pub donations: bool,
}

/// The texts are version numbers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum UpdateState {
    /// Not checked yet.
    #[default]
    Unknown,
    Checking,
    Latest,
    /// There is one, which this program cannot install itself: the button opens its page.
    Available(SharedString),
    /// Then it is checked and installed, which takes a moment more.
    Downloading {
        version: SharedString,
        /// In bytes.
        received: u64,
        /// `None` until the server said it.
        total: Option<u64>,
    },
    /// Installed: the next start runs it.
    Ready(SharedString),
    CheckFailed,
    InstallFailed(SharedString),
}

pub enum LauncherEvent {
    Connect,
    /// The address changed: `app` refreshes the environment and the user name.
    AddressChanged(SharedString),
    EditSignIn,
    DeleteSignIn,
    Save,
    SaveAs,
    Open,
    AudioSettings,
    MoreResources,
    GatewaySettings,
    Help,
    OpenProject,
    ReportProblem,
    /// The folder of the log files.
    OpenLogs,
    Install,
    /// Which program opens `.rdp` files.
    ChooseDefault,
    Donate,
    AutomaticUpdates(bool),
    /// Already applied: `app` saves it.
    AppearanceChanged(theme::Appearance),
    /// Already applied: `app` saves it.
    LanguageChanged,
    CheckForUpdates,
    OpenRelease,
    /// Starts the new version in place of this one.
    Restart,
    /// To an address, with the settings of the tabs.
    ConnectTo(String),
    /// These name a saved server by its id.
    ConnectServer(String),
    EditServer(String),
    DuplicateServer(String),
    ExportServer(String),
    DeleteServer(String),
    /// Marks it, or no longer.
    FavoriteServer(String),
    /// Every id, in the new order.
    OrderServers(Vec<String>),
    AddServer,
    /// Several servers in one file.
    MakeGroup,
    /// From the files of another program.
    ImportServers,
    /// Saves the computer of [`Launcher::set_offer`].
    KeepServer,
    /// To every computer of the file of [`Launcher::set_file`].
    ConnectFile,
    /// This computer of the file starts with it, or no longer does.
    StartServer(String),
    /// Some of the saved ones, to that file.
    AddSavedServers,
    /// Back to the saved servers.
    CloseFile,
    /// Back from the settings of a saved server, without saving them.
    LeaveServer,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Servers,
    General,
    Display,
    LocalResources,
    Experience,
    Advanced,
    GitHub,
}

impl Tab {
    const ALL: [Self; 7] = [
        Self::Servers,
        Self::General,
        Self::Display,
        Self::LocalResources,
        Self::Experience,
        Self::Advanced,
        Self::GitHub,
    ];

    fn title(self) -> &'static str {
        match self {
            Self::Servers => tr("Serveurs", "Servers"),
            Self::General => tr("Général", "General"),
            Self::Display => tr("Affichage", "Display"),
            Self::LocalResources => tr("Ressources locales", "Local Resources"),
            Self::Experience => tr("Expérience", "Experience"),
            Self::Advanced => tr("Avancé", "Advanced"),
            Self::GitHub => "GitHub",
        }
    }
}

pub struct Launcher {
    settings: Settings,
    environment: Environment,
    updates: Updates,
    address: Entity<TextField>,
    username: Entity<TextField>,
    /// `None` when collapsed.
    tab: Option<Tab>,
    busy: bool,
    servers: Vec<Card>,
    search: Entity<TextField>,
    /// The only servers shown, while nothing is searched.
    tag: Option<String>,
    /// Of a card.
    menu: Option<servers::Menu>,
    editing: Option<SharedString>,
    /// Where the list of servers is.
    list: ScrollHandle,
    /// The servers are those of this file.
    file: Option<SharedString>,
    offer: Option<SharedString>,
    /// The version the user does not want to hear about before the next start.
    postponed: Option<SharedString>,
    /// The window has room for the strip.
    has_strip: bool,
    /// The sliders of HyperGlass are in the GitHub tab, in place of its first cards.
    glass_open: bool,
}

impl EventEmitter<LauncherEvent> for Launcher {}

impl Launcher {
    /// Logical client sizes of the window: collapsed and expanded.
    pub const COLLAPSED: (f32, f32) = (405.0, 213.0);
    pub const EXPANDED: (f32, f32) = (405.0, 454.0);

    /// Client size of the window in the current style, without the strip.
    pub fn window_size(expanded: bool) -> Size<Pixels> {
        let (width, height) = if expanded { Self::EXPANDED } else { Self::COLLAPSED };
        size(theme::dp(width), theme::dp(height))
    }

    /// The client size it needs now.
    pub fn size(&self) -> Size<Pixels> {
        let mut size = Self::window_size(self.tab.is_some());
        if self.strip().is_some() {
            size.height += theme::dp(strip::HEIGHT);
        }
        size
    }

    pub fn new(settings: Settings, environment: Environment, window: &mut Window, cx: &mut Context<Self>) -> Self {
        theme::follow_windows(window, cx);
        theme::keep_dressed(window, cx);
        cx.observe_global_in::<LookChanged>(window, |this, window, cx| {
            theme::dress(window, cx);
            this.resize(window, cx);
            cx.notify();
        })
        .detach();
        cx.observe_window_activation(window, |_, window, _| theme::refresh_accent(window))
            .detach();
        let recent = environment.recent.clone();
        let address = cx.new(|cx| TextField::new(cx).history(recent));
        let username = cx.new(TextField::new);
        cx.subscribe(&address, |this, _, event, cx| match event {
            TextFieldEvent::Changed(text) => {
                this.settings.address = text.to_string();
                cx.emit(LauncherEvent::AddressChanged(text.clone()));
                cx.notify();
            }
            TextFieldEvent::Submitted => {}
        })
        .detach();
        cx.subscribe(&username, |this, _, event, _| {
            if let TextFieldEvent::Changed(text) = event {
                this.settings.username = text.to_string();
            }
        })
        .detach();
        let search = cx.new(TextField::new);
        cx.subscribe(&search, |this, _, _, cx| {
            this.menu = None;
            // A search is for every server.
            this.tag = None;
            cx.notify();
        })
        .detach();
        address.focus_handle(cx).focus(window, cx);

        let mut this = Self {
            settings,
            environment,
            updates: Updates::default(),
            address,
            username,
            tab: None,
            busy: false,
            servers: Vec::new(),
            search,
            tag: None,
            menu: None,
            editing: None,
            list: ScrollHandle::new(),
            file: None,
            offer: None,
            postponed: None,
            has_strip: false,
            glass_open: false,
        };
        this.sync_fields(cx);
        this.address.update(cx, TextField::select_all);
        this
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// After a file was opened or a dialog closed.
    pub fn set_settings(&mut self, settings: Settings, _: &mut Window, cx: &mut Context<Self>) {
        self.settings = settings;
        self.sync_fields(cx);
        cx.notify();
    }

    pub fn set_environment(&mut self, environment: Environment, cx: &mut Context<Self>) {
        if environment.recent != self.environment.recent {
            let recent = environment.recent.clone();
            self.address.update(cx, |address, cx| address.set_history(recent, cx));
        }
        self.environment = environment;
        self.sync_fields(cx);
        cx.notify();
    }

    pub fn set_updates(&mut self, updates: Updates, cx: &mut Context<Self>) {
        self.updates = updates;
        cx.notify();
    }

    /// Greys the form out while connecting.
    pub fn set_busy(&mut self, busy: bool, cx: &mut Context<Self>) {
        self.busy = busy;
        self.sync_fields(cx);
        cx.notify();
    }

    /// `None` collapses. The window resizes itself.
    pub fn show_options(&mut self, tab: Option<Tab>, window: &mut Window, cx: &mut Context<Self>) {
        self.select_tab(tab, window, cx);
        if tab == Some(Tab::Servers) {
            self.search.focus_handle(cx).focus(window, cx);
        }
    }

    fn select_tab(&mut self, tab: Option<Tab>, window: &mut Window, cx: &mut Context<Self>) {
        let resize = tab.is_some() != self.tab.is_some();
        self.glass_open = false;
        self.tab = tab;
        self.menu = None;
        cx.notify();
        if resize {
            self.resize(window, cx);
        }
    }

    fn resize(&self, window: &Window, cx: &mut Context<Self>) {
        let hwnd = win::window::hwnd(window);
        if hwnd == 0 {
            return;
        }
        let size = self.size();
        let physical = |length: Pixels| (length.as_f32() * window.scale_factor()).round() as u32;
        let (width, height) = (physical(size.width), physical(size.height));
        // Windows calls GPUI back during the resize: this update must be over by then.
        cx.spawn(async move |_, _| win::window::set_client_size(hwnd, width, height))
            .detach();
    }

    pub(crate) fn set_appearance(
        &mut self,
        appearance: theme::Appearance,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !ui_kit::host::is_followed() {
            theme::set_appearance(appearance);
        }
        theme::dress(window, cx);
        self.resize(window, cx);
        cx.emit(LauncherEvent::AppearanceChanged(appearance));
        cx.notify();
    }

    /// Brings the two fields in line with the settings. A field that already shows the right text is left alone: the
    /// user may be typing in it.
    fn sync_fields(&mut self, cx: &mut Context<Self>) {
        let enabled = !self.busy;
        let sync = |field: &Entity<TextField>, text: &str, enabled: bool, cx: &mut Context<Self>| {
            field.update(cx, |field, cx| {
                if field.text().as_ref() != text {
                    field.set_text(text.to_owned(), cx);
                }
                if field.is_enabled() != enabled {
                    field.set_enabled(enabled, cx);
                }
            });
        };
        sync(&self.address, &self.settings.address, enabled, cx);
        let editable = enabled && !self.environment.has_saved_sign_in;
        sync(&self.username, &self.settings.username, editable, cx);
    }

    /// A handler that changes the settings.
    fn edit<T: 'static>(cx: &Context<Self>, change: fn(&mut Settings, T)) -> Handler<T> {
        let this = cx.entity();
        Rc::new(move |value, _, cx| {
            this.update(cx, |this, cx| {
                change(&mut this.settings, value);
                cx.notify();
            });
        })
    }

    /// A handler that asks `app` for something.
    fn send(cx: &Context<Self>, event: fn() -> LauncherEvent) -> Handler<()> {
        let this = cx.entity();
        Rc::new(move |(), _, cx| this.update(cx, |_, cx| cx.emit(event())))
    }

    /// The form of the collapsed window.
    fn collapsed(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        // The main dialog is eight pixels lower in its template than on screen.
        div()
            .absolute()
            .top(theme::dp(-8.))
            .left_0()
            .child(place(
                (7, 56, 44, 8),
                label(tr("Or&dinateur\u{a0}:", "&Computer:"), !self.busy, window, cx),
            ))
            .child(place((54, 53, 158, 14), self.address.clone()))
            .child(
                div()
                    .absolute()
                    .left(x(7))
                    .top(y(74))
                    .child(self.sign_in_summary(window, cx)),
            )
    }

    fn expanded(&mut self, tab: Tab, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let page = match tab {
            Tab::Servers => self.servers_page(window, cx),
            Tab::General => self.general_page(window, cx),
            Tab::Display => self.display_page(window, cx),
            Tab::LocalResources => self.local_resources_page(window, cx),
            Tab::Experience => self.experience_page(window, cx),
            Tab::Advanced => self.advanced_page(window, cx),
            Tab::GitHub => self.github_page(window, cx),
        };
        let this = cx.entity();
        let tabs = tabs(
            "tabs",
            Tab::ALL.map(|tab| tab.title().into()).to_vec(),
            tab as usize,
            theme::dp(389.),
            div().absolute().left(theme::dp(3.)).top(theme::dp(1.)).child(page),
            Rc::new(move |index: usize, window, cx| {
                this.update(cx, |this, cx| {
                    let tab = Tab::ALL.get(index).copied();
                    // The arrows go on through the tabs.
                    if window.last_input_was_keyboard() {
                        this.select_tab(tab, window, cx);
                    } else {
                        this.show_options(tab, window, cx);
                    }
                });
            }),
            window,
            cx,
        );
        div()
            .absolute()
            .left(theme::dp(6.))
            .top(theme::dp(73.))
            .w(theme::dp(391.))
            .h(theme::dp(333.))
            // The faint shadow of the page.
            .child(
                div()
                    .absolute()
                    .left(theme::dp(0.))
                    .top(theme::dp(20.))
                    .right(theme::dp(-2.))
                    .bottom(theme::dp(-1.))
                    .bg(theme::tab()),
            )
            .child(tabs)
    }

    fn footer(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let expanded = self.tab.is_some();
        let this = cx.entity();
        let toggle = disclosure(
            "options",
            if expanded {
                tr("Masquer les &options", "Hide &Options")
            } else {
                tr("Afficher les &options", "Show &Options")
            },
            expanded,
            true,
            Rc::new(move |(), window, cx| {
                this.update(cx, |this, cx| {
                    let tab = if this.tab.is_some() { None } else { Some(Tab::General) };
                    this.show_options(tab, window, cx);
                });
            }),
            window,
            cx,
        );
        let connect = button(
            "connect",
            tr("&Connexion", "Co&nnect"),
            true,
            !self.busy && (self.tab != Some(Tab::Servers) || self.can_connect_from_servers(cx)),
            {
                let this = cx.entity();
                Rc::new(move |(), _, cx| {
                    this.update(cx, |this, cx| match this.tab {
                        Some(Tab::Servers) => this.connect_from_servers(cx),
                        _ => cx.emit(LauncherEvent::Connect),
                    });
                })
            },
            window,
            cx,
        );
        let help = button(
            "help",
            tr("&Aide", "&Help"),
            false,
            true,
            Self::send(cx, || LauncherEvent::Help),
            window,
            cx,
        );
        let at = |left: f32| {
            div()
                .absolute()
                .top_0()
                .left(theme::dp(left))
                .w(theme::dp(75.))
                .h(theme::dp(23.))
        };
        div()
            .absolute()
            .left_0()
            .right_0()
            .bottom(theme::dp(8.))
            .h(theme::dp(23.))
            .child(
                div()
                    .absolute()
                    .top(theme::dp(3.))
                    .left(theme::dp(if expanded { 8. } else { 13. }))
                    .child(toggle),
            )
            .child(at(239.).child(connect))
            .child(at(320.).child(help))
    }
}

impl Focusable for Launcher {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.address.focus_handle(cx)
    }
}

impl Render for Launcher {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let form = match self.tab {
            Some(tab) => self.expanded(tab, window, cx),
            None => self.collapsed(window, cx),
        };
        let strip = self.strip();
        if self.has_strip != strip.is_some() {
            self.has_strip = strip.is_some();
            self.resize(window, cx);
        }
        let top = if strip.is_some() { strip::HEIGHT } else { 0. };
        let strip = strip.map(|strip| self.strip_view(strip, window, cx));
        div()
            .relative()
            .size_full()
            .overflow_hidden()
            .bg(theme::face())
            .children(strip)
            .child(
                div()
                    .absolute()
                    .top(theme::dp(top))
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .child(banner::banner(window))
                    .child(form)
                    .child(self.footer(window, cx)),
            )
    }
}

#[cfg(test)]
mod tests;
