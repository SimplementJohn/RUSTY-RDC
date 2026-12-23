//! A file with every key mstsc writes, all values made up.

use rdpfile::*;

const FULL: &[u8] = include_bytes!("fixtures/full.rdp");

#[test]
fn the_file_reads_as_expected() {
    let settings = Settings::from_document(&Document::from_bytes(FULL).unwrap());
    let expected = Settings {
        address: "srv.example:3390".into(),
        username: r"CONTOSO\zoé".into(),
        always_ask_credentials: true,
        display: DisplaySize::Fixed {
            width: 1600,
            height: 900,
        },
        all_monitors: false,
        color_depth: ColorDepth::True24,
        connection_bar: false,
        audio_playback: AudioPlayback::Never,
        audio_capture: AudioCapture::ThisComputer,
        audio_quality: AudioQuality::High,
        keyboard: KeyboardHook::RemoteComputer,
        printers: false,
        clipboard: false,
        smart_cards: false,
        webauthn: false,
        ports: true,
        drives: Drives {
            all: false,
            dynamic: true,
            letters: vec!['C', 'E'],
        },
        speed: ConnectionSpeed::Lan,
        experience: Experience {
            menu_animations: false,
            ..ConnectionSpeed::Lan.preset()
        },
        bitmap_cache: false,
        reconnect: false,
        authentication: Authentication::DoNotConnect,
        gateway: Gateway {
            usage: GatewayUsage::Use { bypass_local: true },
            host: "gw.example".into(),
            logon: GatewayLogon::SelectLater,
            share_credentials: false,
        },
        web_account: true,
    };
    assert_eq!(settings, expected);
}

#[test]
fn saving_it_unchanged_gives_the_same_bytes() {
    let mut document = Document::from_bytes(FULL).unwrap();
    assert!(document.to_bytes() == FULL);
    Settings::from_document(&document).apply_to(&mut document);
    assert!(document.to_bytes() == FULL, "{}", document.to_text());
}

#[test]
fn a_change_touches_its_own_key_only() {
    let mut document = Document::from_bytes(FULL).unwrap();
    let mut settings = Settings::from_document(&document);
    settings.clipboard = true;
    settings.apply_to(&mut document);
    let before = Document::from_bytes(FULL).unwrap().to_text();
    assert_eq!(
        document.to_text(),
        before.replace("redirectclipboard:i:0", "redirectclipboard:i:1")
    );
}
