//! The program as an add-on of Rusty Files, which installs it, updates it and removes it: its rules are in
//! `docs/addons.md` there, our side is in `docs/decisions/0024`. It looks like Rusty Files, also when that changes. A program
//! of our own beside Rusty Files can have that look too: `docs/decisions/0025`.

use std::{
    path::{Path, PathBuf},
    sync::OnceLock,
    time::{Duration, Instant, SystemTime},
};

use gpui_kit::{Context, Rgba, rgba};
use rdpfile::Store;
use serde_json::Value;
use ui_kit::{
    host::{self, Colors, Glass, HostLook},
    i18n::{self, Language},
    theme::Material,
};

use crate::{
    arguments::{Arguments, BadArgument},
    client::Client,
};

/// Its name in the list of Rusty Files, which names its folder and the program.
const ID: &str = "rusty-rdc";
/// Where Rusty Files says its look is.
const LOOK: &str = "RUSTYFILES_LOOK";
/// The preference: `own` when the user prefers one of our styles.
const STYLE: &str = "add-on style";
/// The same for a program that is not the add-on. The two share their preferences.
const STYLE_BESIDE: &str = "rusty files look";
const EVERY: Duration = Duration::from_millis(500);
/// How long after each failure the glass is tried again, as Rusty Files does. Most failures pass: a monitor that wakes
/// up, a driver that starts again, another program that takes the screen.
const TRY_GLASS_AFTER: [Duration; 3] = [
    Duration::from_secs(5),
    Duration::from_secs(30),
    Duration::from_secs(120),
];
/// Glass that held this long starts over with the first pause.
const GLASS_HOLDS: Duration = Duration::from_secs(300);

/// When to try the glass again.
#[derive(Default)]
struct GlassRetry {
    tries: usize,
    failed_at: Option<Instant>,
    tried_at: Option<Instant>,
}

impl GlassRetry {
    /// `true`: now.
    fn is_due(&mut self, works: bool, now: Instant) -> bool {
        if works {
            self.failed_at = None;
            if self.tried_at.is_some_and(|tried| now - tried >= GLASS_HOLDS) {
                *self = Self::default();
            }
            return false;
        }
        let failed_at = *self.failed_at.get_or_insert(now);
        let due = TRY_GLASS_AFTER
            .get(self.tries)
            .is_some_and(|pause| now - failed_at >= *pause);
        if due {
            self.tries += 1;
            self.failed_at = None;
            self.tried_at = Some(now);
        }
        due
    }
}

/// The file with the look of Rusty Files. `None`: this program is not an add-on.
fn look_file() -> Option<&'static Path> {
    static FILE: OnceLock<Option<PathBuf>> = OnceLock::new();
    let file = FILE.get_or_init(|| {
        let beside = folder_of_add_ons(&std::env::current_exe().ok()?)?.join("look.json");
        let named = std::env::var_os(LOOK).map(PathBuf::from);
        Some(named.filter(|path| path.is_absolute()).unwrap_or(beside))
    });
    file.as_deref()
}

/// Where a Rusty Files on this computer writes its look, for a program that is not its add-on.
fn look_beside() -> Option<&'static Path> {
    static FILE: OnceLock<Option<PathBuf>> = OnceLock::new();
    let file = FILE.get_or_init(|| {
        let folder = std::env::var_os("LOCALAPPDATA").map(PathBuf::from)?;
        look_of(&folder)
    });
    file.as_deref()
}

/// Nothing when Rusty Files is gone: its look may stay behind.
fn look_of(local: &Path) -> Option<PathBuf> {
    let is_there = local.join("rustyfiles/current/rustyfiles.exe").is_file();
    let look = local.join("rustyfiles-addons/look.json");
    (is_there && look.is_file()).then_some(look)
}

pub fn is_running() -> bool {
    look_file().is_some()
}

/// Of `<add-ons>\rusty-rdc\<version>\rusty-rdc.exe`. The variable alone proves nothing: whatever an add-on starts, such as
/// a terminal, gets it too.
fn folder_of_add_ons(program: &Path) -> Option<PathBuf> {
    let own = program.parent()?.parent()?;
    let is_ours = own.file_name()?.eq_ignore_ascii_case(ID) && own.join("installed.json").is_file();
    is_ours.then(|| own.parent().map(Path::to_owned))?
}

