//! The saved servers: what their cards and their dialog do.

use std::path::PathBuf;

use credentials::Kind;
use dialogs::{Format, PasswordChange, ServerAnswer};
use gpui_kit::*;
use launcher::{Card, Tab};
use rdpfile::{Document, Group, Logo, Member, Protocol, Server, Settings, SshSignIn, Store, Value};
use ui_kit::{i18n::tr, tile::Decoded};

use crate::{
    client::{Client, answer, same_address},
    demo,
    groups::{Shown, same_server},
    terminals::KEY_USER,
    texts,
};

/// The tabs of the launcher show the settings of a saved server.
pub(crate) struct Editing {
    pub server: Server,
    /// What they showed before.
    before: (Document, Option<PathBuf>, Settings),
}

/// From the disk.
pub(crate) fn cards(store: &Store) -> Vec<Card> {
    store
        .servers()
        .into_iter()
        .map(|server| {
            let picture = (server.logo == Logo::Picture)
                .then(|| Decoded::read(&store.server_picture(&server.id)?))
                .flatten()
                .map(Into::into);
            Card { server, picture }
        })
        .collect()
}

/// What is saved to sign in to a server: its password, or the passphrase of its key.
fn secret(protocol: &Protocol) -> Option<Kind> {
    match protocol {
        Protocol::Rdp | Protocol::Ssh(SshSignIn::Password) => Some(Kind::Saved),
        Protocol::Ssh(SshSignIn::Key(_)) => Some(Kind::Key),
        Protocol::Ssh(SshSignIn::Agent) => None,
    }
}

fn delete_secrets(id: &str) -> Result<(), credentials::Error> {
    credentials::delete(Kind::Saved, id)?;
    credentials::delete(Kind::Key, id)
}

/// Windows does not tell `Alice` from `alice`; an SSH server does.
pub(crate) fn same_user(protocol: &Protocol, a: &str, b: &str) -> bool {
    a == b || (!protocol.is_ssh() && a.to_lowercase() == b.to_lowercase())
}

impl Client {
    pub(crate) fn card(&self, id: &str) -> Option<Card> {
        self.cards.iter().find(|card| card.server.id == id).cloned()
    }

    pub(crate) fn reload_servers(&mut self, cx: &mut Context<Self>) {
        self.cards = match &self.store {
            Some(store) => cards(store),
            None if self.arguments.demo.is_some() => demo::cards(),
            None => Vec::new(),
        };
        // Saved meanwhile, whichever way.
        let offered = self.offer.as_ref().and_then(|document| document.str("full address"));
        if offered.is_some_and(|address| {
            self.cards
                .iter()
                .any(|card| !card.server.protocol.is_ssh() && same_address(card.server.address(), address))
        }) {
            self.offer = None;
            self.show_offer(cx);
        }
        self.show_servers(cx);
    }

    /// The user wants this sign-in remembered for the server.
    pub(crate) fn remember_username(&mut self, id: &str, username: &str, cx: &mut Context<Self>) {
        let (Some(mut card), Some(store)) = (self.card(id), &self.store) else {
            return;
        };
        if card.server.document.str("username") == Some(username) {
            return;
        }
        card.server.document.set("username", Value::Str(username.to_owned()));
        if let Err(error) = store.save_server(&card.server) {
            log::warn!("the user name of a server is not saved: {error}");
        }
        self.reload_servers(cx);
    }

    /// A password never follows a server to another computer or another user.
    fn forget_other_password(&self, server: &Server) -> Result<(), credentials::Error> {
        let Some(known) = self.card(&server.id) else {
            return Ok(());
        };
        match (&known.server.protocol, &server.protocol) {
            // A passphrase goes with its key, not with a computer or a user.
            (Protocol::Ssh(SshSignIn::Key(before)), Protocol::Ssh(SshSignIn::Key(now))) if before == now => {
                return Ok(());
            }
            (Protocol::Rdp, Protocol::Rdp)
            | (Protocol::Ssh(SshSignIn::Password), Protocol::Ssh(SshSignIn::Password)) => {}
            _ => return delete_secrets(&server.id),
        }
        let username = |server: &Server| server.document.str("username").unwrap_or_default().to_owned();
        let same = |a: &str, b: &str| same_user(&server.protocol, a, b);
        let other_user = match credentials::load(Kind::Saved, &server.id) {
            Ok(saved) => saved.is_some_and(|saved| !same(&saved.username, &username(server))),
            // It cannot be read now, a closed keyring for one: what was known decides.
            Err(_) => !same(&username(&known.server), &username(server)),
        };
        if other_user || !same_server(&known.server, server) {
            credentials::delete(Kind::Saved, &server.id)?;
        }
        Ok(())
    }

