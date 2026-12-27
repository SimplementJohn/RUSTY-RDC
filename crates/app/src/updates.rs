//! Updates and the look of the windows: what the GitHub tab changes.

use std::{
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant},
};

use dock::Dock;
use gpui_kit::*;
use launcher::UpdateState;
use rdpfile::{Settings, Store};
use ui_kit::{
    host,
    i18n::{self, Language},
    theme::{Appearance, Material, Style},
};
use updater::{Paths, Release};

use crate::{add_on, client::Client, install::program};

const AUTOMATIC: &str = "automatic-updates";
const PROGRESS_EVERY: Duration = Duration::from_millis(100);
const LANGUAGE: &str = "language";
/// Apart: the add-on speaks the language of Rusty Files until the user chooses one there.
const ADD_ON_LANGUAGE: &str = "add-on language";
const FIRST_CHECK: Duration = Duration::from_secs(5);
/// Nobody touches the mouse or the keyboard any more: the window may close and come back.
const QUIET: Duration = Duration::from_secs(15);
/// The preference with the last version the program restarted for by itself.
const RESTARTED: &str = "restarted-for";
const EVERY: Duration = Duration::from_secs(4 * 60 * 60);
/// After a session, when the last check is older.
const AFTER_SESSION: Duration = Duration::from_secs(60 * 60);

/// The names of older versions stay readable. The Mica style is a material of the Rusty one now.
const STYLES: [(&str, Style); 6] = [
    ("rewind", Style::Rewind),
    ("original", Style::Original),
    ("rusty", Style::Rusty),
    ("mica", Style::Rusty),
    ("classic", Style::Original),
    ("modern", Style::Rusty),
];
const MATERIALS: [(&str, Material); 5] = [
    ("mica", Material::Mica),
    ("mica-alt", Material::MicaAlt),
    ("acrylic", Material::Acrylic),
    ("solid", Material::Solid),
    ("glass", Material::Glass),
];
/// Its five sliders, as numbers in the order of the GitHub tab.
const GLASS: &str = "glass";

pub fn material_named(name: &str) -> Option<Material> {
    MATERIALS
        .iter()
        .find_map(|(key, value)| (*key == name).then_some(*value))
}

fn glass_from(text: &str) -> Option<[u8; 5]> {
    let numbers: Vec<u8> = text
        .split(' ')
        .map(|number| number.parse().ok())
        .collect::<Option<_>>()?;
    Some(<[u8; 5]>::try_from(numbers).ok()?.map(|percent| percent.min(100)))
}

pub fn version() -> &'static str {
    env!("RUSTY_RDC_VERSION")
}

pub fn version_and_architecture() -> String {
    format!(
        "{} ({})",
        version(),
        if cfg!(target_arch = "aarch64") { "ARM64" } else { "x64" }
    )
}

pub fn saved_appearance(store: &Store) -> Appearance {
    fn named<T: Copy>(known: &[(&str, T)], name: Option<String>) -> Option<T> {
        let name = name?;
        known.iter().find_map(|(key, value)| (*key == name).then_some(*value))
    }
    let glass = store.preference(GLASS).and_then(|glass| glass_from(&glass));
    let opacity = store.preference("opacity").and_then(|opacity| opacity.parse().ok());
    let mut look = Appearance {
        style: named(&STYLES, store.preference("style")).unwrap_or(Appearance::DEFAULT.style),
        material: store
            .preference("material")
            .and_then(|name| material_named(&name))
            .unwrap_or(Appearance::DEFAULT.material),
        opacity: opacity.unwrap_or(Appearance::DEFAULT.opacity).min(100),
        ..Appearance::DEFAULT
    };
    if let Some(glass) = glass {
        look.set_glass_values(glass);
    }
    look
}

