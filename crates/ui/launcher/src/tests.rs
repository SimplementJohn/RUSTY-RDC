use std::{cell::RefCell, rc::Rc};

use gpui_kit::{Entity, Focusable, Modifiers, SharedString, TestAppContext, VisualTestContext, point, px};
use rdpfile::{ConnectionSpeed, DisplaySize, Settings};

use super::{Environment, Launcher, LauncherEvent, Tab};

fn environment(has_saved_sign_in: bool) -> Environment {
    Environment {
        recent: vec!["srv-a.example".into(), "srv-b.example".into()],
        has_saved_sign_in,
        sizes: vec![(640, 480), (800, 600)],
    }
}

fn open(saved: bool, cx: &mut TestAppContext) -> (Entity<Launcher>, &mut VisualTestContext) {
    ui_kit::i18n::set_french(true);
    let settings = Settings {
        address: "srv-a.example".into(),
        username: "DEMO\\alice".into(),
        ..Settings::default()
    };
    cx.add_window_view(|window, cx| Launcher::new(settings, environment(saved), window, cx))
}

/// Names of the events, in order.
fn record(launcher: &Entity<Launcher>, cx: &mut VisualTestContext) -> Rc<RefCell<Vec<String>>> {
    let events = Rc::new(RefCell::new(Vec::new()));
    let log = events.clone();
    cx.update(|_, cx| {
        cx.subscribe(launcher, move |_, event, _| {
            log.borrow_mut().push(match event {
                LauncherEvent::Connect => "connect".into(),
                LauncherEvent::AddressChanged(address) => format!("address {address}"),
                LauncherEvent::EditSignIn => "edit".into(),
                LauncherEvent::DeleteSignIn => "delete".into(),
                LauncherEvent::SaveAs => "save as".into(),
                _ => "other".into(),
            });
        })
        .detach();
    });
    events
}

fn show(launcher: &Entity<Launcher>, tab: Tab, cx: &mut VisualTestContext) {
    launcher.update_in(cx, |launcher, window, cx| launcher.show_options(Some(tab), window, cx));
    cx.run_until_parked();
}

#[gpui_kit::test]
fn typing_an_address_then_enter_connects(cx: &mut TestAppContext) {
    let (launcher, cx) = open(false, cx);
    let events = record(&launcher, cx);
    cx.simulate_keystrokes("ctrl-a");
    cx.simulate_input("x");
    cx.simulate_keystrokes("enter");
    assert_eq!(*events.borrow(), ["address x", "connect"]);
    launcher.read_with(cx, |launcher, _| assert_eq!(launcher.settings().address, "x"));
}

#[gpui_kit::test]
fn enter_picks_from_the_open_history_before_it_connects(cx: &mut TestAppContext) {
    let (launcher, cx) = open(false, cx);
    let events = record(&launcher, cx);
    cx.simulate_keystrokes("f4 down enter");
    assert_eq!(*events.borrow(), ["address srv-b.example"]);
    cx.simulate_keystrokes("enter");
    assert_eq!(events.borrow().last().unwrap(), "connect");
}

#[gpui_kit::test]
fn access_keys_reach_the_options(cx: &mut TestAppContext) {
    let (launcher, cx) = open(true, cx);
    let events = record(&launcher, cx);
    cx.simulate_keystrokes("alt-o");
    launcher.read_with(cx, |launcher, _| assert_eq!(launcher.tab, Some(Tab::General)));
    cx.simulate_keystrokes("alt-r alt-t");
    assert_eq!(*events.borrow(), ["save as"]);
    launcher.read_with(cx, |launcher, _| assert!(launcher.settings().always_ask_credentials));
    cx.simulate_keystrokes("ctrl-tab");
    launcher.read_with(cx, |launcher, _| assert_eq!(launcher.tab, Some(Tab::Display)));
    cx.simulate_keystrokes("ctrl-shift-tab ctrl-shift-tab");
    launcher.read_with(cx, |launcher, _| assert_eq!(launcher.tab, Some(Tab::Advanced)));
}

#[gpui_kit::test]
fn user_name_is_editable_only_without_a_saved_sign_in(cx: &mut TestAppContext) {
    let (launcher, cx) = open(true, cx);
    show(&launcher, Tab::General, cx);
    launcher.read_with(cx, |launcher, cx| assert!(!launcher.username.read(cx).is_enabled()));
    launcher.update(cx, |launcher, cx| launcher.set_environment(environment(false), cx));
    launcher.read_with(cx, |launcher, cx| assert!(launcher.username.read(cx).is_enabled()));
    let username = launcher.read_with(cx, |launcher, _| launcher.username.clone());
    cx.update(|window, cx| username.focus_handle(cx).focus(window, cx));
    cx.simulate_keystrokes("ctrl-a");
    cx.simulate_input("bob");
    launcher.read_with(cx, |launcher, _| assert_eq!(launcher.settings().username, "bob"));
}

#[gpui_kit::test]
fn choosing_a_speed_presets_the_features(cx: &mut TestAppContext) {
    let (launcher, cx) = open(false, cx);
    show(&launcher, Tab::Experience, cx);
    // The list, then one step up from automatic detection, to LAN, WAN and high-speed broadband.
    cx.simulate_keystrokes("alt-q up up up");
    launcher.read_with(cx, |launcher, _| {
        assert_eq!(launcher.settings().speed, ConnectionSpeed::HighBroadband);
        assert_eq!(launcher.settings().experience, ConnectionSpeed::HighBroadband.preset());
    });
    // Now a check box.
    cx.simulate_keystrokes("alt-p");
    launcher.read_with(cx, |launcher, _| assert!(launcher.settings().experience.font_smoothing));
}

#[gpui_kit::test]
fn slider_steps_through_the_sizes_then_full_screen(cx: &mut TestAppContext) {
    let (launcher, cx) = open(false, cx);
    show(&launcher, Tab::Display, cx);
    cx.simulate_keystrokes("alt-t left");
    launcher.read_with(cx, |launcher, _| {
        assert_eq!(
            launcher.settings().display,
            DisplaySize::Fixed {
                width: 800,
                height: 600
            }
        );
    });
    cx.simulate_keystrokes("end");
    launcher.read_with(cx, |launcher, _| {
        assert_eq!(launcher.settings().display, DisplaySize::FullScreen)
    });
    // With all monitors the slider is off.
    cx.simulate_keystrokes("alt-u alt-t home");
    launcher.read_with(cx, |launcher, _| {
        assert!(launcher.settings().all_monitors);
        assert_eq!(launcher.settings().display, DisplaySize::FullScreen);
    });
}

#[gpui_kit::test]
fn a_busy_launcher_does_not_connect_again(cx: &mut TestAppContext) {
    let (launcher, cx) = open(false, cx);
    let events = record(&launcher, cx);
    launcher.update(cx, |launcher, cx| launcher.set_busy(true, cx));
    cx.simulate_keystrokes("enter alt-c");
    cx.simulate_input("x");
    assert!(events.borrow().is_empty());
}

#[gpui_kit::test]
fn links_ask_to_edit_or_delete_the_sign_in(cx: &mut TestAppContext) {
    let (launcher, cx) = open(true, cx);
    let events = record(&launcher, cx);
    let deleted: SharedString = "delete".into();
    // "supprimer", on the third line of the hint.
    cx.simulate_click(point(px(60.), px(171.)), Modifiers::default());
    assert_eq!(events.borrow().last().map(String::as_str), Some(deleted.as_ref()));
}
