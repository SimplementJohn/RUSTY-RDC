//! The settings and the keys mstsc stores them under.
//!
//! Values are those of Microsoft's "Supported RDP properties" page and of the `IMsRdpClient*` interfaces.

use super::{
    AudioCapture, AudioPlayback, AudioQuality, Authentication, ColorDepth, ConnectionSpeed, DisplaySize, Drives,
    Experience, Gateway, GatewayLogon, GatewayUsage, KeyboardHook, Settings,
};
use crate::{Document, Value};

/// A window whose size the file does not give.
const WINDOW_SIZE: (u16, u16) = (1024, 768);

impl Settings {
    /// Missing or invalid keys take the default.
    pub fn from_document(document: &Document) -> Self {
        let default = Self::default();
        let flag = |key, default| flag(document, key).unwrap_or(default);
        let speed = speed(document).unwrap_or(default.speed);
        Self {
            address: text(document, "full address"),
            username: username(document),
            always_ask_credentials: flag("prompt for credentials", default.always_ask_credentials),

            display: match document.int("screen mode id") {
                Some(1) => DisplaySize::Fixed {
                    width: length(document, "desktopwidth").unwrap_or(WINDOW_SIZE.0),
                    height: length(document, "desktopheight").unwrap_or(WINDOW_SIZE.1),
                },
                _ => default.display,
            },
            all_monitors: flag("use multimon", default.all_monitors),
            color_depth: {
                use ColorDepth::*;
                choice(document, "session bpp", [High15, High16, True24, Highest32], |it| {
                    it as i64
                })
                .unwrap_or(default.color_depth)
            },
            connection_bar: flag("displayconnectionbar", default.connection_bar),

            audio_playback: {
                use AudioPlayback::*;
                choice(document, "audiomode", [ThisComputer, RemoteComputer, Never], |it| {
                    it as i64
                })
                .unwrap_or(default.audio_playback)
            },
            audio_capture: {
                use AudioCapture::*;
                choice(document, "audiocapturemode", [Never, ThisComputer], |it| it as i64)
                    .unwrap_or(default.audio_capture)
            },
            audio_quality: {
                use AudioQuality::*;
                choice(document, "audioqualitymode", [Dynamic, Medium, High], |it| it as i64)
                    .unwrap_or(default.audio_quality)
            },
            keyboard: {
                use KeyboardHook::*;
                let all = [ThisComputer, RemoteComputer, FullScreenOnly];
                choice(document, "keyboardhook", all, |it| it as i64).unwrap_or(default.keyboard)
            },
            printers: flag("redirectprinters", default.printers),
            clipboard: flag("redirectclipboard", default.clipboard),
            smart_cards: flag("redirectsmartcards", default.smart_cards),
            webauthn: flag("redirectwebauthn", default.webauthn),
            ports: flag("redirectcomports", default.ports),
            drives: drives(document.str("drivestoredirect").unwrap_or_default()),

            speed,
            experience: experience(document, speed.preset()),
            bitmap_cache: flag("bitmapcachepersistenable", default.bitmap_cache),
            reconnect: flag("autoreconnection enabled", default.reconnect),

            authentication: {
                use Authentication::*;
                let all = [ConnectWithoutWarning, DoNotConnect, Warn];
                choice(document, "authentication level", all, |it| it as i64).unwrap_or(default.authentication)
            },
            gateway: Gateway {
                usage: gateway_usage(document),
                host: text(document, "gatewayhostname"),
                logon: {
                    use GatewayLogon::*;
                    let all = [AskPassword, SmartCard, SelectLater];
                    choice(document, "gatewaycredentialssource", all, |it| it as i64).unwrap_or(default.gateway.logon)
                },
                share_credentials: flag("promptcredentialonce", default.gateway.share_credentials),
            },
            web_account: flag("enablerdsaadauth", default.web_account),
        }
    }

