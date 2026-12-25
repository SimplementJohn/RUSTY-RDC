//! Several computers in one `.rrdp` file: making it, and opening it.

use std::path::PathBuf;

use dialogs::{GroupAnswer, GroupEntry};
use gpui_kit::*;
use launcher::Card;
use rdpfile::{Group, Logo, Member, Server, Settings};
use ui_kit::tile::{Decoded, Face};

use crate::{
    client::{Client, File, answer, cannot_save, same_address},
    connection::{Attempt, Flags},
    log_file,
    sessions::Place,
    texts,
};

pub(crate) fn decoded(member: &Member) -> Option<ui_kit::tile::Picture> {
    let picture = member
        .picture
        .as_ref()
        .filter(|_| member.server.logo == Logo::Picture)?;
    Decoded::read(picture).map(Into::into)
}

/// The same computer, reached with the same protocol.
pub(crate) fn same_server(a: &Server, b: &Server) -> bool {
    if a.protocol.is_ssh() && b.protocol.is_ssh() {
        let [a, b] = [a, b].map(|server| ssh::split_address(server.address()));
        return a
            .zip(b)
            .is_some_and(|(a, b)| a.0.eq_ignore_ascii_case(b.0) && a.1 == b.1);
    }
    a.protocol.is_same(&b.protocol) && same_address(a.address(), b.address())
}

/// Whether the password of a saved server may serve for a computer of a file: the same user, on the same computer,
/// reached and checked in the same way.
pub(crate) fn is_same(saved: &Server, asked: &Server) -> bool {
    if !same_server(saved, asked) {
        return false;
    }
    let is_ssh = saved.protocol.is_ssh();
    let [saved, asked] = [saved, asked].map(|server| Settings::from_document(&server.document));
    if is_ssh {
        // Whose names tell capital letters from small ones.
        return saved.username == asked.username;
    }
    saved.username.eq_ignore_ascii_case(&asked.username)
        && saved.gateway == asked.gateway
        && saved.authentication == asked.authentication
}

/// What the tabs show, for a group of the saved servers.
#[derive(Debug, PartialEq)]
pub(crate) struct Shown {
    pub server: Server,
    pub chosen: bool,
}

/// The saved servers for a new group. What the tabs show replaces the server that is being changed, or comes first.
/// More of them than a file can hold: the user chooses from none.
fn with_shown(cards: &[Card], shown: Option<Shown>) -> Vec<(Server, bool)> {
    let mut servers: Vec<_> = cards.iter().map(|card| (card.server.clone(), true)).collect();
    if let Some(shown) = shown {
        match servers.iter_mut().find(|(server, _)| server.id == shown.server.id) {
            Some((server, _)) => *server = shown.server,
            None => servers.insert(0, (shown.server, shown.chosen)),
        }
    }
    if servers.iter().filter(|(_, chosen)| *chosen).count() > Group::MAX_MEMBERS {
        servers.iter_mut().for_each(|(_, chosen)| *chosen = false);
    }
    servers
}

impl Client {
    pub(crate) fn make_group(&mut self, cx: &mut Context<Self>) {
        self.make_group_with(None, cx);
    }

    pub(crate) fn make_group_with(&mut self, shown: Option<Shown>, cx: &mut Context<Self>) {
        let servers = with_shown(&self.cards, shown);
        self.group_dialog(Group::default(), servers, None, cx);
    }

    pub(crate) fn edit_group(&mut self, group: Group, path: PathBuf, cx: &mut Context<Self>) {
        let mut servers: Vec<_> = self.cards.iter().map(|card| (card.server.clone(), false)).collect();
        servers.retain(|(server, _)| {
            let mut members = group.members.iter();
            !members.any(|member| is_same(&member.server, server))
        });
        self.group_dialog(group, servers, Some(path), cx);
    }

