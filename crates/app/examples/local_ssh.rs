//! The whole program against two SSH servers and a remote desktop of this computer, saved with their sign-ins, with
//! settings in a temporary folder. For checks by hand and by script, without any real host. `LOCAL_DOCK=screen` keeps the
//! dock open at the edge of the screen, where it does not need the focus.

use credentials::Kind;
use rdpfile::{DisplaySize, Document, Logo, Protocol, Server, Settings, SshSignIn, Store, Value};
use test_server::{
    PASSWORD, TestServer, USERNAME,
    ssh::{Accepts, SshServer},
};

fn main() -> anyhow::Result<()> {
    let folder = tempfile::tempdir()?;
    let store = Store::new(folder.path().into(), None);
    store.set_preference("automatic-updates", "off")?;
    if std::env::var("LOCAL_DOCK").is_ok_and(|dock| dock == "screen") {
        store.set_preference("dock in window", "off")?;
        store.set_preference("dock", "left 0.500 pinned")?;
    }
    let mut ids = Vec::new();
    let mut save =
        |name: &str, color: u8, logo: &str, protocol: Protocol, mut document: Document| -> anyhow::Result<()> {
            document.set("username", Value::Str(USERNAME.into()));
            let mut server = Server::new(document);
            (server.name, server.protocol) = (name.into(), protocol);
            (server.color, server.logo) = (color, Logo::Drawn(logo.into()));
            store.save_server(&server)?;
            credentials::save(Kind::Saved, &server.id, USERNAME, PASSWORD)?;
            ids.push(server.id);
            Ok(())
        };
    let servers = [
        SshServer::start(Accepts::Password, None)?,
        SshServer::start(Accepts::Password, None)?,
    ];
    for (server, (name, color)) in servers.iter().zip([("Web site", 1), ("Monitoring", 4)]) {
        let address = server.address().to_string();
        store.set_host_key(&address, server.fingerprint())?;
        for folder in ["logs", "www"] {
            std::fs::create_dir(server.home().join(folder))?;
        }
        for (file, size) in [("notes.txt", 1_840), ("deploy.sh", 612), ("backup.tar.gz", 48 << 20)] {
            std::fs::File::create(server.home().join(file))?.set_len(size)?;
        }
        let mut document = Document::default();
        document.set("full address", Value::Str(address));
        save(name, color, "terminal", Protocol::Ssh(SshSignIn::Password), document)?;
    }
    let desktop = TestServer::start(1024, 768, 10)?;
    let settings = Settings {
        address: desktop.address().to_string(),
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
    save("Front desk", 3, "monitor", Protocol::Rdp, document)?;
    app::run(app::Arguments::parse(std::env::args().skip(1)), Some(store));
    for id in ids {
        credentials::delete(Kind::Saved, &id)?;
    }
    Ok(())
}