pub fn save_appearance(store: &Store, appearance: Appearance) -> std::io::Result<()> {
    fn name<T: PartialEq>(known: &[(&'static str, T)], value: &T) -> &'static str {
        known
            .iter()
            .find_map(|(key, known)| (known == value).then_some(*key))
            .unwrap_or_default()
    }
    store.set_preference("style", name(&STYLES, &appearance.style))?;
    store.set_preference("material", name(&MATERIALS, &appearance.material))?;
    store.set_preference(
        GLASS,
        &appearance.glass_values().map(|value| value.to_string()).join(" "),
    )?;
    store.set_preference("opacity", &appearance.opacity.to_string())
}

/// `None` follows Windows.
pub fn saved_language(store: &Store) -> Option<Language> {
    Language::from_code(&store.preference(language_name())?)
}

fn language_name() -> &'static str {
    if add_on::is_running() {
        ADD_ON_LANGUAGE
    } else {
        LANGUAGE
    }
}

pub fn are_automatic(store: &Store) -> bool {
    store.preference(AUTOMATIC).as_deref() != Some("off")
}

enum Found {
    Nothing,
    /// A local build that is not installed: the user downloads it.
    ToDownload(Release),
    Installed(Release),
    NotInstalled(Release),
}

impl Client {
    /// Checks soon after the start, then every few hours while the program runs.
    pub(crate) fn follow_updates(&self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(FIRST_CHECK).await;
            loop {
                let alive = this.update(cx, |this, cx| {
                    if this.updates.automatic {
                        this.check_for_updates(cx);
                    }
                });
                if alive.is_err() {
                    break;
                }
                cx.background_executor().timer(EVERY).await;
            }
        })
        .detach();
    }

    /// The user is back in front of the main window: a good time to propose a new version.
    pub(crate) fn check_again_after_session(&mut self, cx: &mut Context<Self>) {
        if self.updates.automatic && self.last_check.is_none_or(|last| last.elapsed() >= AFTER_SESSION) {
            self.check_for_updates(cx);
        }
    }

    pub(crate) fn set_automatic_updates(&mut self, on: bool, cx: &mut Context<Self>) {
        self.updates.automatic = on;
        if let Some(store) = &self.store
            && let Err(error) = store.set_preference(AUTOMATIC, if on { "on" } else { "off" })
        {
            log::warn!("the update choice is not saved: {error}");
        }
        self.show_updates(cx);
        if on {
            self.check_for_updates(cx);
        }
    }

    pub(crate) fn save_look(&self, store: &Store, appearance: Appearance) -> std::io::Result<()> {
        if host::is_present() {
            add_on::save_style(store)?;
            // That of Rusty Files is not ours to keep.
            if host::is_followed() {
                return Ok(());
            }
        }
        save_appearance(store, appearance)
    }

    /// Installs what it finds. The new version waits for the next start: nothing is ever interrupted.
    pub(crate) fn check_for_updates(&mut self, cx: &mut Context<Self>) {
        let busy = matches!(
            self.updates.state,
            UpdateState::Checking | UpdateState::Downloading { .. } | UpdateState::Ready(_)
        );
        if busy || self.arguments.demo.is_some() || self.updates.is_add_on {
            return;
        }
        self.last_check = Some(Instant::now());
        // What the main window proposes stays there meanwhile.
        let proposes = matches!(
            self.updates.state,
            UpdateState::Available(_) | UpdateState::InstallFailed(_)
        );
        if !proposes {
            self.set_update_state(UpdateState::Checking, cx);
        }
        let can_install = program().is_ok() && (updater::is_official() || self.updates.installed);
        cx.spawn(async move |this, cx| {
            let found = cx
                .background_executor()
                .spawn(async { updater::check(version()) })
                .await;
            let state = match found {
                Ok(None) => Found::Nothing,
                Ok(Some(release)) if can_install => {
                    let version = release.version.to_string().into();
                    let arrived = Arc::new(Mutex::new((0, None)));
                    let _shown = (!proposes).then(|| {
                        let (this, arrived) = (this.clone(), arrived.clone());
                        // Stops when it goes, before the next state is shown.
                        cx.spawn(async move |cx| show_download(&this, version, &arrived, cx).await)
                    });
                    let work = cx.background_executor().spawn(async move {
                        install(release, &|received, total| {
                            *arrived.lock().unwrap_or_else(PoisonError::into_inner) = (received, total);
                        })
                    });
                    work.await
                }
                Ok(Some(release)) => Found::ToDownload(release),
                Err(error) => {
                    log::warn!("updates cannot be checked: {error}");
                    _ = this.update(cx, |this, cx| {
                        if !proposes {
                            this.set_update_state(UpdateState::CheckFailed, cx);
                        }
                    });
                    return;
                }
            };
            let state = match state {
                Found::Nothing => UpdateState::Latest,
                Found::ToDownload(release) => UpdateState::Available(release.version.to_string().into()),
                Found::Installed(release) => UpdateState::Ready(release.version.to_string().into()),
                Found::NotInstalled(release) => UpdateState::InstallFailed(release.version.to_string().into()),
            };
            _ = this.update(cx, |this, cx| {
                this.set_update_state(state, cx);
                this.restart_when_quiet(cx);
            });
        })
        .detach();
    }

    /// `--demo:download`: a made-up download, from the check to the end.
    pub(crate) fn show_demo_download(&self, cx: &mut Context<Self>) {
        const TOTAL: u64 = 38_200_000;
        cx.spawn(async move |this, cx| {
            let mut states = vec![(UpdateState::Checking, 1500)];
            states.extend((0..=60).map(|step| {
                let state = UpdateState::Downloading {
                    version: "9.9.9".into(),
                    received: TOTAL * step / 60,
                    total: Some(TOTAL),
                };
                (state, 100)
            }));
            states.push((UpdateState::Ready("9.9.9".into()), 0));
            for (state, wait) in states {
                if this.update(cx, |this, cx| this.set_update_state(state, cx)).is_err() {
                    break;
                }
                cx.background_executor().timer(Duration::from_millis(wait)).await;
            }
        })
        .detach();
    }

    /// The windows speak it already. The menu of the files in Windows follows.
    pub(crate) fn save_language(&self, cx: &mut Context<Self>) {
        let code = i18n::chosen().map_or("windows", Language::code);
        if let Some(Err(error)) = self
            .store
            .as_ref()
            .map(|store| store.set_preference(language_name(), code))
        {
            log::warn!("the language is not saved: {error}");
        }
        // The demo changes nothing on this computer.
        if self.arguments.demo.is_none() {
            self.translate_installation(cx);
        }
        self.rename_windows(cx);
        self.show_dock(cx);
    }

    fn set_update_state(&mut self, state: UpdateState, cx: &mut Context<Self>) {
        self.updates.state = state;
        self.show_updates(cx);
    }

    /// Goes on to the new version by itself, at a moment when the user loses nothing and sees little of it.
    fn restart_when_quiet(&self, cx: &mut Context<Self>) {
        let UpdateState::Ready(version) = self.updates.state.clone() else {
            return;
        };
        // Once for each version: a new one that does not start well must not go round in circles.
        let done = self.store.as_ref().and_then(|store| store.preference(RESTARTED));
        if done.as_deref() == Some(version.as_ref()) {
            return;
        }
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(QUIET / 5).await;
                let goes_on = this.update(cx, |this, cx| {
                    if !this.updates.automatic || win::foreground::idle() < QUIET || !this.can_restart_unasked(cx) {
                        return true;
                    }
                    let noted = this
                        .store
                        .as_ref()
                        .map(|store| store.set_preference(RESTARTED, &version));
                    if matches!(noted, Some(Ok(()))) {
                        log::info!("restarting for version {version}");
                        this.restart(cx);
                    }
                    false
                });
                if !goes_on.unwrap_or(false) {
                    break;
                }
            }
        })
        .detach();
    }

    /// Nothing is open but the main window, and what it shows comes back.
    fn can_restart_unasked(&self, cx: &App) -> bool {
        let windows = cx.windows();
        let others = windows.iter().filter(|window| window.downcast::<Dock>().is_none());
        if self.working || !self.sessions.are_over() || !self.has_launcher() || others.count() != 1 {
            return false;
        }
        if self.file.is_some() || self.opened.is_some() || self.editing.is_some() || self.offer.is_some() {
            return false;
        }
        let Some(Ok(saved)) = self.store.as_ref().map(Store::load) else {
            return false;
        };
        let (mut shown, saved) = (self.settings(cx), Settings::from_document(&saved));
        // The program may have found the name by itself.
        if shown.username == self.suggested_username {
            shown.username.clone_from(&saved.username);
        }
        shown == saved
    }

    /// Never during a session.
    pub(crate) fn restart(&mut self, cx: &mut Context<Self>) {
        if self.restart_waits(cx) {
            return;
        }
        // The new version would give its start to this one.
        self.receiver = None;
        match program().and_then(|program| updater::restart(&Paths::beside(&program))) {
            Ok(()) => cx.quit(),
            Err(error) => log::error!("the new version does not start: {error}"),
        }
    }
}