    /// Tells a problem with the files or the passwords of the servers. Returns whether there was none.
    pub(crate) fn succeeded(&self, result: Result<(), impl std::fmt::Display>, cx: &mut Context<Self>) -> bool {
        if let Err(error) = &result {
            let text = texts::error(
                "Le serveur n’a pas pu être enregistré.",
                "The server could not be saved.",
                error,
            );
            self.tell(&text, cx);
        }
        result.is_ok()
    }

    pub(crate) fn add_server(&mut self, cx: &mut Context<Self>) {
        self.edit(
            Card {
                server: Server::new(Document::default()),
                picture: None,
            },
            cx,
        );
    }

    /// From the computer that just worked.
    pub(crate) fn keep_server(&mut self, cx: &mut Context<Self>) {
        let Some(document) = self.offer.clone() else { return };
        self.edit(
            Card {
                server: Server::new(document),
                picture: None,
            },
            cx,
        );
    }

    pub(crate) fn edit(&mut self, card: Card, cx: &mut Context<Self>) {
        let username = card.server.document.str("username").unwrap_or_default();
        let has_password = self.arguments.demo.is_none()
            && secret(&card.server.protocol).is_some_and(|kind| {
                matches!(credentials::load(kind, &card.server.id), Ok(Some(saved))
                    if kind == Kind::Key || username.is_empty() || same_user(&card.server.protocol, &saved.username, username))
            });
        let done = answer(cx, |this: &mut Self, given: Option<ServerAnswer>, cx| {
            if let Some(given) = given {
                this.save_server(given, cx);
            }
        });
        dialogs::server(self.owner(), card.server, card.picture, Some(has_password), done, cx);
    }

    fn save_server(&mut self, given: ServerAnswer, cx: &mut Context<Self>) {
        let Some(store) = &self.store else {
            let text = if self.arguments.demo.is_some() {
                texts::demo()
            } else {
                tr("Aucun dossier de réglages.", "No settings folder.")
            };
            return self.tell(text, cx);
        };
        let ServerAnswer {
            server,
            picture,
            password,
            more,
        } = given;
        // The old password first: should it stay, the file must not name the new computer.
        let forgotten = match password {
            PasswordChange::Delete => delete_secrets(&server.id),
            PasswordChange::Keep | PasswordChange::Replace(_) => self.forget_other_password(&server),
        };
        if !self.succeeded(forgotten, cx) {
            return;
        }
        let mut saved = store.save_server(&server);
        if let (Ok(()), Some(png)) = (&saved, picture) {
            saved = store.set_server_picture(&server.id, &png);
        }
        if !self.succeeded(saved, cx) {
            return;
        }
        if let PasswordChange::Replace(password) = password {
            let saved = match secret(&server.protocol) {
                Some(Kind::Key) => credentials::save(Kind::Key, &server.id, KEY_USER, &password),
                Some(kind) => {
                    let username = server.document.str("username").unwrap_or_default();
                    credentials::save(kind, &server.id, username, &password)
                }
                None => Ok(()),
            };
            self.succeeded(saved, cx);
        }
        // The tabs would write the old state back.
        if self.is_editing(&server.id) {
            self.leave_server(cx);
        }
        self.reload_servers(cx);
        if more {
            self.edit_settings_of(server, cx);
        } else {
            self.show_tab(Tab::Servers, cx);
        }
    }

