use std::{cell::RefCell, rc::Rc};

use gpui_kit::{Entity, Focusable, Modifiers, SharedString, TestAppContext, VisualTestContext, point, px};
use rdpfile::{ConnectionSpeed, DisplaySize, Document, Server, Settings, Value};
use ui_kit::theme::dp;

use super::{Card, Environment, Launcher, LauncherEvent, Tab, UpdateState, Updates, strip::Strip};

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
                LauncherEvent::ConnectTo(address) => format!("connect to {address}"),
                LauncherEvent::ConnectServer(id) => format!("connect {id}"),
                LauncherEvent::EditServer(id) => format!("edit {id}"),
                LauncherEvent::OrderServers(ids) => format!("order {}", ids.join(" ")),
                LauncherEvent::AddServer => "add".into(),
                LauncherEvent::FavoriteServer(id) => format!("favorite {id}"),
                LauncherEvent::StartServer(id) => format!("start {id}"),
                LauncherEvent::Restart => "restart".into(),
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
    launcher.read_with(cx, |launcher, _| assert_eq!(launcher.tab, Some(Tab::Servers)));
    cx.simulate_keystrokes("ctrl-shift-tab");
    launcher.read_with(cx, |launcher, _| assert_eq!(launcher.tab, Some(Tab::GitHub)));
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
    // The place of the link depends on where the lines break.
    ui_kit::theme::set_appearance(ui_kit::theme::Appearance {
        style: ui_kit::theme::Style::Original,
        ..ui_kit::theme::appearance()
    });
    let (launcher, cx) = open(true, cx);
    let events = record(&launcher, cx);
    let deleted: SharedString = "delete".into();
    // "supprimer", on the third line of the hint.
    cx.simulate_click(point(px(60.), px(171.)), Modifiers::default());
    assert_eq!(events.borrow().last().map(String::as_str), Some(deleted.as_ref()));
}

fn card(id: &str, name: &str, address: &str) -> Card {
    let mut document = Document::default();
    document.set("full address", Value::Str(address.into()));
    Card {
        server: Server {
            id: id.into(),
            name: name.into(),
            document,
            ..Server::default()
        },
        picture: None,
    }
}

fn show_servers(launcher: &Entity<Launcher>, cx: &mut VisualTestContext) {
    let cards = vec![
        card("a", "Comptabilit\u{e9}", "srv-a.example"),
        card("b", "", "srv-b.example"),
        card("c", "Paie", "192.0.2.7"),
    ];
    launcher.update(cx, |launcher, cx| launcher.set_servers(cards, cx));
    show(launcher, Tab::Servers, cx);
}

#[gpui_kit::test]
fn searching_then_enter_connects_to_the_first_server_found(cx: &mut TestAppContext) {
    let (launcher, cx) = open(false, cx);
    let events = record(&launcher, cx);
    show_servers(&launcher, cx);
    // Nothing is highlighted yet.
    cx.simulate_keystrokes("enter");
    assert!(events.borrow().is_empty());
    cx.simulate_input("PAI");
    cx.simulate_keystrokes("enter");
    assert_eq!(*events.borrow(), ["connect c"]);
    cx.simulate_keystrokes("ctrl-a");
    cx.simulate_input("srv-new.example");
    cx.simulate_keystrokes("enter");
    assert_eq!(events.borrow()[1..], ["connect to srv-new.example"]);
}

#[gpui_kit::test]
fn a_tag_shows_its_servers_until_something_is_searched(cx: &mut TestAppContext) {
    let (launcher, cx) = open(false, cx);
    show_servers(&launcher, cx);
    let mut cards = vec![
        card("a", "A", "a.example"),
        card("b", "B", "b.example"),
        card("c", "C", "c.example"),
    ];
    cards[0].server.tags = vec!["Prod".into()];
    cards[2].server.tags = vec!["prod".into(), "Client".into()];
    cards[2].server.favorite = true;
    launcher.update(cx, |launcher, cx| launcher.set_servers(cards, cx));
    let shown = |launcher: &Launcher, search: &str| {
        let found = launcher.found(search);
        found.iter().map(|card| card.server.id.clone()).collect::<Vec<_>>()
    };
    launcher.update(cx, |launcher, _| {
        assert_eq!(launcher.tags(), ["Client", "Prod"]);
        assert_eq!(shown(launcher, ""), ["c", "a", "b"]);
        launcher.tag = Some("Prod".into());
        assert_eq!(shown(launcher, ""), ["c", "a"]);
    });
    cx.simulate_input("b.ex");
    launcher.update(cx, |launcher, cx| {
        assert_eq!(shown(launcher, "b.ex"), ["b"]);
        assert_eq!(shown(launcher, "client"), ["c"]);
        launcher.tag = Some("Prod".into());
        launcher.set_servers(vec![card("b", "B", "b.example")], cx);
        assert_eq!(launcher.tag, None);
    });
}

#[gpui_kit::test]
fn cards_work_with_the_keyboard(cx: &mut TestAppContext) {
    let (launcher, cx) = open(false, cx);
    let events = record(&launcher, cx);
    show_servers(&launcher, cx);
    cx.simulate_keystrokes("tab f2");
    assert_eq!(*events.borrow(), ["edit a"]);
    // The menu opens on its first line.
    cx.simulate_keystrokes("shift-f10 down enter");
    assert_eq!(*events.borrow(), ["edit a", "edit a"]);
    cx.simulate_keystrokes("shift-f10 escape");
    launcher.read_with(cx, |launcher, _| assert!(launcher.menu.is_none()));
    assert_eq!(events.borrow().len(), 2);
}

