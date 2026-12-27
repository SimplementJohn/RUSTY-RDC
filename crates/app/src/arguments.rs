//! The command line, as mstsc has it. Case does not matter, and `-` works like `/`.

use std::path::PathBuf;

use launcher::Tab;
use ui_kit::{
    i18n::Language,
    theme::{Material, Style},
};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Arguments {
    pub file: Option<PathBuf>,
    /// Shows the file in the launcher instead of connecting.
    pub edit: bool,
    pub server: Option<String>,
    pub admin: bool,
    pub public: bool,
    pub prompt: bool,
    pub restricted_admin: bool,
    pub remote_guard: bool,
    pub full_screen: bool,
    pub width: Option<u16>,
    pub height: Option<u16>,
    pub all_monitors: bool,
    pub list_monitors: bool,
    pub help: bool,
    pub language: Option<Language>,
    pub dark: Option<bool>,
    /// The theme Rusty Files names when it starts its add-on. Not an option of ours: see `add_on`.
    pub dark_at_first: Option<bool>,
    /// `/style:`, for this run only unless the user changes the look.
    pub style: Option<Style>,
    /// `/material:`, of the Rusty style, for this run as well.
    pub material: Option<Material>,
    /// Made-up data. With the tab to open on, for screenshots.
    pub demo: Option<Option<Tab>>,
    /// From the settings of Windows, for an installed program.
    pub uninstall: bool,
    /// `--demo:stats`: the panel of a session instead of the launcher.
    pub demo_stats: bool,
    /// `--demo:terminal`: the window of an SSH server.
    pub demo_terminal: bool,
    /// `--demo:update`: as if a new version were ready.
    pub demo_update: bool,
    /// `--demo:download`: as if a new version were on its way.
    pub demo_download: bool,
    /// With a file open in the Servers tab.
    pub demo_file: bool,
    /// `--demo:dock`: with made-up sessions.
    pub demo_dock: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BadArgument {
    Unknown(String),
    /// An option of mstsc that we do not have.
    Unsupported(String),
}

impl Arguments {
    pub fn parse(arguments: impl IntoIterator<Item = String>) -> Result<Self, BadArgument> {
        let mut parsed = Self::default();
        for argument in arguments {
            let Some(option) = option(&argument) else {
                if parsed.file.replace(argument.clone().into()).is_some() {
                    return Err(BadArgument::Unknown(argument));
                }
                continue;
            };
            let (name, value) = match option.split_once(':') {
                Some((name, value)) => (name, Some(value.trim()).filter(|value| !value.is_empty())),
                None => (option, None),
            };
            let unknown = || BadArgument::Unknown(argument.clone());
            let number = || value.and_then(|value| value.parse().ok()).ok_or_else(unknown);
            match (name.to_ascii_lowercase().as_str(), value) {
                ("v", Some(server)) => parsed.server = Some(server.to_owned()),
                ("w", Some(_)) => parsed.width = Some(number()?),
                ("h", Some(_)) => parsed.height = Some(number()?),
                ("lang", Some(code)) => parsed.language = Some(Language::from_code(code).ok_or_else(unknown)?),
                ("theme", Some("dark")) => parsed.dark = Some(true),
                ("theme", Some("light")) => parsed.dark = Some(false),
                ("style", Some("rewind")) => parsed.style = Some(Style::Rewind),
                ("style", Some("original")) => parsed.style = Some(Style::Original),
                // The Mica style of the versions before 0.10 is a material of this one.
                ("style", Some("rusty" | "mica")) => parsed.style = Some(Style::Rusty),
                ("material", Some(name)) => {
                    parsed.material = Some(crate::updates::material_named(name).ok_or_else(unknown)?);
                }
                ("demo", Some("stats")) => {
                    parsed.demo = Some(None);
                    parsed.demo_stats = true;
                }
                ("demo", Some("terminal")) => {
                    parsed.demo = Some(None);
                    parsed.demo_terminal = true;
                }
                ("demo", Some("update")) => {
                    parsed.demo = Some(None);
                    parsed.demo_update = true;
                }
                ("demo", Some("download")) => {
                    parsed.demo = Some(Some(Tab::GitHub));
                    parsed.demo_download = true;
                }
                ("demo", Some("file")) => {
                    parsed.demo = Some(Some(Tab::Servers));
                    parsed.demo_file = true;
                }
                ("demo", Some("dock")) => {
                    parsed.demo = Some(None);
                    parsed.demo_dock = true;
                }
                ("demo", tab) => parsed.demo = Some(tab.map(|name| tab_named(name).ok_or_else(unknown)).transpose()?),
                ("admin" | "console", None) => parsed.admin = true,
                ("public", None) => parsed.public = true,
                ("uninstall", None) => parsed.uninstall = true,
                ("prompt", None) => parsed.prompt = true,
                ("restrictedadmin", None) => parsed.restricted_admin = true,
                ("remoteguard", None) => parsed.remote_guard = true,
                ("f", None) => parsed.full_screen = true,
                ("span" | "multimon", None) => parsed.all_monitors = true,
                ("edit", None) => parsed.edit = true,
                ("l", None) => parsed.list_monitors = true,
                ("?" | "help", None) => parsed.help = true,
                ("g" | "shadow" | "control" | "noconsentprompt" | "migrate" | "o", _) => {
                    return Err(BadArgument::Unsupported(argument));
                }
                _ => return Err(unknown()),
            }
        }
        Ok(parsed)
    }
}

impl Arguments {
    /// Has windows of its own whatever else runs.
    pub(crate) fn stands_alone(&self) -> bool {
        self.demo.is_some() || self.uninstall || self.help || self.list_monitors
    }
}

/// `None` for a file name.
fn option(argument: &str) -> Option<&str> {
    // Elsewhere than in Windows, a path starts as an option of mstsc does: `/home/alice/a.rdp`, but `/v:srv.example`.
    if cfg!(not(windows)) && argument.starts_with('/') {
        let name = argument[1..].split(':').next()?;
        if name.contains(['/', '.']) {
            return None;
        }
    }
    ["--", "-", "/"].iter().find_map(|prefix| argument.strip_prefix(prefix))
}

fn tab_named(name: &str) -> Option<Tab> {
    Some(match name {
        "servers" => Tab::Servers,
        "general" => Tab::General,
        "display" => Tab::Display,
        "local" => Tab::LocalResources,
        "experience" => Tab::Experience,
        "advanced" => Tab::Advanced,
        "github" => Tab::GitHub,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(line: &str) -> Result<Arguments, BadArgument> {
        Arguments::parse(line.split_whitespace().map(str::to_owned))
    }

    #[test]
    fn mstsc_lines_are_understood() {
        let parsed = parse("/v:srv.example:3390 /W:1280 /h:720 /Admin -prompt --lang:en").unwrap();
        assert_eq!(parsed.server.as_deref(), Some("srv.example:3390"));
        assert_eq!((parsed.width, parsed.height), (Some(1280), Some(720)));
        assert!(parsed.admin && parsed.prompt && !parsed.full_screen);
        assert_eq!(parsed.language, Some(Language::English));

        let parsed = parse("/edit office.rdp").unwrap();
        assert!(parsed.edit);
        assert_eq!(parsed.file, Some("office.rdp".into()));
        assert!(parse("office.rdp /span").unwrap().all_monitors);
        assert_eq!(parse("/material:glass").unwrap().material, Some(Material::Glass));
    }

    #[cfg(not(windows))]
    #[test]
    fn a_path_is_not_an_option() {
        for path in ["/home/alice/a.rdp", "/a.rrdp", "/home/alice/a:b.rdp"] {
            assert_eq!(parse(path).unwrap().file, Some(path.into()));
        }
        assert_eq!(
            parse("/v:srv.example/a").unwrap().server.as_deref(),
            Some("srv.example/a")
        );
    }

    #[test]
    fn a_wrong_line_says_what_is_wrong() {
        for line in [
            "/v",
            "/v:",
            "/w:wide",
            "/h:70000",
            "/f:1",
            "/lang:xx",
            "a.rdp b.rdp",
            "/demo:other",
            "/material:jelly",
        ] {
            assert!(matches!(parse(line), Err(BadArgument::Unknown(_))), "{line}");
        }
        assert_eq!(parse("/shadow:2"), Err(BadArgument::Unsupported("/shadow:2".into())));
    }

    #[test]
    fn the_demo_can_open_on_a_tab() {
        assert_eq!(parse("--demo").unwrap().demo, Some(None));
        assert!(!parse("--demo").unwrap().demo_stats && parse("--demo:stats").unwrap().demo_stats);
        assert!(parse("--demo:terminal").unwrap().demo_terminal);
        assert!(parse("--demo:update").unwrap().demo_update);
        assert!(parse("--demo:download").unwrap().demo_download);
        assert!(parse("--demo:file").unwrap().demo_file);
        assert!(parse("--demo:dock").unwrap().demo_dock);
        assert!(parse("--demo").unwrap().stands_alone() && !parse("a.rdp /edit").unwrap().stands_alone());
        assert_eq!(parse("--demo:github").unwrap().demo, Some(Some(Tab::GitHub)));
    }
}
