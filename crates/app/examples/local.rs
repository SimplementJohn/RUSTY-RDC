//! The whole program against the test server of this computer, with settings in a temporary folder. Sign in as `demo`
//! with the password of `test_server::PASSWORD`. For checks by hand and by script, without any real host.
//! With `LOCAL_SERVERS=3` in the environment, three saved servers are there, each with a server of its own, and
//! `LOCAL_FULL=1` opens them in full screen. `LOCAL_UPDATES=1` looks for updates.
//! `LOCAL_GROUP=1` starts with a `.rrdp` file of the three instead. `LOCAL_PINS="ping lost"` pins these charts.

use rdpfile::{DisplaySize, Document, Group, Member, Server, Settings, Store};
use test_server::{TestServer, USERNAME};

fn main() -> anyhow::Result<()> {
    let server = TestServer::start(1024, 768, 10)?;
    let folder = tempfile::tempdir()?;
    let store = Store::new(folder.path().into(), None);
    if std::env::var("LOCAL_UPDATES").is_err() {
        store.set_preference("automatic-updates", "off")?;
    }
    if let Ok(pins) = std::env::var("LOCAL_PINS") {
        store.set_preference("pinned stats", &pins)?;
    }
    let settings = Settings {
        address: server.address().to_string(),
        username: USERNAME.into(),
        display: DisplaySize::Fixed {
            width: 1024,
            height: 768,
        },
        clipboard: false,
        printers: false,
        smart_cards: false,
        webauthn: false,
        ..Settings::default()
    };
    let mut document = Document::default();
    settings.apply_to(&mut document);
    store.save(&document)?;
    let count = std::env::var("LOCAL_SERVERS").map_or(Ok(0), |count| count.parse())?;
    let full = std::env::var("LOCAL_FULL").is_ok();
    let as_group = std::env::var("LOCAL_GROUP").is_ok();
    let mut group = Group {
        name: "Test".into(),
        ..Group::default()
    };
    let mut servers = Vec::new();
    for index in 1..=count {
        let server = TestServer::start(1024, 768, 10)?;
        let settings = Settings {
            address: server.address().to_string(),
            display: if full {
                DisplaySize::FullScreen
            } else {
                settings.display
            },
            ..settings.clone()
        };
        let mut document = Document::default();
        settings.apply_to(&mut document);
        let saved = Server {
            name: format!("Test {index}"),
            color: index,
            ..Server::new(document)
        };
        if as_group {
            group.members.push(Member {
                server: saved,
                picture: None,
            });
        } else {
            store.save_server(&saved)?;
        }
        servers.push(server);
    }
    let mut arguments: Vec<_> = std::env::args().skip(1).collect();
    if as_group {
        let file = folder.path().join("test.rrdp");
        std::fs::write(&file, group.to_bytes())?;
        arguments.push(file.to_string_lossy().into_owned());
    }
    app::run(app::Arguments::parse(arguments), Some(store));
    println!("ended normally; the server saw {} inputs", server.seen().len());
    for (server, index) in servers.iter().zip(1..) {
        let seen = server.seen();
        let mouse = seen.iter().rev().find_map(|seen| match seen {
            test_server::Seen::MouseMove { x, y } => Some((*x, *y)),
            _ => None,
        });
        println!("the mouse on {index}: {mouse:?}");
        let typed = seen.into_iter().filter_map(|seen| match seen {
            test_server::Seen::Character(character) => Some(character),
            _ => None,
        });
        println!(
            "typed on {index}: {}",
            String::from_utf16_lossy(&typed.collect::<Vec<_>>())
        );
    }
    Ok(())
}