    /// Shows the settings of a server in the tabs, until "Save" or "Cancel".
    fn edit_settings_of(&mut self, server: Server, cx: &mut Context<Self>) {
        let settings = Settings::from_document(&server.document);
        let current = (self.document.clone(), self.file.take(), self.settings(cx));
        // From one server to another: what was there first comes back.
        let before = self.editing.take().map_or(current, |editing| editing.before);
        self.document = server.document.clone();
        let title = server.title().to_owned();
        self.editing = Some(Editing { server, before });
        self.show_editing(Some(title.into()), cx);
        self.set_settings(settings, cx);
        self.refresh_environment(cx);
        self.show_tab(Tab::Display, cx);
    }

    /// "Save", for the settings of a server.
    pub(crate) fn save_editing(&mut self, document: Document, cx: &mut Context<Self>) {
        let (Some(editing), Some(store)) = (&self.editing, &self.store) else {
            return;
        };
        let server = Server {
            document,
            ..editing.server.clone()
        };
        // The old password first: should it stay, the file must not name the new computer.
        if self.succeeded(self.forget_other_password(&server), cx) && self.succeeded(store.save_server(&server), cx) {
            self.leave_server(cx);
            self.reload_servers(cx);
        }
    }

    fn is_editing(&self, id: &str) -> bool {
        self.editing.as_ref().is_some_and(|editing| editing.server.id == id)
    }

    /// Back to the settings that were there before.
    pub(crate) fn leave_server(&mut self, cx: &mut Context<Self>) {
        let Some(editing) = self.editing.take() else { return };
        let (document, file, settings) = editing.before;
        self.document = document;
        self.file = file;
        self.show_editing(None, cx);
        self.set_settings(settings, cx);
        self.refresh_environment(cx);
        self.show_tab(Tab::Servers, cx);
    }

    /// Without the password: the copy is often for another account.
    pub(crate) fn duplicate_server(&mut self, id: &str, cx: &mut Context<Self>) {
        let (Some(card), Some(store)) = (self.card(id), &self.store) else {
            return;
        };
        let copy = Server {
            name: tr("{} (copie)", "{} (copy)").replace("{}", card.server.title()),
            color: card.server.color,
            logo: card.server.logo.clone(),
            tags: card.server.tags.clone(),
            note: card.server.note.clone(),
            protocol: card.server.protocol.clone(),
            ..Server::new(card.server.document.clone())
        };
        let mut saved = store.save_server(&copy);
        if let (Ok(()), Some(png)) = (&saved, store.server_picture(id)) {
            saved = store.set_server_picture(&copy.id, &png);
        }
        self.succeeded(saved, cx);
        self.reload_servers(cx);
    }

    pub(crate) fn export_server(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(card) = self.card(id) {
            self.write_server_file(card.server, false, cx);
        }
    }

    /// `mstsc` has no place for a name or a logo: the user chooses between a file with them, and one it reads.
    /// `or_every`: or one file with every saved server.
    pub(crate) fn write_server_file(&mut self, server: Server, or_every: bool, cx: &mut Context<Self>) {
        // Neither kind of file could be opened again.
        if server.address().trim().is_empty() {
            let text = tr(
                "Indiquez d’abord l’ordinateur dans l’onglet Général.",
                "Enter the computer in the General tab first.",
            );
            return self.tell(text, cx);
        }
        let count = self.cards.len() + usize::from(self.card(&server.id).is_none());
        // Windows knows nothing of SSH.
        let is_ssh = server.protocol.is_ssh();
        let done = answer(cx, |this: &mut Self, format: Option<Format>, cx| {
            let Some(format) = format else { return };
            let owner = this.owner();
            let title = tr("Enregistrer le serveur", "Save the server");
            match format {
                Format::Every(_) => this.make_group_with(Some(Shown { server, chosen: true }), cx),
                Format::Rusty => {
                    let suggested = Some(dialogs::file_name(server.title(), "rrdp").into());
                    let chosen = win::dialogs::save_group(owner, title, suggested);
                    this.with_chosen_file(chosen, cx, move |this, path, cx| {
                        let bytes = this.with_its_look(server).to_bytes();
                        this.succeeded(std::fs::write(path, bytes), cx);
                    });
                }
                Format::Windows => {
                    let suggested = Some(dialogs::file_name(server.title(), "rdp").into());
                    let chosen = win::dialogs::save_for_windows(owner, title, suggested);
                    this.with_chosen_file(chosen, cx, move |this, path, cx| {
                        let document = rdpfile::without_our_keys(&server.document);
                        this.succeeded(std::fs::write(path, document.to_bytes()), cx);
                    });
                }
            }
        });
        let mut choices = vec![Format::Rusty];
        if !is_ssh {
            choices.push(Format::Windows);
        }
        if or_every && count > 1 {
            choices.insert(0, Format::Every(count));
        }
        // No question with one answer.
        if let [Format::Rusty] = choices[..] {
            // It updates this client, which is being updated.
            return cx.defer(move |cx| done(Some(Format::Rusty), cx));
        }
        dialogs::format(self.owner(), choices, done, cx);
    }