/// The command line without what Rusty Files adds to it, and what that says.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Line {
    pub arguments: Vec<String>,
    pub theme: Option<String>,
    pub language: Option<String>,
}

impl Line {
    /// Rusty Files writes `--theme dark --lang en`, and a later one may add options we do not know.
    pub fn read(line: impl IntoIterator<Item = String>) -> Self {
        let mut read = Self::default();
        let mut line = line.into_iter().peekable();
        while let Some(argument) = line.next() {
            match argument.as_str() {
                "--theme" => read.theme = line.next_if(|value| !value.starts_with("--")),
                "--lang" => read.language = line.next_if(|value| !value.starts_with("--")),
                option if option.starts_with("--") => {
                    let known = Arguments::parse([argument.clone()]);
                    if !matches!(known, Err(BadArgument::Unknown(_))) {
                        read.arguments.push(argument);
                    }
                }
                _ => read.arguments.push(argument),
            }
        }
        read
    }

    /// For the first windows, until the file with the look says more.
    pub fn apply(&self) {
        if let Some(code) = &self.language {
            i18n::follow(language(code));
        }
    }

    pub fn is_dark(&self) -> Option<bool> {
        match self.theme.as_deref()? {
            "dark" | "black" => Some(true),
            "light" => Some(false),
            _ => None,
        }
    }
}

/// `fr-FR` or `fr`. English for one we do not have.
fn language(code: &str) -> Language {
    let primary = code.split(['-', '_']).next().unwrap_or_default();
    Language::from_code(primary).unwrap_or(Language::English)
}

/// What the file says. A field that is missing or wrong has a plain value: a later Rusty Files may write others.
#[derive(Debug, PartialEq)]
struct Look {
    look: HostLook,
    language: Option<Language>,
}

fn parse(text: &str) -> Option<Look> {
    let file: Value = serde_json::from_str(text).ok()?;
    let dark = file["theme"].as_str()? != "light";
    let colors = &file["colors"];
    let color = |name: &str, light: u32, on_dark: u32| {
        let written = colors[name].as_str().and_then(color);
        written.unwrap_or_else(|| rgba(if dark { on_dark } else { light }))
    };
    let glass = &file["glass"];
    let percent = |name: &str| glass[name].as_u64().map_or(50, |value| value.min(100) as u8);
    let look = HostLook {
        dark,
        font: file["font"].as_str().unwrap_or_default().to_owned(),
        text_percent: file["text_percent"]
            .as_u64()
            .map_or(100, |value| value.min(1000) as u16),
        material: match file["material"].as_str() {
            Some("mica") => Material::Mica,
            Some("mica_alt") => Material::MicaAlt,
            Some("acrylic") => Material::Acrylic,
            Some("glass") => Material::Glass,
            _ => Material::Solid,
        },
        glass: Glass {
            frost: percent("frost"),
            tint: percent("tint"),
            refraction: percent("refraction"),
            saturation: percent("saturation"),
        },
        surface: percent("surface"),
        colors: Colors {
            window: color("window", 0xf3f3f3ff, 0x202020ff),
            content: color("content", 0xffffff80, 0x14141473),
            card: color("card", 0xffffffff, 0x2c2c2cff),
            text: color("text", 0x000000e6, 0xfffffff0),
            text_secondary: color("text_secondary", 0x000000a0, 0xffffffb3),
            border: color("border", 0x00000014, 0xffffff14),
            accent: color("accent", 0x005fb8ff, 0x60cdffff),
            accent_text: color("accent_text", 0xffffffff, 0x000000e6),
            hover: color("hover", 0x0000000c, 0xffffff0f),
            pressed: color("pressed", 0x00000010, 0xffffff1a),
        },
    };
    Some(Look {
        look,
        language: file["language"].as_str().map(language),
    })
}

/// `#RRGGBB` or `#RRGGBBAA`.
fn color(text: &str) -> Option<Rgba> {
    let digits = text.strip_prefix('#')?;
    if !digits.bytes().all(|digit| digit.is_ascii_hexdigit()) {
        return None;
    }
    let value = u32::from_str_radix(digits, 16).ok()?;
    match digits.len() {
        6 => Some(rgba(value << 8 | 0xff)),
        8 => Some(rgba(value)),
        _ => None,
    }
}

