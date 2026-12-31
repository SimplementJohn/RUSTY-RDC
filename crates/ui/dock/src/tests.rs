// Not everything: GPUI has a `test` macro of its own.
use std::{cell::RefCell, rc::Rc};

use gpui_kit::{Entity, Modifiers, MouseButton, Pixels, Point, TestAppContext, VisualTestContext, point, px, size};
use ui_kit::tile::Face;
use win::monitors::Monitor;

use crate::{
    Dock, DockEvent, Item, Place, Server,
    geometry::{BUTTON, DOCK, WINDOW},
    motion::Motion,
    panel::Menu,
    panel::Panel,
};

type Events = Rc<RefCell<Vec<String>>>;

fn item(id: u64) -> Item {
    Item {
        id,
        name: format!("Server {id}").into(),
        address: format!("srv-{id}.example").into(),
        face: Face::default(),
        open: true,
        connected: true,
        ssh: false,
        split: None,
    }
}

/// Pinned at the left of a made-up screen, with the sessions 1 to 3.
fn open(cx: &mut TestAppContext) -> (Entity<Dock>, Events, &mut VisualTestContext) {
    ui_kit::i18n::set_french(false);
    cx.update(gpui_kit::init);
    let monitor = Monitor {
        left: 0,
        top: 0,
        width: 1920,
        height: 1080,
        primary: true,
        scale: 100,
    };
    let place = Place {
        pinned: true,
        ..Place::default()
    };
    let (dock, cx) = cx.add_window_view(|_, cx| Dock::new(place, monitor, Rc::new(|_, _| None), cx));
    cx.simulate_resize(size(px(WINDOW), px(1080.)));
    let events = Events::default();
    let seen = events.clone();
    cx.update(|_, cx| {
        cx.subscribe(&dock, move |_, event, _| {
            seen.borrow_mut().push(match event {
                DockEvent::Activate(id) => format!("activate {id}"),
                DockEvent::Minimize(id) => format!("minimize {id}"),
                DockEvent::Close(id) => format!("close {id}"),
                DockEvent::Split(id) => format!("split {id}"),
                DockEvent::Unsplit(id) => format!("unsplit {id}"),
                DockEvent::Carry(id, on) => format!("carry {id} {on}"),
                DockEvent::Drop(id) => format!("drop {id}"),
                DockEvent::Remote(id, action) => format!("{action:?} {id}"),
                DockEvent::Reorder(ids) => format!("order {ids:?}"),
                DockEvent::Connect(id) => format!("connect {id}"),
                DockEvent::OtherComputer => "other".into(),
                DockEvent::Placed(place) => format!("place {}", place.to_text()),
                DockEvent::Separate(on) => format!("separate {on}"),
                DockEvent::Inside(on) => format!("inside {on}"),
                DockEvent::Restart => "restart".into(),
            });
        })
        .detach();
        dock.update(cx, |dock, cx| {
            // `set_visible` asks for the real screens.
            dock.visible = true;
            dock.animated = false;
            dock.out = Motion::at_rest(1.);
            dock.set_sessions((1..=3).map(item).collect(), Some(1), cx);
        });
    });
    cx.run_until_parked();
    (dock, events, cx)
}

/// The middle of a tile, or of a button below them.
fn at(dock: &Entity<Dock>, tile: Option<usize>, button: usize, cx: &mut VisualTestContext) -> Point<Pixels> {
    dock.read_with(cx, |dock, _| {
        let geometry = dock.geometry();
        let top = match tile {
            Some(index) => geometry.session_top(index) + geometry.tile() / 2.,
            None => geometry.button_top(button) + BUTTON / 2.,
        };
        point(px(geometry.dock().left + DOCK / 2.), px(geometry.dock().top + top))
    })
}

fn row(dock: &Entity<Dock>, index: usize, cx: &mut VisualTestContext) -> Point<Pixels> {
    let area = dock.read_with(cx, |dock, _| dock.panel_area().unwrap());
    point(px(area.left + 60.), px(area.top + 6. + 34. * index as f32 + 17.))
}