    /// A group of one: the only file with a name, a colour and a logo.
    fn with_its_look(&self, server: Server) -> Group {
        let picture = self.picture_file(&server);
        Group {
            name: server.title().to_owned(),
            members: vec![Member { server, picture }],
        }
    }

    pub(crate) fn delete_server(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(card) = self.card(id) else { return };
        let question = tr(
            "Voulez-vous supprimer le serveur «\u{a0}{}\u{a0}» et son mot de passe enregistré ?",
            "Do you want to delete the server “{}” and its saved password?",
        )
        .replace("{}", card.server.title());
        let id = card.server.id;
        let done = answer(cx, move |this: &mut Self, yes: Option<()>, cx| {
            if yes.is_some() {
                this.remove_server(&id, cx);
            }
        });
        dialogs::confirm(self.owner(), texts::title(), &question, done, cx);
    }

    pub(crate) fn favorite_server(&mut self, id: &str, cx: &mut Context<Self>) {
        let (Some(mut card), Some(store)) = (self.card(id), &self.store) else {
            return;
        };
        card.server.favorite = !card.server.favorite;
        let saved = store.save_server(&card.server);
        self.succeeded(saved, cx);
        self.reload_servers(cx);
    }

    fn remove_server(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.is_editing(id) {
            self.leave_server(cx);
        }
        let Some(store) = &self.store else { return };
        // The password first: no card would be left to delete it from.
        let deleted = delete_secrets(id)
            .map_err(|error| error.to_string())
            .and_then(|()| store.delete_server(id).map_err(|error| error.to_string()));
        if let Err(error) = deleted {
            let text = texts::error(
                "Le serveur n’a pas pu être supprimé.",
                "The server could not be deleted.",
                &error,
            );
            self.tell(&text, cx);
        }
        self.reload_servers(cx);
    }

    pub(crate) fn order_servers(&mut self, ids: &[String], cx: &mut Context<Self>) {
        let place = |card: &Card| ids.iter().position(|id| *id == card.server.id);
        self.cards.sort_by_key(|card| place(card).unwrap_or(ids.len()));
        let (Some(store), ids) = (self.store.clone(), ids.to_vec()) else {
            return;
        };
        // The folder may be on a server.
        cx.background_executor()
            .spawn(async move {
                if let Err(error) = store.order_servers(&ids) {
                    log::warn!("the order of the servers is not saved: {error}");
                }
            })
            .detach();
    }

    /// Once for each computer that is not saved.
    pub(crate) fn offer_to_keep(&mut self, mut document: Document, username: &str, cx: &mut Context<Self>) {
        let Some(store) = &self.store else { return };
        let Some(address) = document.str("full address").map(str::to_owned) else {
            return;
        };
        let known = |card: &Card| !card.server.protocol.is_ssh() && same_address(card.server.address(), &address);
        if self.cards.iter().any(known) || !store.first_time(&address) {
            return;
        }
        document.set("username", Value::Str(username.to_owned()));
        self.offer = Some(document);
        self.show_offer(cx);
    }
}

#[cfg(test)]
mod tests {
    use credentials::Kind;
    use dialogs::{PasswordChange, ServerAnswer};
    use gpui_kit::{AppContext as _, TestAppContext};
    use rdpfile::{Document, Logo, Protocol, Server, SshSignIn, Store, Value};

