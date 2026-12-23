//! Typed settings: exactly what the launcher and its dialogs show.
//!
//! The number of a variant is its value in the file.

mod keys;
#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DisplaySize {
    FullScreen,
    Fixed { width: u16, height: u16 },
}

/// `session bpp`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorDepth {
    High15 = 15,
    High16 = 16,
    True24 = 24,
    Highest32 = 32,
}

/// `audiomode`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AudioPlayback {
    ThisComputer = 0,
    RemoteComputer = 1,
    Never = 2,
}

/// `audiocapturemode`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AudioCapture {
    Never = 0,
    ThisComputer = 1,
}

/// `audioqualitymode`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AudioQuality {
    Dynamic = 0,
    Medium = 1,
    High = 2,
}

/// `keyboardhook`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyboardHook {
    ThisComputer = 0,
    RemoteComputer = 1,
    FullScreenOnly = 2,
}

/// `connection type`, with `networkautodetect` for [`ConnectionSpeed::AutoDetect`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConnectionSpeed {
    Modem = 1,
    LowBroadband = 2,
    Satellite = 3,
    HighBroadband = 4,
    Wan = 5,
    Lan = 6,
    AutoDetect = 7,
}

/// `authentication level`: what to do when the server cannot be verified.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Authentication {
    ConnectWithoutWarning = 0,
    DoNotConnect = 1,
    /// The default. 3 (nothing required) is read as this one, the safe side.
    Warn = 2,
}

/// The six visual options of the Experience tab, positive sense (`disable wallpaper:i:1` is `wallpaper: false`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Experience {
    pub wallpaper: bool,
    pub font_smoothing: bool,
    pub desktop_composition: bool,
    pub window_drag: bool,
    pub menu_animations: bool,
    pub themes: bool,
}

/// `drivestoredirect`
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Drives {
    /// `*`: every drive, present and future.
    pub all: bool,
    /// `DynamicDrives`: drives plugged in later.
    pub dynamic: bool,
    pub letters: Vec<char>,
}

/// `gatewayusagemethod` as the gateway dialog shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GatewayUsage {
    /// Detect gateway settings automatically.
    Automatic,
    /// Use the named server. `bypass_local` tries a direct connection first.
    Use {
        bypass_local: bool,
    },
    Never,
}

/// `gatewaycredentialssource`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GatewayLogon {
    AskPassword = 0,
    SmartCard = 1,
    SelectLater = 4,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Gateway {
    pub usage: GatewayUsage,
    pub host: String,
    pub logon: GatewayLogon,
    /// `promptcredentialonce`
    pub share_credentials: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    /// `full address`, possibly `host:port`.
    pub address: String,
    pub username: String,
    pub always_ask_credentials: bool,

    pub display: DisplaySize,
    pub all_monitors: bool,
    pub color_depth: ColorDepth,
    pub connection_bar: bool,

    pub audio_playback: AudioPlayback,
    pub audio_capture: AudioCapture,
    pub audio_quality: AudioQuality,
    pub keyboard: KeyboardHook,
    pub printers: bool,
    pub clipboard: bool,
    pub smart_cards: bool,
    pub webauthn: bool,
    pub ports: bool,
    pub drives: Drives,

    pub speed: ConnectionSpeed,
    pub experience: Experience,
    pub bitmap_cache: bool,
    pub reconnect: bool,

    pub authentication: Authentication,
    pub gateway: Gateway,
    /// `enablerdsaadauth`
    pub web_account: bool,
}

impl Default for Settings {
    /// The defaults of a fresh mstsc profile.
    fn default() -> Self {
        Self {
            address: String::new(),
            username: String::new(),
            always_ask_credentials: false,
            display: DisplaySize::FullScreen,
            all_monitors: false,
            color_depth: ColorDepth::Highest32,
            connection_bar: true,
            audio_playback: AudioPlayback::ThisComputer,
            audio_capture: AudioCapture::Never,
            audio_quality: AudioQuality::Dynamic,
            keyboard: KeyboardHook::FullScreenOnly,
            printers: true,
            clipboard: true,
            smart_cards: true,
            webauthn: true,
            ports: false,
            drives: Drives::default(),
            speed: ConnectionSpeed::AutoDetect,
            experience: ConnectionSpeed::AutoDetect.preset(),
            bitmap_cache: true,
            reconnect: true,
            authentication: Authentication::Warn,
            gateway: Gateway {
                usage: GatewayUsage::Automatic,
                host: String::new(),
                logon: GatewayLogon::AskPassword,
                share_credentials: true,
            },
            web_account: false,
        }
    }
}

impl ConnectionSpeed {
    /// The options mstsc ticks when this speed is chosen, from Microsoft's "Connection type" page.
    pub fn preset(self) -> Experience {
        let all = Experience {
            wallpaper: true,
            font_smoothing: true,
            desktop_composition: true,
            window_drag: true,
            menu_animations: true,
            themes: true,
        };
        let none = Experience {
            wallpaper: false,
            font_smoothing: false,
            desktop_composition: false,
            window_drag: false,
            menu_animations: false,
            themes: false,
        };
        match self {
            Self::Modem => none,
            Self::LowBroadband => Experience { themes: true, ..none },
            Self::Satellite | Self::HighBroadband => Experience {
                themes: true,
                desktop_composition: true,
                ..none
            },
            Self::Wan | Self::Lan | Self::AutoDetect => all,
        }
    }
}