#[gpui_kit::test]
fn a_click_goes_to_a_session(cx: &mut TestAppContext) {
    let (dock, events, cx) = open(cx);
    let second = at(&dock, Some(1), 0, cx);
    cx.simulate_click(second, Modifiers::default());
    assert_eq!(*events.borrow(), ["activate 2"]);
}

#[gpui_kit::test]
fn a_dragged_tile_changes_the_order(cx: &mut TestAppContext) {
    let (dock, events, cx) = open(cx);
    let (first, last) = (at(&dock, Some(0), 0, cx), at(&dock, Some(2), 0, cx));
    cx.simulate_mouse_down(first, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(last, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(last, MouseButton::Left, Modifiers::default());
    assert_eq!(*events.borrow(), ["order [2, 3, 1]"]);
}

#[gpui_kit::test]
fn the_menu_acts_on_its_session(cx: &mut TestAppContext) {
    let (dock, events, cx) = open(cx);
    let third = at(&dock, Some(2), 0, cx);
    for line in [1, 2] {
        cx.simulate_mouse_down(third, MouseButton::Right, Modifiers::default());
        cx.simulate_mouse_up(third, MouseButton::Right, Modifiers::default());
        let line = row(&dock, line, cx);
        cx.simulate_click(line, Modifiers::default());
        dock.read_with(cx, |dock, _| assert!(dock.panel.is_none()));
    }
    assert_eq!(*events.borrow(), ["minimize 3", "close 3"]);
}

/// Those that can share the screen.
fn can_split(dock: &Entity<Dock>, shares: Option<u64>, cx: &mut VisualTestContext) {
    dock.update(cx, |dock, cx| {
        let items = (1..=3).map(|id| Item {
            split: Some(shares == Some(id)),
            ..item(id)
        });
        dock.set_sessions(items.collect(), Some(1), cx);
    });
    cx.run_until_parked();
}

#[gpui_kit::test]
fn the_menu_shares_the_screen_and_stops_it(cx: &mut TestAppContext) {
    let (dock, events, cx) = open(cx);
    can_split(&dock, Some(3), cx);
    for tile in [1, 2] {
        let tile = at(&dock, Some(tile), 0, cx);
        cx.simulate_mouse_down(tile, MouseButton::Right, Modifiers::default());
        cx.simulate_mouse_up(tile, MouseButton::Right, Modifiers::default());
        let line = row(&dock, 1, cx);
        cx.simulate_click(line, Modifiers::default());
    }
    assert_eq!(*events.borrow(), ["split 2", "unsplit 3"]);
}

#[gpui_kit::test]
fn a_tile_dragged_out_of_the_dock_goes_to_the_sessions(cx: &mut TestAppContext) {
    let (dock, events, cx) = open(cx);
    can_split(&dock, None, cx);
    let first = at(&dock, Some(0), 0, cx);
    let away = point(px(300.), px(700.));
    cx.simulate_mouse_down(first, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(away, MouseButton::Left, Modifiers::default());
    // Back over the dock, it only changes the order.
    cx.simulate_mouse_move(first, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(away, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(away, MouseButton::Left, Modifiers::default());
    assert_eq!(
        *events.borrow(),
        ["carry 1 true", "carry 1 false", "carry 1 true", "drop 1"]
    );
}

#[gpui_kit::test]
fn the_buttons_open_servers_and_pin(cx: &mut TestAppContext) {
    let (dock, events, cx) = open(cx);
    dock.update(cx, |dock, cx| {
        let server = Server {
            id: "a".into(),
            name: "Files".into(),
            face: Face::default(),
        };
        dock.set_servers(vec![server], cx);
        dock.set_update(Some("9.9.9".into()), cx);
    });
    cx.run_until_parked();
    for line in [0, 1] {
        let add = at(&dock, None, 0, cx);
        cx.simulate_click(add, Modifiers::default());
        let line = row(&dock, line, cx);
        cx.simulate_click(line, Modifiers::default());
    }
    for button in [1, 2, 3, 3, 4] {
        let button = at(&dock, None, button, cx);
        cx.simulate_click(button, Modifiers::default());
    }
    assert_eq!(
        *events.borrow(),
        [
            "connect a",
            "other",
            "place left 0.500 hidden",
            "inside false",
            "separate true",
            "separate false",
            "restart"
        ]
    );
}

#[gpui_kit::test]
fn it_goes_into_a_window_and_fits_a_low_one(cx: &mut TestAppContext) {
    let (dock, _, cx) = open(cx);
    let window = Monitor {
        left: 300,
        top: 200,
        width: 640,
        height: 120,
        primary: false,
        scale: 150,
    };
    dock.update(cx, |dock, cx| {
        dock.set_over(Some((1, window)), cx);
        assert_eq!(dock.monitor, window);
        let geometry = dock.geometry();
        let area = geometry.dock();
        assert!(area.top >= 0. && area.top + area.height <= geometry.height, "{area:?}");
        assert!(dock.height() > 120, "all of it can be reached");
    });
}

#[gpui_kit::test]
fn a_closed_session_takes_its_panel_away(cx: &mut TestAppContext) {
    let (dock, _, cx) = open(cx);
    dock.update(cx, |dock, cx| {
        dock.set_panel(
            Some(Panel::Menu {
                id: 2,
                menu: Menu::Windows,
                split: None,
            }),
            cx,
        );
        dock.set_sessions(vec![item(1)], Some(1), cx);
        assert!(dock.panel.is_none());
    });
}

#[gpui_kit::test]
fn the_menu_of_a_session_reaches_its_computer(cx: &mut TestAppContext) {
    let (dock, events, cx) = open(cx);
    let shell = Menu::Shell { connected: true };
    for (line, menu) in [
        (5, Menu::Windows),
        (8, Menu::Windows),
        (3, shell),
        (4, shell),
        (8, shell),
        (9, shell),
    ] {
        dock.update(cx, |dock, cx| {
            dock.set_panel(
                Some(Panel::Menu {
                    id: 1,
                    menu,
                    split: None,
                }),
                cx,
            );
        });
        cx.run_until_parked();
        let line = row(&dock, line, cx);
        cx.simulate_click(line, Modifiers::default());
    }
    assert_eq!(
        *events.borrow(),
        [
            "Lock 1",
            "ShutDown 1",
            "Reconnect 1",
            "Files 1",
            "Update 1",
            "Restart 1"
        ]
    );
}

#[gpui_kit::test]
fn the_wave_moves_in_every_style(cx: &mut TestAppContext) {
    use gpui_kit::AppContext as _;
    use ui_kit::theme::{Appearance, Style, set_appearance};
    for style in [Style::Rewind, Style::Original, Style::Rusty] {
        set_appearance(Appearance {
            style,
            ..Appearance::DEFAULT
        });
        let monitor = Monitor {
            left: 0,
            top: 0,
            width: 1920,
            height: 1080,
            primary: true,
            scale: 100,
        };
        let dock = cx.new(|cx| Dock::new(Place::default(), monitor, Rc::new(|_, _| None), cx));
        dock.update(cx, |dock, cx| {
            (dock.visible, dock.animated) = (true, true);
            dock.start_ripple(cx);
            assert!(dock.ripple.is_some(), "{style:?}");
            // The user works elsewhere: it must not draw all the time.
            dock.set_lies_on(Some(1), cx);
            dock.start_ripple(cx);
            assert!(dock.ripple.is_none(), "{style:?}");
            dock.set_lies_on(None, cx);
            dock.start_ripple(cx);
            assert!(dock.ripple.is_some(), "{style:?}");
        });
    }
}
