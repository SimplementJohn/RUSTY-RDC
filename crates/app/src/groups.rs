//! Several computers in one `.rrdp` file: making it, and opening it.

use std::path::PathBuf;

use dialogs::{GroupAnswer, GroupEntry};
use gpui_kit::*;
use rdpfile::{Document, Group, Logo, Member, Server, Settings};
use ui_kit::tile::{Decoded, Face};

use crate::{
    client::{Client, answer, cannot_save, same_address},
    connection::{Attempt, Flags},
    log_file,
    sessions::Place,
    texts,
};

fn decoded(member: &Member) -> Option<ui_kit::tile::Picture> {
    let picture = member
        .picture
        .as_ref()
        .filter(|_| member.server.logo == Logo::Picture)?;
    Decoded::read(picture).map(Into::into)
}

/// Whether the password of a saved server may serve for a computer of a file: the same user, on the same computer,
/// reached and checked in the same way.
fn is_same(saved: &Document, asked: &Document) -> bool {
    let [saved, asked] = [saved, asked].map(Settings::from_document);
    same_address(&saved.address, &asked.address)
        && saved.username.eq_ignore_ascii_case(&asked.username)
        && saved.gateway == asked.gateway
        && saved.authentication == asked.authentication
}

impl Client {
    pub(crate) fn make_group(&mut self, cx: &mut Context<Self>) {
        self.make_group_with(None, cx);
    }

    /// With a computer that is not saved.
    pub(crate) fn make_group_with(&mut self, extra: Option<Server>, cx: &mut Context<Self>) {
        let member = |server| Member { server, picture: None };
        let group = Group {
            members: extra.map(member).into_iter().collect(),
            ..Group::default()
        };
        self.group_dialog(group, None, true, cx);
    }

    pub(crate) fn edit_group(&mut self, group: Group, path: PathBuf, cx: &mut Context<Self>) {
        self.group_dialog(group, Some(path), false, cx);
    }

    /// The computers of the group first, then the saved servers that are not in it.
    fn group_dialog(&mut self, group: Group, path: Option<PathBuf>, chosen: bool, cx: &mut Context<Self>) {
        let mut entries: Vec<_> = group
            .members
            .into_iter()
            .map(|member| GroupEntry {
                picture: decoded(&member),
                server: member.server,
                file: member.picture,
                chosen: true,
            })
            .collect();
        for card in &self.cards {
            let known = |entry: &GroupEntry| is_same(&entry.server.document, &card.server.document);
            if entries.iter().any(known) {
                continue;
            }
            let picture = (card.server.logo == Logo::Picture)
                .then(|| self.store.as_ref()?.server_picture(&card.server.id))
                .flatten();
            entries.push(GroupEntry {
                server: card.server.clone(),
                picture: card.picture.clone(),
                file: picture,
                chosen,
            });
        }
        // Somebody else may have made it: what it asks for is shown before connecting.
        let from_file = path.is_some();
        let done = answer(cx, move |this: &mut Self, given: Option<GroupAnswer>, cx| {
            let Some(GroupAnswer { group, file }) = given else {
                return;
            };
            if this.arguments.demo.is_some() {
                return this.tell(texts::demo(), cx);
            }
            match file {
                Some(file) => {
                    if let Err(error) = std::fs::write(file, group.to_bytes()) {
                        this.tell(&cannot_save(&error), cx);
                    }
                }
                None if from_file => this.ask_about_group(group, this.flags, cx),
                None => this.open_group(group, this.flags, cx),
            }
        });
        dialogs::group(self.owner(), group.name, entries, path, done, cx);
    }

    pub(crate) fn ask_about_group(&mut self, group: Group, flags: Flags, cx: &mut Context<Self>) {
        if group.members.is_empty() {
            return self.tell(&texts::request_error(&engine::RequestError::NoAddress), cx);
        }
        let text = texts::unknown_group(&group);
        let done = answer(cx, move |this: &mut Self, yes: Option<()>, cx| {
            if yes.is_some() {
                this.open_group(group, flags, cx);
            }
        });
        dialogs::confirm(self.owner(), texts::title(), &text, done, cx);
    }

    /// Puts its computers in the dock and connects to each, one after the other.
    pub(crate) fn open_group(&mut self, group: Group, flags: Flags, cx: &mut Context<Self>) {
        let mut ids = Vec::with_capacity(group.members.len());
        for member in group.members {
            let same = |place: &&Place| {
                place.server.document == member.server.document && place.server.name == member.server.name
            };
            // Opened a second time: the place is there already.
            if let Some(place) = self.sessions.group.iter().find(same) {
                ids.push(place.id);
                continue;
            }
            log_file::hide(&member.server.name);
            let face = Face {
                color: member.server.color,
                drawing: match &member.server.logo {
                    Logo::Drawn(name) => name.clone().into(),
                    Logo::Picture => Face::default().drawing,
                },
                picture: decoded(&member),
            };
            let id = self.sessions.new_id();
            self.sessions.group.push(Place {
                id,
                server: member.server,
                face,
                flags,
            });
            ids.push(id);
        }
        self.sessions_changed(cx);
        for id in ids {
            if !self.sessions.open.iter().any(|open| open.id == id) {
                self.connect_member(id, cx);
            }
        }
    }