    use crate::{arguments::Arguments, client::Client};

    /// What a test saves in the Credential Manager is removed, also when the test fails.
    struct Forget(String);

    impl Drop for Forget {
        fn drop(&mut self) {
            _ = super::delete_secrets(&self.0);
        }
    }

    #[gpui_kit::test]
    fn a_server_and_its_password_live_and_go_together(cx: &mut TestAppContext) {
        let folder = tempfile::tempdir().unwrap();
        let store = Store::new(folder.path().into(), None);
        let client = cx.new(|_| Client::new(Arguments::default(), Some(store)));
        let mut server = Server::new(Document::default());
        server.document.set("full address", Value::Str("srv.example".into()));
        server.document.set("username", Value::Str("alice".into()));
        let id = server.id.clone();
        let _forget = Forget(id.clone());
        let password = |id: &str| {
            let saved = credentials::load(Kind::Saved, id).unwrap();
            saved.map(|saved| (saved.username, saved.password.to_string()))
        };
        let save = |server: Server, password, cx: &mut TestAppContext| {
            let answer = ServerAnswer {
                server,
                picture: None,
                password,
                more: false,
            };
            client.update(cx, |client, cx| client.save_server(answer, cx));
        };

        save(
            server.clone(),
            PasswordChange::Replace("not-real".to_owned().into()),
            cx,
        );
        assert_eq!(password(&id), Some(("alice".into(), "not-real".into())));
        server.name = "Paie".into();
        server.logo = Logo::Drawn("cloud".into());
        save(server, PasswordChange::Keep, cx);
        assert!(password(&id).is_some());

        // Not for another user, and not for another computer.
        for (key, value) in [("username", "bob"), ("full address", "other.example")] {
            let current = client.read_with(cx, |client, _| client.cards[0].server.clone());
            let mut moved = current.clone();
            moved.document.set(key, Value::Str(value.into()));
            save(moved, PasswordChange::Keep, cx);
            assert_eq!(password(&id), None, "{key}");
            save(current, PasswordChange::Replace("not-real".to_owned().into()), cx);
        }

        client.update(cx, |client, cx| {
            client.duplicate_server(&id, cx);
            let [first, copy] = &client.cards[..] else {
                panic!("{} cards", client.cards.len());
            };
            assert_eq!(first.server.title(), "Paie");
            assert_eq!(copy.server.logo, first.server.logo);
            assert_eq!(password(&copy.server.id), None);
            // Not in any file.
            for file in std::fs::read_dir(folder.path().join("servers")).unwrap() {
                let text = String::from_utf8_lossy(&std::fs::read(file.unwrap().path()).unwrap()).replace('\0', "");
                assert!(text.contains("srv.example") && !text.contains("not-real"));
            }
            client.remove_server(&id, cx);
            assert_eq!(client.cards.len(), 1);
        });
        assert_eq!(password(&id), None);
    }