    /// Writes every setting into `document`, leaving the keys this type does not know.
    pub fn apply_to(&self, document: &mut Document) {
        match self.display {
            // The size stays for the day the user goes back to a window.
            DisplaySize::FullScreen => set(document, "screen mode id", 2),
            DisplaySize::Fixed { width, height } => {
                set(document, "screen mode id", 1);
                set(document, "desktopwidth", width);
                set(document, "desktopheight", height);
            }
        }
        set(document, "use multimon", self.all_monitors);
        set(document, "session bpp", self.color_depth as i64);
        set(document, "displayconnectionbar", self.connection_bar);
        set(document, "keyboardhook", self.keyboard as i64);
        set(document, "audiomode", self.audio_playback as i64);
        set(document, "audiocapturemode", self.audio_capture as i64);
        set(document, "audioqualitymode", self.audio_quality as i64);

        let automatic = self.speed == ConnectionSpeed::AutoDetect;
        set(document, "connection type", self.speed as i64);
        set(document, "networkautodetect", automatic);
        if automatic || document.int("bandwidthautodetect").is_none() {
            set(document, "bandwidthautodetect", true);
        }
        set(document, "disable wallpaper", !self.experience.wallpaper);
        set(document, "allow font smoothing", self.experience.font_smoothing);
        set(
            document,
            "allow desktop composition",
            self.experience.desktop_composition,
        );
        set(document, "disable full window drag", !self.experience.window_drag);
        set(document, "disable menu anims", !self.experience.menu_animations);
        set(document, "disable themes", !self.experience.themes);
        set(document, "bitmapcachepersistenable", self.bitmap_cache);
        set(document, "autoreconnection enabled", self.reconnect);

        set_text(document, "full address", &self.address);
        if self.username.trim().is_empty() {
            document.remove("username");
        } else {
            set_text(document, "username", &self.username);
            // It is part of `username` since it was read, and must not come back to another account.
            document.remove("domain");
        }
        set(document, "prompt for credentials", self.always_ask_credentials);
        set(document, "authentication level", self.authentication as i64);
        set(document, "enablerdsaadauth", self.web_account);

        set(document, "redirectprinters", self.printers);
        set(document, "redirectclipboard", self.clipboard);
        set(document, "redirectsmartcards", self.smart_cards);
        set(document, "redirectwebauthn", self.webauthn);
        set(document, "redirectcomports", self.ports);
        // An unchanged value stays as it is: it may name drives in a form this type cannot hold.
        if document.str("drivestoredirect").map(drives).as_ref() != Some(&self.drives) {
            set_text(document, "drivestoredirect", &drives_text(&self.drives));
        }

        self.gateway.apply_to(document);
    }
}

impl Gateway {
    fn apply_to(&self, document: &mut Document) {
        set_text(document, "gatewayhostname", &self.host);
        // "Never" and "automatic" have several spellings: an unchanged one stays.
        if document.int("gatewayusagemethod").is_none() || gateway_usage(document) != self.usage {
            let (method, explicit) = match self.usage {
                GatewayUsage::Automatic => (4, false),
                GatewayUsage::Use { bypass_local: false } => (1, true),
                GatewayUsage::Use { bypass_local: true } => (2, true),
                GatewayUsage::Never => (0, true),
            };
            set(document, "gatewayusagemethod", method);
            set(document, "gatewayprofileusagemethod", explicit);
        }
        set(document, "gatewaycredentialssource", self.logon as i64);
        set(document, "promptcredentialonce", self.share_credentials);
    }
}

fn set(document: &mut Document, key: &str, value: impl Into<i64>) {
    document.set(key, Value::Int(value.into()));
}

fn set_text(document: &mut Document, key: &str, value: &str) {
    document.set(key, Value::Str(value.trim().to_owned()));
}

fn text(document: &Document, key: &str) -> String {
    document.str(key).unwrap_or_default().trim().to_owned()
}

fn flag(document: &Document, key: &str) -> Option<bool> {
    document.int(key).map(|value| value != 0)
}

