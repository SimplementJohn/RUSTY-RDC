//! The keys the user has already: those of the agent, those `~/.ssh/config` names for the server, and the usual files.
//! As `ssh` does without being told anything.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use russh::{
    MethodKind, MethodSet,
    client::Handle,
    keys::{
        HashAlg, PrivateKey, PrivateKeyWithHashAlg, PublicKey,
        agent::{AgentIdentity, client::AgentClient},
    },
};
use tokio::sync::mpsc;
use zeroize::Zeroizing;

use crate::{
    Event, Failure, FailureKind, Passphrase, Question, Questions,
    session::Client,
    sign_in::{Agent, Said, agent, alive, ask, read_key, with_agent_key},
};

/// OpenSSH closes the connection after six tries.
const MAX_KEYS: usize = 5;
/// No configuration is larger.
const MAX_CONFIG: u64 = 256 * 1024;
/// As many as `ssh` asks for.
const MAX_PASSPHRASES: usize = 3;
const USUAL: [&str; 3] = ["id_ed25519", "id_ecdsa", "id_rsa"];

/// Where the keys of the user are.
#[derive(Clone, Debug)]
pub struct OwnKeys {
    /// `.ssh` in the folder of the user.
    pub folder: PathBuf,
    /// Those of the agent too.
    pub agent: bool,
}

pub(crate) struct FileKey {
    path: PathBuf,
    public: PublicKey,
    /// `None`: it has a passphrase.
    private: Option<Arc<PrivateKey>>,
}

/// Ready to try.
pub(crate) struct Own {
    files: Vec<FileKey>,
    /// How many of them the user named for this server.
    named: usize,
    agent: Option<(Agent, Vec<PublicKey>)>,
}

pub(crate) async fn prepare(own: OwnKeys, host: &str) -> Result<Own, Failure> {
    let host = host.to_owned();
    let agent = async {
        if !own.agent {
            return None;
        }
        // Many computers have none.
        let (agent, held) = agent().await.ok()?;
        let keys = held.into_iter().filter_map(|identity| match identity {
            AgentIdentity::PublicKey { key, .. } => Some(key),
            AgentIdentity::Certificate { .. } => None,
        });
        Some((agent, keys.collect::<Vec<_>>()))
    };
    // The folder may be on a server.
    let files = tokio::task::spawn_blocking(move || read_files(&own.folder, &host));
    let (agent, files) = tokio::join!(agent, files);
    let (files, named) = files.unwrap_or_default();
    let agent = agent.filter(|(_, keys)| !keys.is_empty());
    if files.is_empty() && agent.is_none() {
        return Err(Failure::new(FailureKind::NoKey, "there is no key on this computer"));
    }
    Ok(Own { files, named, agent })
}

fn read_files(folder: &Path, host: &str) -> (Vec<FileKey>, usize) {
    let mut files: Vec<FileKey> = Vec::new();
    let mut add = |path: PathBuf| {
        if let Some(key) = read_file(path)
            && files.iter().all(|known| known.public != key.public)
        {
            files.push(key);
        }
        files.len()
    };
    let named = named_files(folder, host).into_iter().map(&mut add).last().unwrap_or(0);
    for name in USUAL {
        add(folder.join(name));
    }
    (files, named)
}

/// `None` for a file that is not there, or that is no key.
fn read_file(path: PathBuf) -> Option<FileKey> {
    match read_key(&path, None) {
        Ok(key) => Some(FileKey {
            public: key.public_key().clone(),
            private: Some(Arc::new(key)),
            path,
        }),
        Err(failure) if failure.kind == FailureKind::KeyLocked => {
            let public = public_part(&path)?;
            let private = None;
            Some(FileKey { path, public, private })
        }
        Err(_) => None,
    }
}

/// Of a key with a passphrase: it can be read without, in the file itself or in the one beside it.
fn public_part(path: &Path) -> Option<PublicKey> {
    let text = Zeroizing::new(std::fs::read_to_string(path).ok()?);
    if let Ok(key) = PrivateKey::from_openssh(text.as_str()) {
        return Some(key.public_key().clone());
    }
    let mut beside = path.as_os_str().to_owned();
    beside.push(".pub");
    PublicKey::from_openssh(std::fs::read_to_string(beside).ok()?.trim()).ok()
}

/// The key files of `config` for this server.
fn named_files(folder: &Path, host: &str) -> Vec<PathBuf> {
    let file = folder.join("config");
    if !std::fs::metadata(&file).is_ok_and(|about| about.is_file() && about.len() <= MAX_CONFIG) {
        return Vec::new();
    }
    let text = std::fs::read_to_string(file).unwrap_or_default();
    let names = identity_files(&text, host);
    names.iter().filter_map(|name| place(name, folder, host)).collect()
}

