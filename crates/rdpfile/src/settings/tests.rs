use super::*;
use crate::Document;

fn read(text: &str) -> Settings {
    Settings::from_document(&Document::parse(text).unwrap())
}

fn round_trip(change: impl FnOnce(&mut Settings)) {
    let mut settings = Settings::default();
    change(&mut settings);
    // Over a file that says something else, so that a key left out is noticed.
    let opposite = include_str!("opposite.txt");
    for base in ["", opposite] {
        let mut document = Document::parse(base).unwrap();
        settings.apply_to(&mut document);
        let saved = Document::from_bytes(&document.to_bytes()).unwrap();
        assert_eq!(Settings::from_document(&saved), settings, "{saved:?}");
    }
}

#[test]
fn an_empty_file_gives_the_defaults() {
    assert_eq!(read(""), Settings::default());
    round_trip(|_| ());
}

#[test]
fn every_flag_round_trips() {
    let flags: [fn(&mut Settings) -> &mut bool; 19] = [
        |it| &mut it.always_ask_credentials,
        |it| &mut it.all_monitors,
        |it| &mut it.connection_bar,
        |it| &mut it.printers,
        |it| &mut it.clipboard,
        |it| &mut it.smart_cards,
        |it| &mut it.webauthn,
        |it| &mut it.ports,
        |it| &mut it.bitmap_cache,
        |it| &mut it.reconnect,
        |it| &mut it.web_account,
        |it| &mut it.gateway.share_credentials,
        |it| &mut it.experience.wallpaper,
        |it| &mut it.experience.font_smoothing,
        |it| &mut it.experience.desktop_composition,
        |it| &mut it.experience.window_drag,
        |it| &mut it.experience.menu_animations,
        |it| &mut it.experience.themes,
        |it| &mut it.drives.dynamic,
    ];
    for flag in flags {
        for value in [false, true] {
            round_trip(|settings| *flag(settings) = value);
        }
    }
}

#[test]
fn every_choice_round_trips() {
    use ConnectionSpeed::*;
    for depth in [
        ColorDepth::High15,
        ColorDepth::High16,
        ColorDepth::True24,
        ColorDepth::Highest32,
    ] {
        round_trip(|settings| settings.color_depth = depth);
    }
    for playback in [
        AudioPlayback::ThisComputer,
        AudioPlayback::RemoteComputer,
        AudioPlayback::Never,
    ] {
        round_trip(|settings| settings.audio_playback = playback);
    }
    for capture in [AudioCapture::Never, AudioCapture::ThisComputer] {
        round_trip(|settings| settings.audio_capture = capture);
    }
    for quality in [AudioQuality::Dynamic, AudioQuality::Medium, AudioQuality::High] {
        round_trip(|settings| settings.audio_quality = quality);
    }
    for keyboard in [
        KeyboardHook::ThisComputer,
        KeyboardHook::RemoteComputer,
        KeyboardHook::FullScreenOnly,
    ] {
        round_trip(|settings| settings.keyboard = keyboard);
    }
    for speed in [Modem, LowBroadband, Satellite, HighBroadband, Wan, Lan, AutoDetect] {
        round_trip(|settings| {
            settings.speed = speed;
            settings.experience = speed.preset();
        });
    }
    for authentication in [
        Authentication::ConnectWithoutWarning,
        Authentication::DoNotConnect,
        Authentication::Warn,
    ] {
        round_trip(|settings| settings.authentication = authentication);
    }
    for usage in [
        GatewayUsage::Automatic,
        GatewayUsage::Use { bypass_local: false },
        GatewayUsage::Use { bypass_local: true },
        GatewayUsage::Never,
    ] {
        round_trip(|settings| settings.gateway.usage = usage);
    }
    for logon in [
        GatewayLogon::AskPassword,
        GatewayLogon::SmartCard,
        GatewayLogon::SelectLater,
    ] {
        round_trip(|settings| settings.gateway.logon = logon);
    }
}

#[test]
fn texts_sizes_and_drives_round_trip() {
    round_trip(|settings| {
        settings.address = "srv.example:3390".into();
        settings.username = r"CONTOSO\alice".into();
        settings.gateway.host = "gw.example".into();
    });
    for (width, height) in [(200, 200), (1920, 1080), (8192, 8192)] {
        round_trip(|settings| settings.display = DisplaySize::Fixed { width, height });
    }
    round_trip(|settings| settings.drives.letters = vec!['C', 'Z']);
    round_trip(|settings| settings.drives.letters = vec!['~']);
    round_trip(|settings| settings.drives.all = true);
}

