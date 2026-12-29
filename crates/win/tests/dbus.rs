//! `vendor/zbus`: a message with a header field or a flag that nobody knows must not cut us off from D-Bus.
//! See RUSTSEC-2026-0724.
#![cfg(target_os = "linux")]

use std::{
    io::{Read, Write},
    os::unix::net::UnixStream,
};

use futures_lite::{StreamExt, future};
use zbus::{
    Guid, Message, MessageStream, connection,
    zvariant::{
        LE,
        serialized::{Context, Data},
    },
};

const UNKNOWN: u8 = 42;

fn pad(bytes: &mut Vec<u8>, alignment: usize) {
    bytes.resize(bytes.len().next_multiple_of(alignment), 0);
}

fn text(fields: &mut Vec<u8>, code: u8, signature: u8, text: &str) {
    pad(fields, 8);
    fields.extend([code, 1, signature, 0]);
    fields.extend((text.len() as u32).to_le_bytes());
    fields.extend(text.as_bytes());
    fields.push(0);
}

/// A signal, with one more field between those it needs. Its value starts on a multiple of 8.
fn signal(member: &str, flags: u8, code: u8, signature: &str, value: &[u8]) -> Vec<u8> {
    let mut fields = Vec::new();
    text(&mut fields, 1, b'o', "/a");
    pad(&mut fields, 8);
    fields.extend([code, signature.len() as u8]);
    fields.extend(signature.as_bytes());
    fields.push(0);
    pad(&mut fields, 8);
    fields.extend(value);
    text(&mut fields, 2, b's', "a.b");
    text(&mut fields, 3, b's', member);

    let mut message = vec![b'l', 4, flags, 1];
    message.extend(0u32.to_le_bytes());
    message.extend(7u32.to_le_bytes());
    message.extend((fields.len() as u32).to_le_bytes());
    message.extend(fields);
    pad(&mut message, 8);
    message
}

fn read(bytes: Vec<u8>) -> zbus::Result<Message> {
    // SAFETY: the bytes are only read, and what is wrong in them is an error.
    unsafe { Message::from_bytes(Data::new(bytes, Context::new_dbus(LE, 0))) }
}

fn numbers(numbers: &[u32]) -> Vec<u8> {
    numbers.iter().flat_map(|number| number.to_le_bytes()).collect()
}

/// Types that start on a multiple of 8, with a value.
fn values() -> Vec<(&'static str, Vec<u8>)> {
    vec![
        ("t", vec![1; 8]),
        ("(uu)", numbers(&[1, 2])),
        // A file descriptor that did not come with the message, by itself and in containers.
        ("(hu)", numbers(&[9, 0])),
        ("(ah)", numbers(&[8, 9, 10])),
        ("(a{uh})", numbers(&[8, 0, 3, 9])),
        ("(v)", vec![1, b'h', 0, 0, 9, 0, 0, 0]),
        ("(a(uu))", numbers(&[0, 0])),
        ("(sb)", [numbers(&[1]), b"x\0\0\0".to_vec(), numbers(&[1])].concat()),
    ]
}

#[test]
fn an_unknown_field_is_ignored() {
    for (signature, value) in values() {
        let message =
            read(signal("Hello", 0, UNKNOWN, signature, &value)).unwrap_or_else(|error| panic!("{signature}: {error}"));
        let header = message.header();
        assert_eq!(header.path().unwrap().as_str(), "/a", "{signature}");
        assert_eq!(header.interface().unwrap().as_str(), "a.b", "{signature}");
        assert_eq!(header.member().unwrap().as_str(), "Hello", "{signature}");
    }
}

#[test]
fn an_unknown_flag_is_ignored() {
    let message = read(signal("Hello", 0x81, UNKNOWN, "t", &[0; 8])).unwrap();
    assert_eq!(message.primary_header().flags().bits(), 1);
}

#[test]
fn a_broken_field_is_still_an_error() {
    // The code 0, an array longer than the message, no type at all, and a message that is cut off.
    assert!(read(signal("Hello", 0, 0, "t", &[0; 8])).is_err());
    assert!(read(signal("Hello", 0, UNKNOWN, "(at)", &numbers(&[0xfff0, 0]))).is_err());
    assert!(read(signal("Hello", 0, UNKNOWN, "", &[])).is_err());
    let mut short = signal("Hello", 0, UNKNOWN, "t", &[0; 8]);
    short.truncate(40);
    assert!(read(short).is_err());
}

/// Variants in one another are refused before the stack ends.
#[test]
fn a_deep_field_is_an_error() {
    let deep = [1, b'v', 0].repeat(20_000);
    assert!(read(signal("Hello", 0, UNKNOWN, "(v)", &deep)).is_err());
}

#[test]
fn the_connection_outlives_an_unknown_field() {
    let (ours, mut theirs) = UnixStream::pair().unwrap();
    let peer = std::thread::spawn(move || {
        // SAFETY: it has no conditions.
        let user = unsafe { libc::getuid() }.to_string();
        let user: String = user.bytes().map(|digit| format!("{digit:02x}")).collect();
        for line in [
            format!("\0AUTH EXTERNAL {user}\r\n"),
            "NEGOTIATE_UNIX_FD\r\n".to_owned(),
        ] {
            theirs.write_all(line.as_bytes()).unwrap();
            assert!(theirs.read(&mut [0; 256]).unwrap() > 0);
        }
        theirs.write_all(b"BEGIN\r\n").unwrap();
        for (signature, value) in values() {
            let trap = signal("Trap", 0x80, UNKNOWN, signature, &value);
            theirs.write_all(&trap).unwrap();
        }
        theirs.write_all(&signal("After", 0, UNKNOWN, "t", &[0; 8])).unwrap();
        theirs
    });
    let members = future::block_on(async {
        let connection = connection::Builder::async_io_unix_stream(ours)
            .server(Guid::generate())
            .unwrap()
            .p2p()
            .build()
            .await
            .unwrap();
        let mut messages = MessageStream::from(connection);
        let mut members = Vec::new();
        while members.last().is_none_or(|last| last != "After") {
            let message = messages.next().await.expect("the connection was closed").unwrap();
            members.push(message.header().member().unwrap().to_string());
        }
        members
    });
    assert_eq!(members.len(), values().len() + 1);
    drop(peer.join().unwrap());
}