/// The variant whose number the file holds.
fn choice<T: Copy, const N: usize>(document: &Document, key: &str, all: [T; N], number: fn(T) -> i64) -> Option<T> {
    let value = document.int(key)?;
    all.into_iter().find(|&it| number(it) == value)
}

/// The limits Microsoft documents for `desktopwidth` and `desktopheight`.
fn length(document: &Document, key: &str) -> Option<u16> {
    let pixels = u16::try_from(document.int(key)?).ok()?;
    (200..=8192).contains(&pixels).then_some(pixels)
}

/// With the domain the file may hold apart, as `DOMAIN\user`.
fn username(document: &Document) -> String {
    let (user, domain) = (text(document, "username"), text(document, "domain"));
    if user.is_empty() || domain.is_empty() || user.contains(['\\', '@']) {
        user
    } else {
        format!(r"{domain}\{user}")
    }
}

fn speed(document: &Document) -> Option<ConnectionSpeed> {
    use ConnectionSpeed::*;
    // Files older than Windows 8 have a speed and no `networkautodetect`.
    if flag(document, "networkautodetect") == Some(true) {
        return Some(AutoDetect);
    }
    let all = [Modem, LowBroadband, Satellite, HighBroadband, Wan, Lan, AutoDetect];
    choice(document, "connection type", all, |it| it as i64)
}

fn experience(document: &Document, preset: Experience) -> Experience {
    let allowed = |key, default| flag(document, key).unwrap_or(default);
    let not_disabled = |key, default| flag(document, key).map_or(default, |disabled| !disabled);
    Experience {
        wallpaper: not_disabled("disable wallpaper", preset.wallpaper),
        font_smoothing: allowed("allow font smoothing", preset.font_smoothing),
        desktop_composition: allowed("allow desktop composition", preset.desktop_composition),
        window_drag: not_disabled("disable full window drag", preset.window_drag),
        menu_animations: not_disabled("disable menu anims", preset.menu_animations),
        themes: not_disabled("disable themes", preset.themes),
    }
}

/// `gatewayprofileusagemethod:i:0` means "the administrator's settings", whatever the other gateway keys say.
fn gateway_usage(document: &Document) -> GatewayUsage {
    if document.int("gatewayprofileusagemethod") == Some(0) {
        return GatewayUsage::Automatic;
    }
    match document.int("gatewayusagemethod") {
        Some(1) => GatewayUsage::Use { bypass_local: false },
        Some(2) => GatewayUsage::Use { bypass_local: true },
        Some(0 | 4) => GatewayUsage::Never,
        _ => GatewayUsage::Automatic,
    }
}

/// `C:\;D:\;DynamicDrives;`, `*`, or `Label (C:);`.
fn drives(value: &str) -> Drives {
    let mut drives = Drives::default();
    for entry in value.split(';').map(str::trim) {
        if entry == "*" {
            drives.all = true;
        } else if entry.eq_ignore_ascii_case("DynamicDrives") {
            drives.dynamic = true;
        } else if let Some(letter) = drive_letter(entry)
            && !drives.letters.contains(&letter)
        {
            drives.letters.push(letter);
        }
    }
    drives
}

fn drive_letter(entry: &str) -> Option<char> {
    let labelled = entry.strip_suffix(')').and_then(|entry| entry.rsplit_once('('));
    let drive = labelled.map_or(entry, |(_label, drive)| drive.trim());
    let mut letters = drive.trim_end_matches('\\').trim_end_matches(':').chars();
    // The home folder on Linux.
    let letter = letters.next().filter(|c| c.is_ascii_alphabetic() || *c == '~')?;
    letters.next().is_none().then_some(letter.to_ascii_uppercase())
}

fn drives_text(drives: &Drives) -> String {
    if drives.all {
        return "*".into();
    }
    let mut text: String = drives.letters.iter().map(|letter| format!("{letter}:\\;")).collect();
    if drives.dynamic {
        text.push_str("DynamicDrives;");
    }
    text
}