/// What `IdentityFile` says in the sections for this server: by the name it has there, or by its address, since the user
/// may have saved either. `Match` and `Include` are left out.
fn identity_files(config: &str, host: &str) -> Vec<String> {
    #[derive(Default)]
    struct Section {
        applies: bool,
        files: Vec<String>,
    }
    let mut sections = vec![Section {
        applies: true,
        files: Vec::new(),
    }];
    for line in config.lines().map(str::trim) {
        let Some((key, value)) = line.split_once(|c: char| c.is_whitespace() || c == '=') else {
            continue;
        };
        let value = value.trim_start_matches(|c: char| c.is_whitespace() || c == '=').trim();
        let section = match key.to_ascii_lowercase().as_str() {
            "host" => Section {
                applies: names(value, host),
                files: Vec::new(),
            },
            "match" => Section::default(),
            "hostname" => {
                if let Some(section) = sections.last_mut().filter(|_| value.eq_ignore_ascii_case(host)) {
                    section.applies = true;
                }
                continue;
            }
            "identityfile" => {
                if let Some(section) = sections.last_mut() {
                    section.files.push(value.trim_matches('"').to_owned());
                }
                continue;
            }
            _ => continue,
        };
        sections.push(section);
    }
    let applies = sections.into_iter().filter(|section| section.applies);
    applies.flat_map(|section| section.files).collect()
}

/// Whether the patterns after `Host` stand for this one.
fn names(patterns: &str, host: &str) -> bool {
    let host = host.to_lowercase();
    let mut found = false;
    for pattern in patterns.split_whitespace() {
        let pattern = pattern.trim_matches('"').to_lowercase();
        match pattern.strip_prefix('!') {
            Some(not) if fits(not.as_bytes(), host.as_bytes()) => return false,
            Some(_) => {}
            None => found |= fits(pattern.as_bytes(), host.as_bytes()),
        }
    }
    found
}

/// `*` and `?` as in file names. Without recursion: a pattern with many stars must not take long.
fn fits(pattern: &[u8], text: &[u8]) -> bool {
    let (mut at, mut from) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while from < text.len() {
        match pattern.get(at) {
            Some(b'*') => {
                star = Some((at, from));
                at += 1;
            }
            Some(byte) if *byte == b'?' || *byte == text[from] => (at, from) = (at + 1, from + 1),
            _ => {
                let Some((place, taken)) = star else { return false };
                star = Some((place, taken + 1));
                (at, from) = (place + 1, taken + 1);
            }
        }
    }
    pattern[at..].iter().all(|byte| *byte == b'*')
}

/// `folder`: `.ssh`. `None` for what only `ssh` can work out.
fn place(name: &str, folder: &Path, host: &str) -> Option<PathBuf> {
    let home = folder.parent()?;
    if name.eq_ignore_ascii_case("none") {
        return None;
    }
    let name = name.replace("%d", &home.to_string_lossy()).replace("%h", host);
    if name.contains('%') {
        return None;
    }
    Some(match name.strip_prefix("~/").or_else(|| name.strip_prefix("~\\")) {
        Some(rest) => home.join(rest),
        None => home.join(name),
    })
}

/// Whether the server would accept this key. An agent that is gone cannot sign, and is only asked to for a key the server
/// knows.
async fn is_wanted(
    handle: &mut Handle<Client>,
    username: &str,
    key: PublicKey,
    hash: Option<HashAlg>,
) -> Result<(), Said> {
    let hash = hash.filter(|_| key.algorithm().is_rsa());
    let mut nobody = AgentClient::connect(tokio::io::duplex(1).0);
    match handle
        .authenticate_publickey_with(username, key, hash, &mut nobody)
        .await
    {
        Ok(result) => Err(result.into()),
        Err(_) => Ok(()),
    }
}

/// One after the other: those named for this server, those of the agent, then the usual ones.
pub(crate) async fn sign_in(
    handle: &mut Handle<Client>,
    username: &str,
    own: Own,
    left: &MethodSet,
    events: &mpsc::UnboundedSender<Event>,
) -> Result<Said, Failure> {
    let mut last = Said::No {
        left: left.clone(),
        partly: false,
    };
    if !left.contains(&MethodKind::PublicKey) {
        return Ok(last);
    }
    let hash = handle.best_supported_rsa_hash().await?.flatten();
    let hash = hash.or(Some(HashAlg::Sha512));
    let Own { files, named, agent } = own;
    let (mut agent, held) = agent.map_or((None, Vec::new()), |(agent, keys)| (Some(agent), keys));
    let mut files = files.into_iter();
    let first: Vec<_> = files.by_ref().take(named).map(Key::File).collect();
    let keys = first
        .into_iter()
        .chain(held.into_iter().map(Key::Agent))
        .chain(files.map(Key::File));
    let mut tried: Vec<PublicKey> = Vec::new();
    for key in keys {
        let public = match &key {
            Key::File(file) => &file.public,
            Key::Agent(public) => public,
        };
        // The agent often holds what is in the files.
        if tried.iter().any(|known| known.key_data() == public.key_data()) {
            continue;
        }
        if tried.len() == MAX_KEYS || handle.is_closed() {
            break;
        }
        tried.push(public.clone());
        let said = match (key, &mut agent) {
            (Key::File(file), _) => with_file(handle, username, file, hash, events).await?,
            (Key::Agent(public), Some(agent)) => with_agent_key(handle, username, agent, public, hash).await,
            (Key::Agent(_), None) => None,
        };
        last = said.unwrap_or(last);
        if !matches!(last, Said::No { partly: false, .. }) {
            break;
        }
    }
    Ok(last)
}

