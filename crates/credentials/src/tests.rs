use std::time::{SystemTime, UNIX_EPOCH};

use super::*;

/// A made-up host. What a test saves for it is removed, also when the test fails.
struct Host(String);

impl Host {
    fn new(test: &str) -> Self {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        Self(format!("{test}-{}-{now}.example", std::process::id()))
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        let _ = delete(Kind::Server, &self.0);
        let _ = delete(Kind::Gateway, &self.0);
        let _ = delete(Kind::Saved, &self.0);
        let _ = delete(Kind::Key, &self.0);
    }
}

fn loaded(kind: Kind, host: &str) -> Option<(String, String)> {
    let saved = load(kind, host).unwrap()?;
    Some((saved.username, saved.password.to_string()))
}

fn pair(username: &str, password: &str) -> Option<(String, String)> {
    Some((username.into(), password.into()))
}

#[test]
fn saves_replaces_and_deletes() {
    let host = Host::new("round-trip");
    assert_eq!(loaded(Kind::Server, &host.0), None);
    save(Kind::Server, &host.0, r"CONTOSO\zoé", "pâss 😀 wörd").unwrap();
    assert_eq!(loaded(Kind::Server, &host.0), pair(r"CONTOSO\zoé", "pâss 😀 wörd"));
    save(Kind::Server, &host.0, "bob", "").unwrap();
    assert_eq!(loaded(Kind::Server, &host.0), pair("bob", ""));
    delete(Kind::Server, &host.0).unwrap();
    assert_eq!(loaded(Kind::Server, &host.0), None);
    delete(Kind::Server, &host.0).unwrap();
}

#[test]
fn server_and_gateway_are_apart_and_the_spelling_does_not_matter() {
    let host = Host::new("kinds");
    save(Kind::Server, &format!("{}:3390", host.0.to_uppercase()), "alice", "one").unwrap();
    save(Kind::Gateway, &host.0, "bob", "two").unwrap();
    save(Kind::Saved, &host.0, "carol", "three").unwrap();
    save(Kind::Key, &host.0, "key", "four").unwrap();
    assert_eq!(loaded(Kind::Saved, &host.0), pair("carol", "three"));
    assert_eq!(loaded(Kind::Key, &host.0), pair("key", "four"));
    assert_eq!(loaded(Kind::Server, &format!(" {} ", host.0)), pair("alice", "one"));
    assert_eq!(loaded(Kind::Gateway, &format!("{}:443", host.0)), pair("bob", "two"));
    assert_eq!(loaded(Kind::Server, &format!("gateway/{}", host.0)), None);
}

#[test]
fn refuses_what_cannot_be_held() {
    let host = Host::new("refused");
    assert!(save(Kind::Server, "", "alice", "x").is_err());
    assert!(save(Kind::Server, &host.0, "ali\0ce", "x").is_err());
    assert_eq!(loaded(Kind::Server, &host.0), None);
}

#[test]
fn hosts_have_one_spelling() {
    for (host, expected) in [
        ("SRV.Example", Some("srv.example")),
        ("srv.example:3390", Some("srv.example")),
        ("192.0.2.7:3389", Some("192.0.2.7")),
        ("[2001:DB8::1]:3389", Some("2001:db8::1")),
        ("[2001:db8::1]", Some("2001:db8::1")),
        ("2001:db8::1", Some("2001:db8::1")),
        ("[2001:db8::1", None),
        ("", None),
        (":3389", None),
        ("a/b", None),
        ("a\0b", None),
    ] {
        assert_eq!(normalise(host).as_deref(), expected, "{host:?}");
    }
}

#[test]
fn debug_hides_the_password() {
    let saved = Saved {
        username: "alice".into(),
        password: Zeroizing::new("hunter2".into()),
    };
    let text = format!("{saved:?}");
    assert!(text.contains("alice") && !text.contains("hunter2"));
}