/// What arrived, and the size of the whole.
type Arrived = Mutex<(u64, Option<u64>)>;

/// Often enough for a bar that glides.
async fn show_download(this: &WeakEntity<Client>, version: SharedString, arrived: &Arrived, cx: &mut AsyncApp) {
    loop {
        let (received, total) = *arrived.lock().unwrap_or_else(PoisonError::into_inner);
        let state = UpdateState::Downloading {
            version: version.clone(),
            received,
            total,
        };
        let shown = this.update(cx, |this, cx| {
            if this.updates.state != state {
                this.set_update_state(state, cx);
            }
        });
        if shown.is_err() {
            break;
        }
        cx.background_executor().timer(PROGRESS_EVERY).await;
    }
}

fn install(release: Release, progress: updater::Progress) -> Found {
    let installed = updater::download(&release, progress)
        .and_then(|bytes| Ok(updater::install(&Paths::beside(&program()?), &bytes)?));
    match installed {
        Ok(()) => {
            log::info!("version {} is installed for the next start", release.version);
            Found::Installed(release)
        }
        Err(error) => {
            log::error!("version {} is not installed: {error}", release.version);
            Found::NotInstalled(release)
        }
    }
}

#[cfg(test)]
mod tests {
    // Not everything: GPUI has a `test` macro of its own.
    use super::{AUTOMATIC, Appearance, MATERIALS, STYLES, Store, are_automatic, save_appearance, saved_appearance};

