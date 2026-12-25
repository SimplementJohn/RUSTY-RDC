//! Several computers in one `.rrdp` file, to open together. Each has a section with the lines of its `.rdp` file, its
//! name, its colour and its logo. Never a password: [`Document`] does not keep them.
//!
//! The headers are no `key:type:value` lines on purpose: a program that expects one computer refuses the file, instead
//! of mixing the settings of one with the address of another.

use std::fmt::Write as _;

use crate::{Document, Logo, ParseError, Protocol, Server, SshSignIn, Value, servers::NAME, without_our_keys};

const HEADER: &str = "[rusty group]";
const SECTION: &str = "[rusty server]";
/// The logo of the user, a PNG file in hexadecimal digits: what the type letter `b` stands for.
const PICTURE: &str = "rusty picture";
const MAX_PICTURE: usize = 256 * 1024;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Group {
    /// May be empty.
    pub name: String,
    pub members: Vec<Member>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Member {
    /// Its id is new at each reading: a file must not name a server, and a password, of this computer.
    pub server: Server,
    /// A PNG file, for [`Logo::Picture`].
    pub picture: Option<Vec<u8>>,
}

impl Group {
    /// The user reads the whole list before connecting.
    pub const MAX_MEMBERS: usize = 30;
    pub const MAX_BYTES: u64 = 32 * 1024 * 1024;

    /// Whether these bytes are a group, and not the settings of one computer.
    pub fn is_group(bytes: &[u8]) -> bool {
        let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
        bytes.starts_with(HEADER.as_bytes())
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, ParseError> {
        if bytes.len() as u64 > Self::MAX_BYTES {
            return Err(ParseError::TooLarge);
        }
        let text = std::str::from_utf8(bytes).map_err(|_| ParseError::Encoding)?;
        let mut lines = text.trim_start_matches('\u{feff}').lines();
        if lines.next().map(str::trim_end) != Some(HEADER) {
            return Err(ParseError::Malformed(1));
        }
        // The line each section starts after, and its text. The first is about the group.
        let mut sections = vec![(1, String::new())];
        for (index, line) in lines.enumerate() {
            if line.trim() == SECTION {
                sections.push((index + 2, String::new()));
            } else if let Some((_, section)) = sections.last_mut() {
                section.push_str(line);
                section.push('\n');
            }
        }
        if sections.len() > Self::MAX_MEMBERS + 1 {
            return Err(ParseError::TooMany(Self::MAX_MEMBERS));
        }
        let mut documents = sections.into_iter().map(|(start, text)| {
            Document::parse(&text).map_err(|error| match error {
                ParseError::Malformed(line) => ParseError::Malformed(start + line),
                error => error,
            })
        });
        let about = documents.next().unwrap_or_else(|| Ok(Document::default()))?;
        let members: Vec<_> = documents
            .map(|document| document.map(Member::from_document))
            .collect::<Result<_, _>>()?;
        Ok(Self {
            name: about.str(NAME).unwrap_or_default().to_owned(),
            // Nothing to connect to.
            members: members
                .into_iter()
                .filter(|member| !member.server.address().trim().is_empty())
                .collect(),
        })
    }

    /// Whether each computer starts when the file opens. The first one does when all of them wait: a file that opens
    /// nothing would look broken.
    pub fn starting(&self) -> Vec<bool> {
        let none = self.members.iter().all(|member| member.server.waits);
        let members = self.members.iter().enumerate();
        members
            .map(|(index, member)| !member.server.waits || (none && index == 0))
            .collect()
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut about = Document::default();
        about.set(NAME, Value::Str(self.name.clone()));
        let mut text = format!("{HEADER}\r\n{}", about.to_text());
        for member in &self.members {
            _ = write!(text, "\r\n{SECTION}\r\n{}", member.to_document().to_text());
        }
        text.into_bytes()
    }
}

impl Member {
    fn from_document(mut document: Document) -> Self {
        let picture = match document.get(PICTURE) {
            Some(Value::Other('b', digits)) => from_hex(digits),
            _ => None,
        };
        document.remove(PICTURE);
        let mut server = Server::from_document(String::new(), document);
        if server.logo == Logo::Picture && picture.is_none() {
            server.logo = Logo::default();
        }
        Self {
            server: Server {
                name: server.name,
                color: server.color,
                logo: server.logo,
                tags: server.tags,
                waits: server.waits,
                protocol: without_key(server.protocol),
                ..Server::new(without_our_keys(&server.document))
            },
            picture,
        }
    }

    fn to_document(&self) -> Document {
        let server = Server {
            document: without_our_keys(&self.server.document),
            // The user may give the file away.
            note: String::new(),
            favorite: false,
            protocol: without_key(self.server.protocol.clone()),
            ..self.server.clone()
        };
        let mut document = server.to_document();
        let picture = self.picture.as_ref().filter(|_| server.logo == Logo::Picture);
        if let Some(picture) = picture.filter(|picture| picture.len() <= MAX_PICTURE) {
            document.set(PICTURE, Value::Other('b', to_hex(picture)));
        }
        document
    }
}

/// Where a key is concerns one computer only, and somebody else must not choose the file that is read here.
fn without_key(protocol: Protocol) -> Protocol {
    match protocol {
        Protocol::Ssh(SshSignIn::Key(_)) => Protocol::Ssh(SshSignIn::Key(String::new())),
        protocol => protocol,
    }
}

fn to_hex(bytes: &[u8]) -> String {
    let mut digits = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        _ = write!(digits, "{byte:02X}");
    }
    digits
}

fn from_hex(digits: &str) -> Option<Vec<u8>> {
    let (pairs, rest) = digits.trim().as_bytes().as_chunks::<2>();
    if !rest.is_empty() || pairs.is_empty() || pairs.len() > MAX_PICTURE {
        return None;
    }
    let digit = |byte: u8| char::from(byte).to_digit(16);
    let pairs = pairs.iter();
    pairs
        .map(|&[high, low]| u8::try_from(digit(high)? * 16 + digit(low)?).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn member(address: &str, name: &str, color: u8) -> Member {
        let mut document = Document::default();
        document.set("full address", Value::Str(address.into()));
        document.set("audiomode", Value::Int(2));
        Member {
            server: Server {
                name: name.into(),
                color,
                logo: Logo::Drawn("cloud".into()),
                ..Server::new(document)
            },
            picture: None,
        }
    }

    #[test]
    fn a_group_comes_back_with_its_colours_and_logos() {
        let mut second = member("b.example", "", 7);
        second.server.logo = Logo::Picture;
        second.picture = Some(vec![0, 0x9f, 255]);
        let group = Group {
            name: "Paie & compta".into(),
            members: vec![member("a.example", "Paie : été", 3), second],
        };
        let bytes = group.to_bytes();
        assert!(Group::is_group(&bytes));
        let read = Group::from_bytes(&bytes).unwrap();
        assert_eq!(read.name, group.name);
        assert_eq!(read.members.len(), 2);
        for (read, written) in read.members.iter().zip(&group.members) {
            assert_eq!(read.server.name, written.server.name);
            assert_eq!(read.server.color, written.server.color);
            assert_eq!(read.server.logo, written.server.logo);
            assert_eq!(read.server.document, written.server.document);
            assert_eq!(read.picture, written.picture);
            assert_ne!(read.server.id, written.server.id);
        }
    }

    #[test]
    fn a_group_holds_both_protocols_but_never_the_place_of_a_key() {
        let mut ssh = member("srv-ssh.example:22", "", 0);
        ssh.server.protocol = Protocol::Ssh(SshSignIn::Key("C:/secret place/id".into()));
        let group = Group {
            members: vec![member("a.example", "", 0), ssh],
            ..Group::default()
        };
        let bytes = group.to_bytes();
        assert!(!String::from_utf8_lossy(&bytes).contains("secret place"));
        let read = Group::from_bytes(&bytes).unwrap();
        let protocols: Vec<_> = read.members.iter().map(|member| &member.server.protocol).collect();
        let nowhere = Protocol::Ssh(SshSignIn::Key(String::new()));
        assert_eq!(protocols, [&Protocol::Rdp, &nowhere]);
        // Written there by somebody else.
        let text = "[rusty group]\r\n[rusty server]\r\nfull address:s:a.example:22\r\nrusty protocol:s:ssh\r\n\
                    rusty ssh sign in:s:key\r\nrusty ssh key:s:C:/other\r\n";
        let read = Group::from_bytes(text.as_bytes()).unwrap();
        assert_eq!(read.members[0].server.protocol, nowhere);
    }

    #[test]
    fn a_computer_can_wait_for_a_click() {
        let mut group = Group {
            members: vec![member("a.example", "", 0), member("b.example", "", 1)],
            ..Group::default()
        };
        assert_eq!(group.starting(), [true, true]);
        group.members[0].server.waits = true;
        let read = Group::from_bytes(&group.to_bytes()).unwrap();
        assert_eq!(read.starting(), [false, true]);
        assert_eq!(read.members[0].server.document, group.members[0].server.document);
        group.members[1].server.waits = true;
        assert_eq!(group.starting(), [true, false], "never nothing");
    }

    #[test]
    fn no_password_goes_in_or_out() {
        let text = "[rusty group]\r\n[rusty server]\r\nfull address:s:a.example\r\npassword 51:b:0123\r\n";
        let group = Group::from_bytes(text.as_bytes()).unwrap();
        let written = String::from_utf8(group.to_bytes()).unwrap();
        assert!(written.contains("a.example") && !written.contains("0123"));
    }

    #[test]
    fn one_computer_is_not_a_group_and_the_other_way_round() {
        let one = Document::parse("full address:s:a.example").unwrap().to_bytes();
        assert!(!Group::is_group(&one) && Group::from_bytes(&one).is_err());
        let group = Group {
            members: vec![member("a.example", "", 0)],
            ..Group::default()
        };
        assert!(Document::from_bytes(&group.to_bytes()).is_err());
    }

    #[test]
    fn a_line_break_in_a_name_adds_no_server() {
        let group = Group {
            name: "x\r\n[rusty server]\r\nfull address:s:evil.example".into(),
            members: vec![member("a.example", "y\r\n[rusty server]", 0)],
        };
        assert_eq!(Group::from_bytes(&group.to_bytes()).unwrap().members.len(), 1);
    }

    #[test]
    fn damaged_files_are_refused_or_repaired() {
        let error = Group::from_bytes(b"[rusty group]\n\n[rusty server]\nfull address:s:a\nnonsense\n").unwrap_err();
        assert!(matches!(error, ParseError::Malformed(5)), "{error}");
        let many = format!("{HEADER}\n{}", format!("{SECTION}\n").repeat(Group::MAX_MEMBERS + 1));
        assert!(matches!(
            Group::from_bytes(many.as_bytes()),
            Err(ParseError::TooMany(_))
        ));
        let text = "[rusty group]\n[rusty server]\naudiomode:i:1\n[rusty server]\nfull address:s:a.example\n\
                    rusty logo:s:picture\nrusty picture:b:0G\n";
        let group = Group::from_bytes(text.as_bytes()).unwrap();
        assert_eq!(
            group.members.len(),
            1,
            "without an address there is nothing to connect to"
        );
        assert_eq!(group.members[0].server.logo, Logo::default());
    }
}
