//! The dock with made-up sessions: `dock [right] [pinned] [original] [light] [en] [many]`.

use std::rc::Rc;

use dock::{Dock, DockEvent, Item, Place, Server};
use ui_kit::{
    theme::{self, Appearance, Style},
    tile::{Face, LOGOS},
};

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let has = |name: &str| arguments.iter().any(|argument| argument == name);
    ui_kit::i18n::set_french(!has("en"));
    let style = if has("original") { Style::Original } else { Style::Rusty };
    theme::set_appearance(Appearance {
        style,
        ..theme::appearance()
    });
    let place = Place::from_text(&format!(
        "{} 0.5 {}",
        if has("right") { "right" } else { "left" },
        if has("pinned") { "pinned" } else { "hidden" }
    ));
    let count = if has("many") { 24 } else { 3 };
    gpui_kit::application().run(move |cx| {
        gpui_kit::init(cx);
        theme::init(cx);
        let face = |index: usize| Face {
            color: index as u8 % theme::SERVER_COLORS,
            drawing: LOGOS[index % LOGOS.len()].into(),
            picture: None,
        };
        let items: Vec<Item> = (0..count)
            .map(|index| Item {
                id: index as u64,
                name: format!("Serveur {index}").into(),
                address: format!("srv-{index}.example").into(),
                face: face(index),
                open: index != 2,
                connected: index != 1 && index != 2,
                ssh: false,
                split: Some(false),
            })
            .collect();
        let servers = (0..6)
            .map(|index| Server {
                id: index.to_string().into(),
                name: format!("Serveur {index}").into(),
                face: face(index),
            })
            .collect();
        let Some(dock) = Dock::open(place, Rc::new(|_, _| None), cx) else {
            return cx.quit();
        };
        dock.update(cx, |dock, cx| {
            dock.set_sessions(items.clone(), Some(0), cx);
            dock.set_servers(servers, cx);
            dock.set_update(Some("9.9.9".into()), cx);
            dock.set_visible(true, cx);
        });
        cx.subscribe(&dock, move |dock, event, cx| match event {
            DockEvent::Activate(id) => {
                println!("activate {id}");
                let (id, items) = (*id, items.clone());
                dock.update(cx, |dock, cx| dock.set_sessions(items, Some(id), cx));
            }
            DockEvent::Remote(..) => {}
            DockEvent::Minimize(id) => println!("minimize {id}"),
            DockEvent::Close(id) => println!("close {id}"),
            DockEvent::Split(id) => println!("split {id}"),
            DockEvent::Unsplit(id) => println!("unsplit {id}"),
            DockEvent::Carry(id, on) => println!("carry {id} {on}"),
            DockEvent::Drop(id) => println!("drop {id}"),
            DockEvent::Reorder(ids) => println!("order {ids:?}"),
            DockEvent::Connect(id) => println!("connect {id}"),
            DockEvent::OtherComputer => println!("other computer"),
            DockEvent::Placed(place) => println!("place {}", place.to_text()),
            DockEvent::Separate(on) => println!("separate {on}"),
            DockEvent::Inside(on) => println!("inside {on}"),
            DockEvent::Restart => cx.quit(),
        })
        .detach();
    });
}