enum Key {
    File(FileKey),
    Agent(PublicKey),
}

/// `None`: it was not tried to the end.
async fn with_file(
    handle: &mut Handle<Client>,
    username: &str,
    file: FileKey,
    hash: Option<HashAlg>,
    events: &mpsc::UnboundedSender<Event>,
) -> Result<Option<Said>, Failure> {
    let key = match file.private {
        Some(key) => key,
        None => {
            // Nobody is asked for the passphrase of a key that the server does not know.
            if let Err(said) = is_wanted(handle, username, file.public, hash).await {
                return Ok(Some(said));
            }
            alive(handle)?;
            let Some(key) = unlocked(&file.path, events).await? else {
                return Ok(None);
            };
            alive(handle)?;
            Arc::new(key)
        }
    };
    let key = PrivateKeyWithHashAlg::new(key, hash);
    Ok(Some(handle.authenticate_publickey(username, key).await?.into()))
}

/// `None`: the user goes on without it.
async fn unlocked(path: &Path, events: &mpsc::UnboundedSender<Event>) -> Result<Option<PrivateKey>, Failure> {
    let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
    for attempt in 0..MAX_PASSPHRASES {
        let asked = Questions {
            questions: vec![Question {
                text: String::new(),
                visible: false,
            }],
            passphrase: Some(Passphrase {
                key: name.clone(),
                again: attempt > 0,
            }),
            ..Questions::default()
        };
        let given = ask(asked, events).await?.pop().unwrap_or_default();
        if given.is_empty() {
            return Ok(None);
        }
        let path = path.to_owned();
        let read = tokio::task::spawn_blocking(move || read_key(&path, Some(given.as_str())));
        if let Ok(Ok(key)) = read.await {
            return Ok(Some(key));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_configuration_names_the_key_of_a_server() {
        let config = "IdentityFile ~/.ssh/everywhere\n\
            # A comment\n\
            Host web web-*\n  HostName 192.0.2.4\n  IdentityFile \"~/.ssh/web key\"\n\
            Match user root\n  IdentityFile ~/.ssh/never\n\
            host=* !db.example\n\tidentityfile = ~/.ssh/most\n\
            Host db.example\n  IdentityFile C:\\keys\\db\n";
        for (host, expected) in [
            ("web", &["~/.ssh/everywhere", "~/.ssh/web key", "~/.ssh/most"][..]),
            ("WEB-2", &["~/.ssh/everywhere", "~/.ssh/web key", "~/.ssh/most"]),
            // Saved by its address.
            ("192.0.2.4", &["~/.ssh/everywhere", "~/.ssh/web key", "~/.ssh/most"]),
            ("db.example", &["~/.ssh/everywhere", "C:\\keys\\db"]),
        ] {
            assert_eq!(identity_files(config, host), expected, "{host}");
        }
    }

    #[test]
    fn patterns_are_those_of_file_names() {
        for (pattern, text, expected) in [
            ("*", "", true),
            ("*.example", "srv.example", true),
            ("*.example", "srv.example.net", false),
            ("srv-?", "srv-1", true),
            ("srv-?", "srv-", false),
            ("a*b*c", "axxbyybzzc", true),
            ("a", "ab", false),
        ] {
            assert_eq!(fits(pattern.as_bytes(), text.as_bytes()), expected, "{pattern} {text}");
        }
    }

    #[test]
    fn names_are_relative_to_the_folder_of_the_user() {
        let folder = Path::new("home").join(".ssh");
        let at = |name: &str| place(name, &folder, "srv.example");
        assert_eq!(at("~/.ssh/a"), Some(Path::new("home").join(".ssh/a")));
        assert_eq!(at("%d/keys/%h"), Some(Path::new("home").join("home/keys/srv.example")));
        assert_eq!(at("~/.ssh/%r"), None);
        assert_eq!(at("none"), None);
    }
}
