//! The main window: collapsed form, and the five option tabs. It edits [`Settings`] and asks `app` for the rest.

use gpui_kit::*;
use rdpfile::Settings;

/// Facts from outside the settings, so that `--demo` and tests can fake them.
#[derive(Clone, Debug, Default)]
pub struct Environment {
    pub recent: Vec<SharedString>,
    /// A sign-in is saved for the current address.
    pub has_saved_sign_in: bool,
    /// Window sizes the display slider offers, smallest first. Full screen comes after the last.
    pub sizes: Vec<(u16, u16)>,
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
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    General,
    Display,
    LocalResources,
    Experience,
    Advanced,
}

pub struct Launcher {
    settings: Settings,
}

impl EventEmitter<LauncherEvent> for Launcher {}

impl Launcher {
    /// Logical client sizes of the window: collapsed and expanded.
    pub const COLLAPSED: (f32, f32) = (405.0, 212.0);
    pub const EXPANDED: (f32, f32) = (405.0, 454.0);

    pub fn new(settings: Settings, _environment: Environment, _window: &mut Window, _cx: &mut Context<Self>) -> Self {
        Self { settings }
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// After a file was opened or a dialog closed.
    pub fn set_settings(&mut self, _settings: Settings, _window: &mut Window, _cx: &mut Context<Self>) {
        todo!()
    }

    pub fn set_environment(&mut self, _environment: Environment, _cx: &mut Context<Self>) {
        todo!()
    }

    /// Greys the form out while connecting.
    pub fn set_busy(&mut self, _busy: bool, _cx: &mut Context<Self>) {
        todo!()
    }

    /// `None` collapses. The window resizes itself.
    pub fn show_options(&mut self, _tab: Option<Tab>, _window: &mut Window, _cx: &mut Context<Self>) {
        todo!()
    }
}

impl Render for Launcher {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}