    #[test]
    fn the_look_is_remembered() {
        let folder = tempfile::tempdir().unwrap();
        let store = Store::new(folder.path().into(), None);
        assert_eq!(saved_appearance(&store), Appearance::DEFAULT);
        for (_, style) in STYLES {
            for (_, material) in MATERIALS {
                let appearance = Appearance {
                    style,
                    material,
                    opacity: 35,
                    surface: 7,
                    ..Appearance::DEFAULT
                };
                save_appearance(&store, appearance).unwrap();
                assert_eq!(saved_appearance(&store), appearance);
            }
        }
        for (old, style) in [
            ("mica", super::Style::Rusty),
            ("classic", super::Style::Original),
            ("modern", super::Style::Rusty),
        ] {
            store.set_preference("style", old).unwrap();
            assert_eq!(saved_appearance(&store).style, style);
        }
        for wrong in ["", "1 2 3 4", "1 2 3 4 x", "1 2 3 4 5 6", "-1 2 3 4 5"] {
            store.set_preference("glass", wrong).unwrap();
            assert_eq!(saved_appearance(&store).glass_values(), [50; 5], "{wrong}");
        }
        store.set_preference("glass", "0 20 40 60 200").unwrap();
        assert_eq!(saved_appearance(&store).glass_values(), [0, 20, 40, 60, 100]);
        store.set_preference("glass", "50 50 50 50 50").unwrap();
        store.set_preference("material", "wood").unwrap();
        store.set_preference("opacity", "900").unwrap();
        let read = saved_appearance(&store);
        assert_eq!(
            (read.material, read.opacity),
            (Appearance::DEFAULT.material, Appearance::DEFAULT.opacity)
        );
    }

    #[test]
    fn updates_are_automatic_until_turned_off() {
        let folder = tempfile::tempdir().unwrap();
        let store = Store::new(folder.path().into(), None);
        assert!(are_automatic(&store));
        store.set_preference(AUTOMATIC, "off").unwrap();
        assert!(!are_automatic(&store));
    }
}