    pub(crate) fn connect_member(&mut self, id: u64, cx: &mut Context<Self>) {
        let is_waiting = self.sessions.waiting.iter().any(|attempt| attempt.member == Some(id));
        if self.sessions.attempting == Some(id) || is_waiting {
            return self.show_pending(cx);
        }
        let Some(place) = self.sessions.member(id) else { return };
        let document = place.server.document.clone();
        let attempt = Attempt {
            settings: Settings::from_document(&document),
            server: self.saved_server(&document),
            document,
            member: Some(id),
            from_file: true,
            flags: place.flags,
        };
        self.connect_when_free(attempt, cx);
    }

    /// Whose password is in Windows already.
    fn saved_server(&self, asked: &Document) -> Option<Server> {
        let mut cards = self.cards.iter().map(|card| &card.server);
        cards.find(|server| is_same(&server.document, asked)).cloned()
    }

    /// Its tile leaves the dock.
    pub(crate) fn leave_group(&mut self, id: u64, cx: &mut Context<Self>) {
        self.sessions.waiting.retain(|attempt| attempt.member != Some(id));
        self.sessions.group.retain(|place| place.id != id);
        self.sessions_changed(cx);
    }
}

#[cfg(test)]
mod tests {
    // Not everything: GPUI has a `test` macro of its own.
    use gpui_kit::{AppContext, TestAppContext};
    use launcher::Card;
    use rdpfile::{Document, Group, Member, Server, Value};

    use super::{Client, Flags};
    use crate::{
        arguments::Arguments,
        client::{File, read_file_to_edit},
    };

    fn server(address: &str) -> Server {
        let mut server = Server::new(Document::default());
        server.document.set("full address", Value::Str(address.into()));
        server
    }

    fn group(addresses: &[&str]) -> Group {
        let member = |address: &&str| Member {
            server: server(address),
            picture: None,
        };
        Group {
            name: String::new(),
            members: addresses.iter().map(member).collect(),
        }
    }

    #[gpui_kit::test]
    fn a_group_connects_to_each_computer_once(cx: &mut TestAppContext) {
        let client = cx.new(|_| Client::new(Arguments::default(), None));
        client.update(cx, |client, cx| {
            // An attempt is in progress: these wait.
            client.working = true;
            let opened = group(&["a.example", "b.example"]);
            client.open_group(opened.clone(), Flags::default(), cx);
            let waiting = |client: &Client| {
                let waiting = client.sessions.waiting.iter();
                waiting
                    .map(|attempt| attempt.settings.address.clone())
                    .collect::<Vec<_>>()
            };
            assert_eq!(waiting(client), ["a.example", "b.example"]);
            client.open_group(opened, Flags::default(), cx);
            assert_eq!(waiting(client).len(), 2, "opened twice");
            assert_eq!(client.sessions.group.len(), 2);
            let first = client.sessions.group[0].id;
            client.leave_group(first, cx);
            assert_eq!(waiting(client), ["b.example"]);
            assert_eq!(client.sessions.group.len(), 1);
        });
    }

    #[gpui_kit::test]
    fn a_file_gets_a_saved_password_only_for_the_same_connection(cx: &mut TestAppContext) {
        let client = cx.new(|_| Client::new(Arguments::default(), None));
        client.update(cx, |client, _| {
            let mut saved = server("a.example");
            saved.document.set("username", Value::Str("alice".into()));
            client.cards = vec![Card {
                server: saved.clone(),
                picture: None,
            }];
            assert_eq!(client.saved_server(&saved.document), Some(saved.clone()));
            for (key, value) in [
                ("username", Value::Str("bob".into())),
                ("full address", Value::Str("b.example".into())),
                ("gatewayhostname", Value::Str("gateway.example".into())),
                ("authentication level", Value::Int(0)),
            ] {
                let mut other = saved.document.clone();
                other.set(key, value);
                assert_eq!(client.saved_server(&other), None, "{key}");
            }
        });
    }

    #[gpui_kit::test]
    fn saving_proposes_every_server_and_the_computer_of_the_tabs(cx: &mut TestAppContext) {
        let client = cx.new(|_| Client::new(Arguments::default(), None));
        client.update(cx, |client, cx| {
            let card = |address| Card {
                server: server(address),
                picture: None,
            };
            client.cards = vec![card("a.example"), card("b.example")];
            assert_eq!(client.savable(cx), (None, 2));
            client.document = server("A.example").document;
            assert_eq!(client.savable(cx), (None, 2), "saved already");
            client.document = server("c.example").document;
            let (extra, count) = client.savable(cx);
            assert_eq!((extra.unwrap().address(), count), ("c.example", 3));
            client.cards.clear();
            assert_eq!(client.savable(cx).1, 1);
        });
    }

    #[test]
    fn a_file_with_one_computer_can_get_others() {
        let folder = tempfile::tempdir().unwrap();
        let write = |name: &str| {
            let path = folder.path().join(name);
            std::fs::write(&path, "full address:s:a.example\r\naudiomode:i:2\r\n").unwrap();
            path
        };
        let Ok(File::Group(group)) = read_file_to_edit(&write("Paie.rrdp")) else {
            panic!("not a group");
        };
        assert_eq!((group.name.as_str(), group.members.len()), ("Paie", 1));
        assert_eq!(group.members[0].server.document.int("audiomode"), Some(2));
        assert!(matches!(read_file_to_edit(&write("Paie.rdp")), Ok(File::One(_))));
    }
}