#[gpui_kit::test]
fn a_server_of_a_file_has_a_switch_and_no_favourite(cx: &mut TestAppContext) {
    let (launcher, cx) = open(false, cx);
    let events = record(&launcher, cx);
    show_servers(&launcher, cx);
    launcher.update(cx, |launcher, cx| launcher.set_file(Some("a.rrdp".into()), cx));
    cx.simulate_keystrokes("tab shift-f10 down down enter");
    assert_eq!(*events.borrow(), ["start a"]);
}

#[gpui_kit::test]
fn many_servers_scroll_in_their_list(cx: &mut TestAppContext) {
    let (launcher, cx) = open(false, cx);
    show_servers(&launcher, cx);
    let cards = (0..12)
        .map(|index| card(&index.to_string(), "", "srv.example"))
        .collect();
    launcher.update(cx, |launcher, cx| launcher.set_servers(cards, cx));
    // One frame to measure the list, one with its bar.
    for _ in 0..2 {
        launcher.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
    }
    let above = |cx: &mut VisualTestContext| launcher.read_with(cx, |launcher, _| -launcher.list.offset().y);
    assert_eq!(above(cx), px(0.));
    let list = launcher.read_with(cx, |launcher, _| launcher.list.bounds());
    let bar = |y| point(list.right() - px(7.), y);
    // Under the thumb: one page down.
    cx.simulate_click(bar(list.bottom() - px(24.)), Modifiers::default());
    let page = above(cx);
    assert!(page > px(40.), "{page:?}");
    let hidden = launcher.read_with(cx, |launcher, _| launcher.list.max_offset().y.abs());
    // The thumb held and pulled past the end.
    let middle = bar(list.top() + list.size.height / 2.);
    cx.simulate_mouse_down(middle, gpui_kit::MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(
        bar(list.bottom() + px(300.)),
        gpui_kit::MouseButton::Left,
        Modifiers::default(),
    );
    cx.simulate_mouse_up(middle, gpui_kit::MouseButton::Left, Modifiers::default());
    assert_eq!(above(cx), hidden);
}

#[gpui_kit::test]
fn the_menu_opened_with_the_mouse_takes_the_keys(cx: &mut TestAppContext) {
    let (launcher, cx) = open(false, cx);
    let events = record(&launcher, cx);
    show_servers(&launcher, cx);
    cx.simulate_input("srv");
    // The second card.
    let card = point(dp(280.), dp(190.));
    cx.simulate_mouse_down(card, gpui_kit::MouseButton::Right, Modifiers::default());
    cx.simulate_mouse_up(card, gpui_kit::MouseButton::Right, Modifiers::default());
    launcher.read_with(cx, |launcher, _| assert!(launcher.menu.is_some()));
    cx.simulate_keystrokes("down down enter");
    assert_eq!(*events.borrow(), ["edit b"]);
    cx.simulate_keystrokes("shift-f10 tab");
    launcher.read_with(cx, |launcher, _| assert!(launcher.menu.is_none()));
}

#[gpui_kit::test]
fn a_click_on_the_tab_leads_to_the_search(cx: &mut TestAppContext) {
    let (launcher, cx) = open(false, cx);
    show(&launcher, Tab::Display, cx);
    cx.simulate_click(point(dp(30.), dp(84.)), Modifiers::default());
    launcher.read_with(cx, |launcher, _| assert_eq!(launcher.tab, Some(Tab::Servers)));
    cx.simulate_input("x");
    launcher.read_with(cx, |launcher, cx| {
        assert_eq!(launcher.search.read(cx).text().as_ref(), "x")
    });
}

#[gpui_kit::test]
fn a_new_version_is_proposed_until_later(cx: &mut TestAppContext) {
    let (launcher, cx) = open(false, cx);
    let events = record(&launcher, cx);
    let before = launcher.read_with(cx, |launcher, _| launcher.size());
    let updates = |version: &str| Updates {
        state: UpdateState::Ready(version.to_owned().into()),
        ..Updates::default()
    };
    launcher.update(cx, |launcher, cx| launcher.set_updates(updates("9.0.0"), cx));
    cx.run_until_parked();
    launcher.read_with(cx, |launcher, _| {
        assert_eq!(launcher.strip(), Some(Strip::Ready("9.0.0".into())));
        assert!(launcher.size().height > before.height);
    });
    // The strip is as wide as the window: "Later" is at its end.
    let width = cx.update(|window, _| window.viewport_size().width);
    cx.simulate_click(point(width - px(30.), px(16.)), Modifiers::default());
    launcher.read_with(cx, |launcher, _| {
        assert_eq!(launcher.strip(), None);
        assert_eq!(launcher.size(), before);
    });
    launcher.update(cx, |launcher, cx| launcher.set_updates(updates("9.0.1"), cx));
    launcher.read_with(cx, |launcher, _| assert!(launcher.strip().is_some()));
    assert!(events.borrow().is_empty());
}