fn read(file: &Path) -> Option<Look> {
    parse(&std::fs::read_to_string(file).ok()?)
}

fn apply(look: Look) {
    host::set(look.look);
    // Beside Rusty Files we stay with the language of Windows.
    if let Some(language) = look.language.filter(|_| is_running()) {
        i18n::follow(language);
    }
}

/// Before the first window. Without a `store`, only for the add-on: made-up data must not have the look of this computer.
pub fn start(store: Option<&Store>) {
    let Some(file) = look_file().or_else(|| store.and_then(|_| look_beside())) else {
        return;
    };
    host::follow(store.is_none_or(is_wanted));
    match read(file) {
        Some(look) => apply(look),
        None => log::warn!("the look of Rusty Files cannot be read"),
    }
}

/// Who never chose a style gets that of Rusty Files.
fn is_wanted(store: &Store) -> bool {
    if is_running() {
        return store.preference(STYLE).as_deref() != Some("own");
    }
    match store.preference(STYLE_BESIDE) {
        Some(choice) => choice != "own",
        None => store.preference("style").is_none(),
    }
}

pub fn save_style(store: &Store) -> std::io::Result<()> {
    let name = if is_running() { STYLE } else { STYLE_BESIDE };
    store.set_preference(name, if host::is_followed() { "rusty files" } else { "own" })
}