    #[gpui_kit::test]
    fn a_password_never_changes_protocol_and_a_passphrase_stays_with_its_key(cx: &mut TestAppContext) {
        let folder = tempfile::tempdir().unwrap();
        let store = Store::new(folder.path().into(), None);
        let client = cx.new(|_| Client::new(Arguments::default(), Some(store)));
        let mut server = Server::new(Document::default());
        server.document.set("full address", Value::Str("srv.example:22".into()));
        server.document.set("username", Value::Str("alice".into()));
        let id = server.id.clone();
        let _forget = Forget(id.clone());
        let client_user = std::cell::Cell::new("alice");
        let mut save = |protocol: Protocol, password, address: &str| {
            let mut server = server.clone();
            server.document.set("username", Value::Str(client_user.get().into()));
            server.protocol = protocol;
            server.document.set("full address", Value::Str(address.into()));
            let answer = ServerAnswer {
                server,
                picture: None,
                password,
                more: false,
            };
            client.update(cx, |client, cx| client.save_server(answer, cx));
            [Kind::Saved, Kind::Key].map(|kind| credentials::load(kind, &id).unwrap().is_some())
        };
        let new = || PasswordChange::Replace("not-real".to_owned().into());
        let key = |path: &str| Protocol::Ssh(SshSignIn::Key(path.into()));
        let (keep, here) = (|| PasswordChange::Keep, "srv.example:22");
        assert_eq!(save(Protocol::Rdp, new(), here), [true, false]);
        assert_eq!(save(Protocol::Ssh(SshSignIn::Password), keep(), here), [false, false]);
        assert_eq!(save(Protocol::Ssh(SshSignIn::Password), new(), here), [true, false]);
        assert_eq!(
            save(Protocol::Ssh(SshSignIn::Password), keep(), "srv.example:2222"),
            [false, false]
        );
        assert_eq!(save(Protocol::Ssh(SshSignIn::Password), new(), here), [true, false]);
        // `Alice` is somebody else there.
        client_user.set("Alice");
        assert_eq!(save(Protocol::Ssh(SshSignIn::Password), keep(), here), [false, false]);
        assert_eq!(save(key("C:/keys/a"), new(), here), [false, true]);
        assert_eq!(save(key("C:/keys/a"), keep(), "other.example:22"), [false, true]);
        assert_eq!(save(key("C:/keys/b"), keep(), here), [false, false]);
        assert_eq!(save(key("C:/keys/b"), new(), here), [false, true]);
        assert_eq!(save(Protocol::Ssh(SshSignIn::Agent), keep(), here), [false, false]);
    }

    #[gpui_kit::test]
    fn the_settings_of_a_server_are_saved_on_request_only(cx: &mut TestAppContext) {
        let folder = tempfile::tempdir().unwrap();
        let store = Store::new(folder.path().into(), None);
        let mut server = Server::new(Document::default());
        server.document.set("full address", Value::Str("srv.example".into()));
        store.save_server(&server).unwrap();
        let client = cx.new(|_| Client::new(Arguments::default(), Some(store)));
        client.update(cx, |client, cx| {
            client.reload_servers(cx);
            client.document.set("full address", Value::Str("own.example".into()));
            let server = client.cards[0].server.clone();
            let changed = |client: &Client| {
                let mut document = client.document.clone();
                document.set("audiomode", Value::Int(2));
                document
            };
            client.edit_settings_of(server.clone(), cx);
            assert_eq!(client.document.str("full address"), Some("srv.example"));
            client.leave_server(cx);
            assert_eq!(client.document.str("full address"), Some("own.example"));
            assert_eq!(client.cards[0].server.document.int("audiomode"), None);
            client.edit_settings_of(server, cx);
            client.save_editing(changed(client), cx);
            assert_eq!(client.document.str("full address"), Some("own.example"));
            assert_eq!(client.cards[0].server.document.int("audiomode"), Some(2));
            // Deleted meanwhile: nothing brings it back.
            let server = client.cards[0].server.clone();
            client.edit_settings_of(server.clone(), cx);
            client.remove_server(&server.id, cx);
            assert!(client.editing.is_none() && client.cards.is_empty());
        });
    }

    #[gpui_kit::test]
    fn a_file_of_ours_keeps_the_look_of_a_server(cx: &mut TestAppContext) {
        let client = cx.new(|_| Client::new(Arguments::default(), None));
        let mut server = Server::new(Document::default());
        server.document.set("full address", Value::Str("srv.example".into()));
        server.name = "Paie".into();
        server.color = 3;
        server.logo = Logo::Drawn("cloud".into());
        let bytes = client.read_with(cx, |client, _| client.with_its_look(server.clone()).to_bytes());
        let read = rdpfile::Group::from_bytes(&bytes).unwrap().members.remove(0).server;
        assert_eq!((read.name, read.color, read.logo), (server.name, 3, server.logo));
    }

    #[test]
    fn a_title_makes_a_file_name() {
        assert_eq!(dialogs::file_name("Paie", "rdp"), "Paie.rdp");
        assert_eq!(dialogs::file_name("srv.example:3390", "rdp"), "srv.example_3390.rdp");
        assert_eq!(dialogs::file_name(r"..\..\a/b", "rrdp"), "_.._a_b.rrdp");
    }
}