#[test]
fn file_values_mean_what_microsoft_documents() {
    let settings = read(
        "screen mode id:i:1\ndesktopwidth:i:1280\ndesktopheight:i:720\nsession bpp:i:16\naudiomode:i:1\n\
         audiocapturemode:i:1\naudioqualitymode:i:2\nkeyboardhook:i:1\nauthentication level:i:1\n\
         disable wallpaper:i:1\nallow font smoothing:i:1\ngatewaycredentialssource:i:4",
    );
    assert_eq!(
        settings.display,
        DisplaySize::Fixed {
            width: 1280,
            height: 720
        }
    );
    assert_eq!(settings.color_depth, ColorDepth::High16);
    assert_eq!(settings.audio_playback, AudioPlayback::RemoteComputer);
    assert_eq!(settings.audio_capture, AudioCapture::ThisComputer);
    assert_eq!(settings.audio_quality, AudioQuality::High);
    assert_eq!(settings.keyboard, KeyboardHook::RemoteComputer);
    assert_eq!(settings.authentication, Authentication::DoNotConnect);
    assert!(!settings.experience.wallpaper && settings.experience.font_smoothing);
    assert_eq!(settings.gateway.logon, GatewayLogon::SelectLater);
}

#[test]
fn invalid_values_take_the_default() {
    let settings = read(
        "session bpp:i:7\naudiomode:i:-1\nkeyboardhook:s:1\nauthentication level:i:3\nconnection type:i:99\n\
         gatewayusagemethod:i:9\nprompt for credentials:i:yes\nfull address:i:1\ndrivestoredirect:i:1",
    );
    assert_eq!(settings, Settings::default());
    for size in ["-1", "0", "199", "8193", "65536", "9223372036854775807"] {
        let settings = read(&format!(
            "screen mode id:i:1\ndesktopwidth:i:{size}\ndesktopheight:i:{size}"
        ));
        assert_eq!(
            settings.display,
            DisplaySize::Fixed {
                width: 1024,
                height: 768
            }
        );
    }
}

#[test]
fn speed_follows_detection_first() {
    assert_eq!(read("connection type:i:6").speed, ConnectionSpeed::Lan);
    assert_eq!(
        read("connection type:i:6\nnetworkautodetect:i:0").speed,
        ConnectionSpeed::Lan
    );
    assert_eq!(
        read("connection type:i:6\nnetworkautodetect:i:1").speed,
        ConnectionSpeed::AutoDetect
    );
    assert_eq!(read("connection type:i:7").speed, ConnectionSpeed::AutoDetect);
    // Without the visual keys, the file means what mstsc ticks for that speed.
    assert_eq!(read("connection type:i:1").experience, ConnectionSpeed::Modem.preset());
}

#[test]
fn gateway_methods() {
    let usage = |method, profile| {
        read(&format!(
            "gatewayusagemethod:i:{method}\ngatewayprofileusagemethod:i:{profile}"
        ))
        .gateway
        .usage
    };
    assert_eq!(usage(0, 1), GatewayUsage::Never);
    assert_eq!(usage(1, 1), GatewayUsage::Use { bypass_local: false });
    assert_eq!(usage(2, 1), GatewayUsage::Use { bypass_local: true });
    assert_eq!(usage(3, 1), GatewayUsage::Automatic);
    assert_eq!(usage(4, 1), GatewayUsage::Never);
    for method in 0..=4 {
        assert_eq!(usage(method, 0), GatewayUsage::Automatic);
    }
}

#[test]
fn drive_forms() {
    let drives = |value: &str| read(&format!("drivestoredirect:s:{value}")).drives;
    let some = |letters: &str, dynamic| Drives {
        all: false,
        dynamic,
        letters: letters.chars().collect(),
    };
    assert_eq!(drives(r"C:\;D:\;DynamicDrives;"), some("CD", true));
    assert_eq!(drives("c:;D;c"), some("CD", false));
    assert_eq!(drives("System (C:);Data (old) (E:);"), some("CE", false));
    assert_eq!(drives(r"No letter;;(;();:\;\\srv.example\share;é:"), some("", false));
    assert!(drives("*").all);
}

#[test]
fn unchanged_settings_keep_the_spelling_of_the_file() {
    let text = "drivestoredirect:s:Data (E:);Unknown volume;\r\ngatewayusagemethod:i:4\r\n\
                gatewayprofileusagemethod:i:1\r\nbandwidthautodetect:i:0\r\nconnection type:i:6\r\n";
    let mut document = Document::parse(text).unwrap();
    Settings::from_document(&document).apply_to(&mut document);
    assert!(document.to_text().starts_with(text), "{document:?}");
}

#[test]
fn the_domain_belongs_to_the_account_of_the_file() {
    let mut document = Document::parse("username:s:alice\ndomain:s:CONTOSO").unwrap();
    let mut settings = Settings::from_document(&document);
    assert_eq!(settings.username, r"CONTOSO\alice");
    settings.username = "bob".into();
    settings.apply_to(&mut document);
    assert_eq!(Settings::from_document(&document).username, "bob");
    assert_eq!(read("username:s:a@b.example\ndomain:s:X").username, "a@b.example");
}