impl Client {
    /// The file is small and changes when the user changes the look: its time is enough to see it. Also looks after the glass,
    /// which may stop later.
    pub(crate) fn follow_rusty_files(&self, cx: &mut Context<Self>) {
        // Set before the first window: see `start`.
        let file = host::is_present().then(|| look_file().or_else(look_beside)).flatten();
        if cfg!(not(windows)) && file.is_none() {
            return;
        }
        cx.spawn(async move |this, cx| {
            let mut seen: Option<SystemTime> = None;
            let mut retry = GlassRetry::default();
            loop {
                let changed = cx
                    .background_executor()
                    .spawn(async move {
                        let file = file?;
                        let time = std::fs::metadata(file).and_then(|data| data.modified()).ok();
                        // The first time also: it may have changed since the start.
                        (time != seen).then(|| (time, read(file)))
                    })
                    .await;
                let mut look = None;
                // One that cannot be read is tried again.
                if let Some((time, Some(new))) = changed {
                    seen = time;
                    look = Some(new);
                }
                let alive = this.update(cx, |this, cx| {
                    let failure = win::glass::tidy();
                    if let Some(why) = &failure {
                        log::warn!("the glass stopped: acrylic instead ({why})");
                        host::give_up_glass();
                    }
                    let again = retry.is_due(host::glass_works(), Instant::now());
                    if again {
                        log::info!("the glass is tried again");
                        host::try_glass_again();
                    }
                    if look.is_some() || failure.is_some() || again {
                        look.into_iter().for_each(apply);
                        host::changed(cx);
                        this.rename_windows(cx);
                        this.show_dock(cx);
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
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = r##"{
        "version": 1, "theme": "dark", "theme_setting": "system", "language": "fr-FR", "accent": "#DB9EE5",
        "font": "Segoe UI Variable Text", "text_percent": 112, "material": "glass",
        "glass": { "frost": 87, "tint": 100, "refraction": 42, "saturation": 61, "surface": 40 },
        "colors": { "window": "#20202066", "card": "#2C2C2C", "accent": "#DB9EE5", "text": "red" },
        "later": [1, 2]
    }"##;

    fn line(text: &str) -> Line {
        Line::read(text.split_whitespace().map(str::to_owned))
    }

    #[test]
    fn lost_glass_is_tried_again_three_times() {
        let start = Instant::now();
        let at = |seconds| start + Duration::from_secs(seconds);
        let mut retry = GlassRetry::default();
        assert!(!retry.is_due(true, at(0)));
        assert!(!retry.is_due(false, at(10)) && !retry.is_due(false, at(14)));
        assert!(retry.is_due(false, at(15)));
        // Tried, and lost at once.
        assert!(!retry.is_due(false, at(16)) && !retry.is_due(false, at(45)));
        assert!(retry.is_due(false, at(46)));
        assert!(!retry.is_due(false, at(47)) && retry.is_due(false, at(167)));
        assert!(!retry.is_due(false, at(168)) && !retry.is_due(false, at(9_000)));
        // The user chose it again, and it held: a later failure has all its tries.
        assert!(!retry.is_due(true, at(9_001)));
        assert!(!retry.is_due(false, at(9_002)) && retry.is_due(false, at(9_007)));
    }

    #[test]
    fn the_look_is_read() {
        let Look { look, language } = parse(FILE).unwrap();
        assert_eq!(language, Some(Language::French));
        assert!(look.dark);
        assert_eq!((look.font.as_str(), look.text_percent), ("Segoe UI Variable Text", 112));
        assert_eq!(
            (look.material, look.glass.frost, look.surface),
            (Material::Glass, 87, 40)
        );
        assert_eq!(look.colors.window, rgba(0x20202066));
        assert_eq!(look.colors.accent, rgba(0xdb9ee5ff));
        // Wrong, then missing.
        assert_eq!(look.colors.text, rgba(0xfffffff0));
        assert_eq!(look.colors.hover, rgba(0xffffff0f));
    }

    #[test]
    fn a_file_from_another_version_is_no_trouble() {
        for text in ["", "{", "[]", "{}", r#"{"theme": 4}"#] {
            assert_eq!(parse(text), None, "{text}");
        }
        let look = parse(r#"{"theme": "light", "material": "jelly", "glass": null, "language": "tr-TR"}"#).unwrap();
        assert!(!look.look.dark);
        assert_eq!(look.look.material, Material::Solid);
        assert_eq!(look.language, Some(Language::English));
        for wrong in ["", "#", "#12345", "#+12345", "#ééé", "123456"] {
            assert_eq!(color(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn what_rusty_files_adds_to_the_line_is_taken_out() {
        let read = line("--theme dark --lang fr --glow office.rdp /edit");
        assert_eq!(read.arguments, ["office.rdp", "/edit"]);
        assert_eq!((read.is_dark(), read.language.as_deref()), (Some(true), Some("fr")));
        assert_eq!(line("--theme system").is_dark(), None);
        assert_eq!(line("--theme --lang").arguments, [""; 0]);
        // Ours stay, also those with a mistake that the user must see.
        assert_eq!(line("--demo:github /wrong").arguments, ["--demo:github", "/wrong"]);
    }

    #[test]
    fn beside_rusty_files_its_look_is_for_who_chose_no_style() {
        let folder = tempfile::tempdir().unwrap();
        assert_eq!(look_of(folder.path()), None);
        std::fs::create_dir_all(folder.path().join("rustyfiles-addons")).unwrap();
        let look = folder.path().join("rustyfiles-addons/look.json");
        std::fs::write(&look, "{}").unwrap();
        // The look alone stays behind when Rusty Files is removed.
        assert_eq!(look_of(folder.path()), None);
        std::fs::create_dir_all(folder.path().join("rustyfiles/current")).unwrap();
        std::fs::write(folder.path().join("rustyfiles/current/rustyfiles.exe"), "").unwrap();
        assert_eq!(look_of(folder.path()), Some(look));

        let store = Store::new(folder.path().join("ours"), None);
        assert!(is_wanted(&store));
        store.set_preference("style", "rusty").unwrap();
        assert!(!is_wanted(&store));
        store.set_preference(STYLE_BESIDE, "rusty files").unwrap();
        assert!(is_wanted(&store));
        store.set_preference(STYLE_BESIDE, "own").unwrap();
        assert!(!is_wanted(&store));
    }

    #[test]
    fn only_the_folder_of_the_add_on_makes_it_one() {
        let folder = tempfile::tempdir().unwrap();
        let version = folder.path().join("rusty-rdc").join("1.0.0");
        std::fs::create_dir_all(&version).unwrap();
        let program = version.join("rusty-rdc.exe");
        assert_eq!(folder_of_add_ons(&program), None);
        std::fs::write(folder.path().join("rusty-rdc/installed.json"), "{}").unwrap();
        assert_eq!(folder_of_add_ons(&program).as_deref(), Some(folder.path()));
        assert_eq!(folder_of_add_ons(Path::new("rusty-rdc.exe")), None);
        assert!(!is_running());
    }
}
