//! The computers the user saved in the program: one `.rdp` file each, with a name, a colour and a logo in keys of our
//! own that `mstsc` leaves alone. Their passwords are in the Windows Credential Manager, never here.

use std::{
    fs,
    hash::{BuildHasher as _, Hasher as _},
    io,
    path::PathBuf,
};

use crate::{Document, Store, Value, store};

const FOLDER: &str = "servers";
const OFFERED: &str = "offered.txt";
pub(crate) const NAME: &str = "rusty name";
const COLOR: &str = "rusty color";
const LOGO: &str = "rusty logo";
const TAGS: &str = "rusty tags";
const NOTE: &str = "rusty note";
const FAVORITE: &str = "rusty favorite";
const ORDER: &str = "rusty order";
const START: &str = "rusty start";
const PROTOCOL: &str = "rusty protocol";
const SSH_SIGN_IN: &str = "rusty ssh sign in";
const SSH_KEY: &str = "rusty ssh key";
/// The value of [`LOGO`] for a picture of the user. No drawing has this name.
const PICTURE: &str = "picture";
/// A picture of ours is far smaller.
const MAX_PICTURE: u64 = 1024 * 1024;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Server {
    /// Names the files and the saved sign-in. Letters and digits only.
    pub id: String,
    /// Empty: the address stands for it.
    pub name: String,
    /// A place in the palette.
    pub color: u8,
    pub logo: Logo,
    /// Such as a customer. They never contain a comma.
    pub tags: Vec<String>,
    /// One line.
    pub note: String,
    /// Shown before the others.
    pub favorite: bool,
    /// In a group: it waits in the dock for a click, instead of starting with the others.
    pub waits: bool,
    pub protocol: Protocol,
    /// Every setting of the connection. For SSH, only the address, always with its port, and the user name count.
    pub document: Document,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Protocol {
    #[default]
    Rdp,
    Ssh(SshSignIn),
}

impl Protocol {
    pub fn is_ssh(&self) -> bool {
        matches!(self, Self::Ssh(_))
    }

    /// Whatever the way to sign in.
    pub fn is_same(&self, other: &Self) -> bool {
        self.is_ssh() == other.is_ssh()
    }
}

/// What the user proves who they are with.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum SshSignIn {
    #[default]
    Password,
    /// The path of a private key of this computer. Empty when it is not known yet.
    Key(String),
    /// The keys of the SSH agent.
    Agent,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Logo {
    /// The name of one of our drawings.
    Drawn(String),
    /// See [`Store::server_picture`].
    Picture,
}

impl Default for Logo {
    fn default() -> Self {
        Self::Drawn("server".into())
    }
}

impl Server {
    /// Not saved yet, with an id nobody has.
    pub fn new(document: Document) -> Self {
        // Seeded at random by the standard library.
        let id = std::hash::RandomState::new().build_hasher().finish();
        let mut server = Self {
            id: format!("{id:016x}"),
            document,
            ..Self::default()
        };
        server.document.remove(ORDER);
        server
    }

    /// Its address without a name.
    pub fn title(&self) -> &str {
        if self.name.is_empty() {
            self.shown_address()
        } else {
            &self.name
        }
    }

    pub fn address(&self) -> &str {
        self.document.str("full address").unwrap_or_default()
    }

    /// Without the port every SSH server has.
    pub fn shown_address(&self) -> &str {
        let address = self.address();
        if self.protocol.is_ssh() {
            address.strip_suffix(":22").unwrap_or(address)
        } else {
            address
        }
    }

    pub(crate) fn from_document(id: String, document: Document) -> Self {
        let logo = match document.str(LOGO) {
            Some(PICTURE) => Logo::Picture,
            Some(name) if !name.is_empty() => Logo::Drawn(name.to_owned()),
            _ => Logo::default(),
        };
        Self {
            id,
            name: document.str(NAME).unwrap_or_default().to_owned(),
            color: document
                .int(COLOR)
                .and_then(|color| color.try_into().ok())
                .unwrap_or_default(),
            logo,
            tags: tags(document.str(TAGS).unwrap_or_default()),
            note: document.str(NOTE).unwrap_or_default().to_owned(),
            favorite: document.int(FAVORITE) == Some(1),
            waits: document.int(START) == Some(0),
            protocol: protocol(&document),
            document,
        }
    }

    /// What the file holds.
    pub(crate) fn to_document(&self) -> Document {
        let mut document = self.document.clone();
        document.set(NAME, Value::Str(self.name.clone()));
        document.set(COLOR, Value::Int(self.color.into()));
        let logo = match &self.logo {
            Logo::Drawn(name) => name,
            Logo::Picture => PICTURE,
        };
        document.set(LOGO, Value::Str(logo.to_owned()));
        // A line break ends a setting of the file.
        let note = self.note.lines().map(str::trim).collect::<Vec<_>>().join(" ");
        for (key, text) in [(TAGS, self.tags.join(", ")), (NOTE, note)] {
            if text.is_empty() {
                document.remove(key);
            } else {
                document.set(key, Value::Str(text));
            }
        }
        if self.favorite {
            document.set(FAVORITE, Value::Int(1));
        } else {
            document.remove(FAVORITE);
        }
        if self.waits {
            document.set(START, Value::Int(0));
        } else {
            document.remove(START);
        }
        for key in [PROTOCOL, SSH_SIGN_IN, SSH_KEY] {
            document.remove(key);
        }
        if let Protocol::Ssh(sign_in) = &self.protocol {
            document.set(PROTOCOL, Value::Str(SSH.into()));
            let (name, key) = match sign_in {
                SshSignIn::Password => ("password", None),
                SshSignIn::Key(path) => (KEY, Some(path)),
                SshSignIn::Agent => (AGENT, None),
            };
            document.set(SSH_SIGN_IN, Value::Str(name.into()));
            if let Some(path) = key.filter(|path| !path.is_empty()) {
                document.set(SSH_KEY, Value::Str(path.clone()));
            }
        }
        document
    }
}

const SSH: &str = "ssh";
const KEY: &str = "key";
const AGENT: &str = "agent";

fn protocol(document: &Document) -> Protocol {
    if document.str(PROTOCOL) != Some(SSH) {
        return Protocol::Rdp;
    }
    Protocol::Ssh(match document.str(SSH_SIGN_IN) {
        Some(KEY) => SshSignIn::Key(document.str(SSH_KEY).unwrap_or_default().to_owned()),
        Some(AGENT) => SshSignIn::Agent,
        _ => SshSignIn::Password,
    })
}

/// The tags of a list with commas, each once.
pub fn tags(text: &str) -> Vec<String> {
    let mut tags: Vec<String> = Vec::new();
    for tag in text.split(',').map(str::trim).filter(|tag| !tag.is_empty()) {
        if !tags.iter().any(|known| known.to_lowercase() == tag.to_lowercase()) {
            tags.push(tag.to_owned());
        }
    }
    tags
}

/// The settings alone, for a file to give away.
pub fn without_our_keys(document: &Document) -> Document {
    let mut document = document.clone();
    for key in [
        NAME,
        COLOR,
        LOGO,
        TAGS,
        NOTE,
        FAVORITE,
        ORDER,
        START,
        PROTOCOL,
        SSH_SIGN_IN,
        SSH_KEY,
    ] {
        document.remove(key);
    }
    document
}

fn is_id(text: &str) -> bool {
    !text.is_empty() && text.len() <= 32 && text.bytes().all(|byte| byte.is_ascii_alphanumeric())
}

impl Store {
    /// In the order of the user. A file that cannot be read is left out, and left alone.
    pub fn servers(&self) -> Vec<Server> {
        let Ok(files) = fs::read_dir(self.folder().join(FOLDER)) else {
            return Vec::new();
        };
        let mut servers: Vec<_> = files
            .flatten()
            .filter_map(|file| {
                let path = file.path();
                let id = path.file_stem()?.to_str()?;
                if path.extension()? != "rdp" || !is_id(id) {
                    return None;
                }
                let document = Document::from_bytes(&store::read(&path).ok()??).ok()?;
                // Those without a place come last.
                let order = document.int(ORDER).unwrap_or(i64::MAX);
                Some((order, Server::from_document(id.to_owned(), document)))
            })
            .collect();
        servers.sort_by(|(a, first), (b, second)| (a, &first.id).cmp(&(b, &second.id)));
        servers.into_iter().map(|(_, server)| server).collect()
    }

    /// Adds it after the others, or replaces the one with its id.
    pub fn save_server(&self, server: &Server) -> io::Result<()> {
        let known = self.servers();
        let place = |server: &Server| server.document.int(ORDER);
        let same = known.iter().find(|known| known.id == server.id).and_then(place);
        let last = known.iter().filter_map(place).max();
        self.write_server(server, same.unwrap_or(last.map_or(0, |last| last.saturating_add(1))))
    }

    /// After the others. For new ones only.
    pub fn add_servers(&self, servers: &[Server]) -> io::Result<()> {
        let places = self.servers();
        let last = places.iter().filter_map(|server| server.document.int(ORDER)).max();
        let first = last.map_or(0, |last| last.saturating_add(1));
        for (place, server) in (first..).zip(servers) {
            self.write_server(server, place)?;
        }
        Ok(())
    }

    /// Those that are not named stay last. Only writes the files whose place changes.
    pub fn order_servers(&self, ids: &[String]) -> io::Result<()> {
        for server in self.servers() {
            let place = ids.iter().position(|id| *id == server.id).unwrap_or(ids.len()) as i64;
            if server.document.int(ORDER) != Some(place) {
                self.write_server(&server, place)?;
            }
        }
        Ok(())
    }

    /// With its picture. Its sign-in is not here: see the `credentials` crate.
    pub fn delete_server(&self, id: &str) -> io::Result<()> {
        for extension in ["rdp", "png"] {
            match fs::remove_file(self.server_file(id, extension)?) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
                _ => {}
            }
        }
        Ok(())
    }

    /// Whether this is the first time the user could be asked to save this computer. It says no from then on.
    pub fn first_time(&self, address: &str) -> bool {
        const MAX: usize = 500;
        let address = address.trim().to_lowercase().replace(char::is_control, "");
        let mut known = self.lines(OFFERED);
        if known.contains(&address) {
            return false;
        }
        known.insert(0, address);
        known.truncate(MAX);
        // Without it, the user would be asked every time.
        self.replace(OFFERED, known.join("\r\n").as_bytes()).is_ok()
    }

    /// A PNG file.
    pub fn server_picture(&self, id: &str) -> Option<Vec<u8>> {
        let path = self.server_file(id, "png").ok()?;
        if fs::metadata(&path).ok()?.len() > MAX_PICTURE {
            return None;
        }
        fs::read(path).ok()
    }

    pub fn set_server_picture(&self, id: &str, png: &[u8]) -> io::Result<()> {
        self.server_file(id, "png")?;
        self.make_servers_folder()?;
        self.replace(&format!("{FOLDER}/{id}.png"), png)
    }

    fn write_server(&self, server: &Server, place: i64) -> io::Result<()> {
        self.server_file(&server.id, "rdp")?;
        let mut document = server.to_document();
        document.set(ORDER, Value::Int(place));
        self.make_servers_folder()?;
        self.replace(&format!("{FOLDER}/{}.rdp", server.id), &document.to_bytes())
    }

    fn make_servers_folder(&self) -> io::Result<()> {
        fs::create_dir_all(self.folder().join(FOLDER))
    }

    fn server_file(&self, id: &str, extension: &str) -> io::Result<PathBuf> {
        if !is_id(id) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        Ok(self.folder().join(FOLDER).join(id).with_extension(extension))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Settings;

    fn store() -> (tempfile::TempDir, Store) {
        let folder = tempfile::tempdir().unwrap();
        let store = Store::new(folder.path().join("RustyRDC"), None);
        (folder, store)
    }

    fn server(address: &str) -> Server {
        let mut document = Document::default();
        let settings = Settings {
            address: address.into(),
            ..Settings::default()
        };
        settings.apply_to(&mut document);
        document.set("a key of the future", Value::Int(7));
        Server::new(document)
    }

    fn titles(store: &Store) -> Vec<String> {
        store.servers().iter().map(|server| server.title().to_owned()).collect()
    }

    #[test]
    fn a_server_comes_back_as_it_was() {
        let (_folder, store) = store();
        assert!(store.servers().is_empty());
        let mut saved = server("srv-a.example");
        saved.name = "Comptabilité".into();
        saved.color = 4;
        saved.logo = Logo::Drawn("database".into());
        saved.tags = tags("Client A, prod,, client a ");
        saved.note = "Le lundi\r\nfull address:s:evil.example".into();
        store.save_server(&saved).unwrap();
        let read = store.servers().remove(0);
        assert_eq!(
            (&read.id, read.title(), read.color, &read.logo),
            (&saved.id, "Comptabilité", 4, &saved.logo)
        );
        assert_eq!(read.tags, ["Client A", "prod"]);
        assert_eq!(read.note, "Le lundi full address:s:evil.example");
        assert_eq!(read.document.int("a key of the future"), Some(7));
        assert_eq!(Settings::from_document(&read.document).address, "srv-a.example");
        assert_eq!(without_our_keys(&read.document), saved.document);
    }

    #[test]
    fn an_ssh_server_comes_back_and_its_keys_stay_with_us() {
        let (_folder, store) = store();
        let key = SshSignIn::Key(r"C:\Users\demo\.ssh\id demo".into());
        for sign_in in [SshSignIn::Password, key, SshSignIn::Agent] {
            let mut saved = server("srv-ssh.example:22");
            saved.protocol = Protocol::Ssh(sign_in);
            store.save_server(&saved).unwrap();
            let read = store.servers().into_iter().find(|read| read.id == saved.id).unwrap();
            assert_eq!(read.protocol, saved.protocol);
            assert_eq!(
                (read.title(), read.address()),
                ("srv-ssh.example", "srv-ssh.example:22")
            );
            assert_eq!(without_our_keys(&read.document), saved.document);
            // Back to a remote desktop: nothing of SSH stays in the file.
            let back = Server {
                protocol: Protocol::Rdp,
                ..read
            };
            let text = back.to_document().to_text();
            assert!(
                !text.contains("rusty ssh") && !text.contains("rusty protocol"),
                "{text}"
            );
        }
        // A card of an older version has no protocol, and gets no key for it.
        let old = server("srv-a.example");
        assert_eq!(old.protocol, Protocol::Rdp);
        assert!(!old.to_document().to_text().contains("rusty protocol"));
    }

    #[test]
    fn the_order_is_the_one_of_the_user() {
        let (_folder, store) = store();
        let servers = ["a.example", "b.example", "c.example"].map(server);
        for server in &servers {
            store.save_server(server).unwrap();
        }
        assert_eq!(titles(&store), ["a.example", "b.example", "c.example"]);
        store
            .order_servers(&[servers[2].id.clone(), servers[0].id.clone()])
            .unwrap();
        assert_eq!(titles(&store), ["c.example", "a.example", "b.example"]);
        // A change keeps the place.
        let mut changed = servers[2].clone();
        changed.name = "C".into();
        store.save_server(&changed).unwrap();
        assert_eq!(titles(&store), ["C", "a.example", "b.example"]);
        store.delete_server(&servers[0].id).unwrap();
        store.delete_server(&servers[0].id).unwrap();
        assert_eq!(titles(&store), ["C", "b.example"]);
        store.add_servers(&["x.example", "y.example"].map(server)).unwrap();
        assert_eq!(titles(&store), ["C", "b.example", "x.example", "y.example"]);
        for added in &store.servers()[2..] {
            store.delete_server(&added.id).unwrap();
        }
        // Neither a new one nor a change takes the place of another.
        store.save_server(&server("d.example")).unwrap();
        store.save_server(&servers[1]).unwrap();
        store.save_server(&server("e.example")).unwrap();
        assert_eq!(titles(&store), ["C", "b.example", "d.example", "e.example"]);
    }

    #[test]
    fn a_broken_file_hides_no_other() {
        let (_folder, store) = store();
        let good = server("srv.example");
        store.save_server(&good).unwrap();
        let folder = store.folder().join(FOLDER);
        fs::write(folder.join("0bad.rdp"), [0xff, 0xfe, 0x00]).unwrap();
        fs::write(folder.join("not an id.rdp"), "full address:s:x\r\n").unwrap();
        assert_eq!(titles(&store), ["srv.example"]);
        assert!(folder.join("0bad.rdp").exists());
    }

    #[test]
    fn an_id_never_leaves_the_folder() {
        let (_folder, store) = store();
        for id in ["", "..", "../Default", "a/b", "a\\b", "c:x"] {
            let server = Server {
                id: id.into(),
                ..Server::default()
            };
            assert!(store.save_server(&server).is_err(), "{id}");
            assert!(store.delete_server(id).is_err(), "{id}");
            assert!(store.set_server_picture(id, b"x").is_err(), "{id}");
        }
    }

    #[test]
    fn the_user_is_asked_once_for_each_computer() {
        let (_folder, store) = store();
        assert!(store.first_time("srv.example") && store.first_time("other.example"));
        assert!(!store.first_time(" SRV.example ") && !store.first_time("other.example"));
    }

    #[test]
    fn a_picture_goes_with_its_server() {
        let (_folder, store) = store();
        let mut server = server("srv.example");
        server.logo = Logo::Picture;
        store.set_server_picture(&server.id, b"png").unwrap();
        store.save_server(&server).unwrap();
        assert_eq!(store.servers()[0].logo, Logo::Picture);
        assert_eq!(store.server_picture(&server.id).as_deref(), Some(b"png".as_slice()));
        store.delete_server(&server.id).unwrap();
        assert_eq!(store.server_picture(&server.id), None);
    }
}