    /// The computers of the group first, then other servers, each with whether it is chosen.
    fn group_dialog(
        &mut self,
        group: Group,
        servers: Vec<(Server, bool)>,
        path: Option<PathBuf>,
        cx: &mut Context<Self>,
    ) {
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
        for (server, chosen) in servers {
            let file = self.picture_file(&server);
            entries.push(GroupEntry {
                picture: self.card(&server.id).and_then(|card| card.picture),
                server,
                file,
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
                Some(file) => match std::fs::write(&file, group.to_bytes()) {
                    Ok(()) => this.file_written(file, group, cx),
                    Err(error) => this.tell(&cannot_save(&error), cx),
                },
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
        let Some(asked) = self.start_asking(File::Group(group.clone()), cx) else {
            return;
        };
        let text = texts::unknown_group(&group);
        let done = answer(cx, move |this: &mut Self, yes: Option<()>, cx| {
            this.asking.retain(|file| *file != asked);
            if yes.is_some() {
                this.open_group(group, flags, cx);
            }
        });
        dialogs::confirm(self.owner(), texts::title(), &text, done, cx);
    }

    /// `None`: the question is on the screen already. Who opens a file several times, because the program takes a
    /// moment to start, gets one question.
    pub(crate) fn start_asking(&mut self, mut file: File, cx: &mut Context<Self>) -> Option<File> {
        // They are new at each reading.
        if let File::Group(group) = &mut file {
            group.members.iter_mut().for_each(|member| member.server.id.clear());
        }
        if self.asking.contains(&file) {
            self.show_pending(cx);
            return None;
        }
        self.asking.push(file.clone());
        Some(file)
    }

    /// Puts its computers in the dock and connects to those that start with it, one after the other.
    pub(crate) fn open_group(&mut self, group: Group, flags: Flags, cx: &mut Context<Self>) {
        let mut ids = Vec::with_capacity(group.members.len());
        let starting = group.starting();
        for (member, starts) in group.members.into_iter().zip(starting) {
            let same = |place: &&Place| {
                let (there, asked) = (&place.server, &member.server);
                (&there.document, &there.name, &there.protocol) == (&asked.document, &asked.name, &asked.protocol)
            };
            // Opened a second time: the place is there already.
            if let Some(place) = self.sessions.group.iter().find(same) {
                ids.extend(starts.then_some(place.id));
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
            ids.extend(starts.then_some(id));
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
        let server = self.saved_server(&place.server);
        let attempt = Attempt {
            // The saved one knows which key.
            protocol: server.as_ref().unwrap_or(&place.server).protocol.clone(),
            settings: Settings::from_document(&document),
            server,
            document,
            member: Some(id),
            from_file: true,
            flags: place.flags,
        };
        self.connect_when_free(attempt, cx);
    }

    /// Whose password is in Windows already.
    fn saved_server(&self, asked: &Server) -> Option<Server> {
        let mut cards = self.cards.iter().map(|card| &card.server);
        cards.find(|server| is_same(server, asked)).cloned()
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
    use rdpfile::{Document, Group, Member, Protocol, Server, SshSignIn, Value};

    use super::{Client, Flags, Shown, with_shown};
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
    fn a_file_opened_again_is_asked_about_once(cx: &mut TestAppContext) {
        let client = cx.new(|_| Client::new(Arguments::default(), None));
        client.update(cx, |client, cx| {
            let file = |address: &str| File::Group(group(&[address]));
            assert!(client.start_asking(file("a.example"), cx).is_some());
            assert!(client.start_asking(file("a.example"), cx).is_none());
            assert!(client.start_asking(file("b.example"), cx).is_some());
        });
    }

    #[gpui_kit::test]
    fn a_computer_that_waits_is_in_the_dock_for_a_click(cx: &mut TestAppContext) {
        let client = cx.new(|_| Client::new(Arguments::default(), None));
        client.update(cx, |client, cx| {
            client.working = true;
            let mut opened = group(&["a.example", "b.example"]);
            opened.members[0].server.waits = true;
            client.open_group(opened, Flags::default(), cx);
            let waiting = |client: &Client| {
                let waiting = client.sessions.waiting.iter();
                waiting.map(|attempt| attempt.member).collect::<Vec<_>>()
            };
            let [first, second] = [0, 1].map(|index| client.sessions.group[index].id);
            assert_eq!(waiting(client), [Some(second)]);
            client.connect_member(first, cx);
            assert_eq!(waiting(client), [Some(second), Some(first)]);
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
            assert_eq!(client.saved_server(&saved), Some(saved.clone()));
            for (key, value) in [
                ("username", Value::Str("bob".into())),
                ("full address", Value::Str("b.example".into())),
                ("gatewayhostname", Value::Str("gateway.example".into())),
                ("authentication level", Value::Int(0)),
            ] {
                let mut other = saved.clone();
                other.document.set(key, value);
                assert_eq!(client.saved_server(&other), None, "{key}");
            }
            // The same address, but a terminal: another program answers there.
            let mut other = saved.clone();
            other.protocol = Protocol::Ssh(SshSignIn::Password);
            assert_eq!(client.saved_server(&other), None);

            // The file does not say where the key is, nor always the port.
            other.protocol = Protocol::Ssh(SshSignIn::Key("C:/keys/demo".into()));
            other.document.set("full address", Value::Str("a.example:22".into()));
            client.cards[0].server = other.clone();
            let mut asked = other.clone();
            asked.protocol = Protocol::Ssh(SshSignIn::Key(String::new()));
            asked.document.set("full address", Value::Str("A.example".into()));
            assert_eq!(client.saved_server(&asked), Some(other));
            asked.document.set("full address", Value::Str("a.example:2222".into()));
            assert_eq!(client.saved_server(&asked), None);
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
            let shown = |client: &Client, cx: &gpui_kit::App| {
                let (shown, count) = client.savable(cx);
                let shown = shown.unwrap();
                (shown.server.address().to_owned(), shown.chosen, count)
            };
            client.document.set("audiomode", Value::Int(2));
            assert_eq!(shown(client, cx), ("A.example".into(), false, 2), "other settings");
            client.document.set("username", Value::Str("bob".into()));
            assert_eq!(shown(client, cx), ("A.example".into(), true, 3), "another user");
            client.document = server("c.example").document;
            assert_eq!(shown(client, cx), ("c.example".into(), true, 3));
            client.cards.clear();
            assert_eq!(client.savable(cx).1, 1);
        });
    }

    #[test]
    fn a_new_group_has_every_server_as_the_user_sees_it() {
        let card = |server: Server| Card { server, picture: None };
        let (first, copy) = (server("a.example"), server("a.example"));
        let cards = [card(first.clone()), card(copy.clone())];
        let all = vec![(first.clone(), true), (copy.clone(), true)];
        assert_eq!(with_shown(&cards, None), all, "a copy counts too");

        let mut changed = first;
        changed.document.set("audiomode", Value::Int(2));
        let shown = Shown {
            server: changed.clone(),
            chosen: true,
        };
        assert_eq!(
            with_shown(&cards, Some(shown)),
            [(changed, true), (copy, true)],
            "being changed"
        );

        let many: Vec<_> = (0..=Group::MAX_MEMBERS).map(|_| card(server("b.example"))).collect();
        let chosen = |cards: &[Card]| with_shown(cards, None).iter().filter(|(_, chosen)| *chosen).count();
        assert_eq!(chosen(&many), 0, "too many for one file");
        assert_eq!(chosen(&many[1..]), Group::MAX_MEMBERS);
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
