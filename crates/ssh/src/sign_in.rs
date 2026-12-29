//! Who the user is: a password, a key or the agent, and the questions of the server.

use std::{path::Path, sync::Arc, time::Duration};

use russh::{
    MethodKind, MethodSet,
    client::{AuthResult, Handle, KeyboardInteractiveAuthResponse as Reply},
    keys::{
        self, PrivateKey, PrivateKeyWithHashAlg,
        agent::{
            AgentIdentity,
            client::{AgentClient, AgentStream},
        },
        decode_secret_key,
    },
};
use tokio::{
    sync::{mpsc, oneshot},
    time::timeout,
};
use zeroize::Zeroizing;

use crate::{
    Event, Failure, FailureKind, Question, Questions, SignIn,
    own::{self, Own},
    session::{ANSWERS_IN, Client},
};

/// No key file is larger.
const MAX_KEY: u64 = 64 * 1024;
/// A server gives up after about six tries.
const MAX_AGENT_KEYS: usize = 5;
/// Rounds of questions, and questions in one of them.
const MAX_ROUNDS: usize = 10;
const MAX_QUESTIONS: usize = 8;
/// To say who it is. Signing may wait for the user.
const AGENT_ANSWERS_IN: Duration = Duration::from_secs(5);

pub(crate) type Agent = AgentClient<Box<dyn AgentStream + Send + Unpin>>;

pub(crate) enum Identity {
    Password(Zeroizing<String>),
    Key(Arc<PrivateKey>),
    Agent(Agent, Vec<AgentIdentity>),
    Own(Own),
}

pub(crate) async fn prepare(sign_in: SignIn, host: &str) -> Result<Identity, Failure> {
    match sign_in {
        SignIn::Own(keys) => Ok(Identity::Own(own::prepare(keys, host).await?)),
        SignIn::Password(password) => Ok(Identity::Password(password)),
        SignIn::Key { file, passphrase } => {
            // Making a key out of a passphrase is slow on purpose, and the file may be on a server.
            let read = move || read_key(&file, passphrase.as_ref().map(|text| text.as_str()));
            let key = tokio::task::spawn_blocking(read).await;
            let key = key.map_err(|_| Failure::new(FailureKind::KeyFile, "the key could not be read"))??;
            Ok(Identity::Key(Arc::new(key)))
        }
        SignIn::Agent => {
            let failure = |detail: String| Failure::new(FailureKind::Agent, detail);
            let (agent, keys) = agent().await.map_err(|error| failure(error.to_string()))?;
            if keys.is_empty() {
                return Err(failure("the agent holds no key".into()));
            }
            Ok(Identity::Agent(agent, keys))
        }
    }
}

pub(crate) fn read_key(file: &Path, passphrase: Option<&str>) -> Result<PrivateKey, Failure> {
    // Never the path, nor a line of the file.
    let unreadable = |error: std::io::Error| Failure::new(FailureKind::KeyFile, error.kind().to_string());
    let about = std::fs::metadata(file).map_err(unreadable)?;
    if !about.is_file() || about.len() > MAX_KEY {
        return Err(Failure::new(FailureKind::KeyFile, "this is not a private key"));
    }
    let text = Zeroizing::new(std::fs::read_to_string(file).map_err(unreadable)?);
    let passphrase = passphrase.filter(|text| !text.is_empty());
    match decode_secret_key(&text, None) {
        Ok(key) if !key.is_encrypted() => Ok(key),
        // Its errors do not always tell a key with a passphrase from a broken one.
        _ if has_passphrase(&text) => match passphrase {
            None => Err(Failure::new(FailureKind::KeyLocked, "the key has a passphrase")),
            Some(passphrase) => decode_secret_key(&text, Some(passphrase))
                .map_err(|_| Failure::new(FailureKind::KeyLocked, "the passphrase does not open the key")),
        },
        _ => Err(Failure::new(FailureKind::KeyFile, "this is not a private key")),
    }
}

fn has_passphrase(text: &str) -> bool {
    if text.starts_with("PuTTY-User-Key-File-") {
        let encryption = text.lines().find_map(|line| line.strip_prefix("Encryption:"));
        return encryption.is_some_and(|kind| kind.trim() != "none");
    }
    if text.contains("ENCRYPTED") {
        return true;
    }
    PrivateKey::from_openssh(text).is_ok_and(|key| key.is_encrypted())
}

async fn keys_of(mut agent: Agent) -> Result<(Agent, Vec<AgentIdentity>), keys::Error> {
    let keys = timeout(AGENT_ANSWERS_IN, agent.request_identities()).await;
    let keys = keys.map_err(|_| keys::Error::AgentFailure)??;
    Ok((agent, keys))
}

pub(crate) async fn agent() -> Result<(Agent, Vec<AgentIdentity>), keys::Error> {
    #[cfg(windows)]
    {
        // That of Windows, then Pageant. The first one with a key.
        const PIPE: &str = r"\\.\pipe\openssh-ssh-agent";
        let mut windows = Err(keys::Error::AgentFailure);
        // The library waits as long as the pipe is busy.
        if let Ok(Ok(agent)) = timeout(AGENT_ANSWERS_IN, AgentClient::connect_named_pipe(PIPE)).await {
            windows = keys_of(agent.dynamic()).await;
            if windows.as_ref().is_ok_and(|(_, keys)| !keys.is_empty()) {
                return windows;
            }
        }
        match timeout(AGENT_ANSWERS_IN, AgentClient::connect_pageant()).await {
            Ok(Ok(agent)) => keys_of(agent.dynamic()).await,
            _ => windows,
        }
    }
    #[cfg(unix)]
    {
        keys_of(AgentClient::connect_env().await?.dynamic()).await
    }
}

/// What the server said to one try.
pub(crate) enum Said {
    Yes,
    /// It wants more, or something else. `partly`: this one was right.
    No {
        left: MethodSet,
        partly: bool,
    },
}

impl From<AuthResult> for Said {
    fn from(result: AuthResult) -> Self {
        match result {
            AuthResult::Success => Self::Yes,
            AuthResult::Failure {
                remaining_methods,
                partial_success,
            } => Self::No {
                left: remaining_methods,
                partly: partial_success,
            },
        }
    }
}

pub(crate) async fn authenticate(
    handle: &mut Handle<Client>,
    username: &str,
    identity: Identity,
    events: &mpsc::UnboundedSender<Event>,
) -> Result<(), Failure> {
    // Tells what the server accepts, and signs in where nothing is asked.
    let said = timeout(ANSWERS_IN, handle.authenticate_none(username)).await;
    let said = said.map_err(|_| Failure::new(FailureKind::Lost, "the server does not answer"))??;
    let Said::No { left, .. } = said.into() else {
        return Ok(());
    };
    alive(handle)?;
    let refused = match identity {
        Identity::Password(_) => FailureKind::SignIn,
        Identity::Key(_) | Identity::Agent(..) => FailureKind::KeyRefused,
        Identity::Own(_) => FailureKind::NoKey,
    };
    let mut said = match identity {
        Identity::Password(password) => with_password(handle, username, password, &left, events).await?,
        Identity::Key(key) => {
            let hash = handle
                .best_supported_rsa_hash()
                .await?
                .flatten()
                .or(Some(keys::HashAlg::Sha512));
            let key = PrivateKeyWithHashAlg::new(key, hash);
            handle.authenticate_publickey(username, key).await?.into()
        }
        Identity::Agent(agent, keys) => with_agent(handle, username, agent, keys).await?,
        Identity::Own(own) => own::sign_in(handle, username, own, &left, events).await?,
    };
    // A second proof, such as a code.
    for _ in 0..MAX_ROUNDS {
        match said {
            Said::Yes => return Ok(()),
            Said::No { left, partly: true } if left.contains(&MethodKind::KeyboardInteractive) => {
                said = with_questions(handle, username, None, events).await?;
            }
            Said::No { left, partly: true } if left.contains(&MethodKind::Password) => {
                said = with_asked_password(handle, username, events).await?;
            }
            Said::No { left, .. } => {
                // Some servers close after too many keys. Another way may still do.
                if refused != FailureKind::NoKey {
                    alive(handle)?;
                }
                let left: Vec<&str> = left.iter().map(Into::into).collect();
                let detail = format!("refused by the server, which accepts: {}", left.join(", "));
                return Err(Failure::new(refused, detail));
            }
        }
    }
    Err(Failure::new(refused, "the server asks without end"))
}

/// The library reports a connection that was cut as a refusal.
pub(crate) fn alive(handle: &Handle<Client>) -> Result<(), Failure> {
    if handle.is_closed() {
        return Err(Failure::new(
            FailureKind::Lost,
            "closed by the server during the sign-in",
        ));
    }
    Ok(())
}

async fn with_password(
    handle: &mut Handle<Client>,
    username: &str,
    password: Zeroizing<String>,
    left: &MethodSet,
    events: &mpsc::UnboundedSender<Event>,
) -> Result<Said, Failure> {
    if left.contains(&MethodKind::Password) {
        return Ok(handle.authenticate_password(username, password.as_str()).await?.into());
    }
    if left.contains(&MethodKind::KeyboardInteractive) {
        return with_questions(handle, username, Some(password), events).await;
    }
    Ok(Said::No {
        left: left.clone(),
        partly: false,
    })
}

async fn with_asked_password(
    handle: &mut Handle<Client>,
    username: &str,
    events: &mpsc::UnboundedSender<Event>,
) -> Result<Said, Failure> {
    let asked = Questions {
        questions: vec![Question {
            text: String::new(),
            visible: false,
        }],
        ..Questions::default()
    };
    let password = ask(asked, events).await?.pop().unwrap_or_default();
    Ok(handle.authenticate_password(username, password.as_str()).await?.into())
}

/// `password`: the answer to the first question that hides what is typed.
async fn with_questions(
    handle: &mut Handle<Client>,
    username: &str,
    mut password: Option<Zeroizing<String>>,
    events: &mpsc::UnboundedSender<Event>,
) -> Result<Said, Failure> {
    let mut reply = handle.authenticate_keyboard_interactive_start(username, None).await?;
    for _ in 0..MAX_ROUNDS {
        let (name, instructions, prompts) = match reply {
            Reply::Success => return Ok(Said::Yes),
            Reply::Failure {
                remaining_methods,
                partial_success,
            } => {
                return Ok(Said::No {
                    left: remaining_methods,
                    partly: partial_success,
                });
            }
            Reply::InfoRequest {
                name,
                instructions,
                prompts,
            } => (name, instructions, prompts),
        };
        if prompts.len() > MAX_QUESTIONS {
            return Err(Failure::new(
                FailureKind::Protocol,
                "the server asks too many questions",
            ));
        }
        let answers = match &prompts[..] {
            // Some servers only say something.
            [] => Vec::new(),
            [only] if !only.echo && password.is_some() => password.take().into_iter().collect(),
            _ => {
                let questions = prompts.iter().map(|prompt| Question {
                    text: clean(&prompt.prompt),
                    visible: prompt.echo,
                });
                let asked = Questions {
                    title: clean(&name),
                    text: clean(&instructions),
                    questions: questions.collect(),
                    passphrase: None,
                };
                ask(asked, events).await?
            }
        };
        let answers = answers.iter().map(|answer| answer.to_string()).collect();
        reply = handle.authenticate_keyboard_interactive_respond(answers).await?;
    }
    Err(Failure::new(FailureKind::Protocol, "the server asks without end"))
}

/// Text of the server for a window of ours.
fn clean(text: &str) -> String {
    const MAX: usize = 500;
    let kept = text.chars().filter(|c| !c.is_control() || *c == '\n');
    kept.take(MAX).collect::<String>().trim().to_owned()
}

pub(crate) async fn ask(
    asked: Questions,
    events: &mpsc::UnboundedSender<Event>,
) -> Result<Vec<Zeroizing<String>>, Failure> {
    let count = asked.questions.len();
    let (reply, answers) = oneshot::channel();
    _ = events.send(Event::Questions { asked, reply });
    match answers.await {
        Ok(answers) if answers.len() == count => Ok(answers),
        _ => Err(Failure::new(FailureKind::SignIn, "the questions were not answered")),
    }
}

/// `None`: the agent did not want to sign. No reason to stop: another key may do.
pub(crate) async fn with_agent_key(
    handle: &mut Handle<Client>,
    username: &str,
    agent: &mut Agent,
    key: keys::PublicKey,
    hash: Option<keys::HashAlg>,
) -> Option<Said> {
    let hash = hash.filter(|_| key.algorithm().is_rsa());
    let result = handle.authenticate_publickey_with(username, key, hash, agent).await;
    result
        .inspect_err(|error| log::warn!("the agent does not sign: {error}"))
        .ok()
        .map(Into::into)
}

async fn with_agent(
    handle: &mut Handle<Client>,
    username: &str,
    mut agent: Agent,
    keys: Vec<AgentIdentity>,
) -> Result<Said, Failure> {
    let hash = handle
        .best_supported_rsa_hash()
        .await?
        .flatten()
        .or(Some(keys::HashAlg::Sha512));
    let mut last = Said::No {
        left: MethodSet::empty(),
        partly: false,
    };
    let keys = keys.into_iter().filter_map(|identity| match identity {
        AgentIdentity::PublicKey { key, .. } => Some(key),
        AgentIdentity::Certificate { .. } => None,
    });
    for key in keys.take(MAX_AGENT_KEYS) {
        alive(handle)?;
        last = with_agent_key(handle, username, &mut agent, key, hash)
            .await
            .unwrap_or(last);
        if !matches!(last, Said::No { partly: false, .. }) {
            break;
        }
    }
    Ok(last)
}

#[cfg(test)]
mod tests {
    use russh::{
        client::connect_stream,
        keys::{Algorithm, agent::server::serve, key::safe_rng},
    };
    use test_server::{
        USERNAME,
        ssh::{Accepts, SshServer},
    };

    use super::*;
    use crate::{
        Size, Terminal,
        session::{Met, config},
    };

    /// An agent of this test, never the one of the computer.
    async fn agent_with(keys: &[&PrivateKey]) -> Agent {
        let (near, far) = tokio::io::duplex(64 * 1024);
        let connections = futures_lite::stream::iter([Ok(far)]);
        tokio::spawn(serve(connections, ()));
        let mut agent = AgentClient::connect(near).dynamic();
        for key in keys {
            agent.add_identity(key, &[]).await.unwrap();
        }
        agent
    }

    #[tokio::test]
    async fn the_keys_of_an_agent_are_tried_one_after_the_other() {
        let [right, wrong] = std::array::from_fn(|_| PrivateKey::random(&mut safe_rng(), Algorithm::Ed25519).unwrap());
        let public = right.public_key().to_openssh().unwrap();
        let server = SshServer::start(Accepts::Key, Some(&public)).unwrap();
        for (held, expected) in [
            (vec![&wrong, &right], None),
            (vec![&wrong], Some(FailureKind::KeyRefused)),
        ] {
            let (agent, keys) = keys_of(agent_with(&held).await).await.unwrap();
            assert_eq!(keys.len(), held.len());
            let (events, mut received) = mpsc::unbounded_channel();
            tokio::spawn(async move {
                while let Some(event) = received.recv().await {
                    if let Event::HostKey { reply, .. } = event {
                        _ = reply.send(true);
                    }
                }
            });
            let client = Client {
                events: events.clone(),
                terminal: Terminal::new(Size::default()),
                shown: 0,
                met: tokio::sync::watch::channel(Met::No).0,
            };
            let stream = tokio::net::TcpStream::connect(server.address()).await.unwrap();
            let mut handle = connect_stream(Arc::new(config()), stream, client).await.unwrap();
            let result = authenticate(&mut handle, USERNAME, Identity::Agent(agent, keys), &events).await;
            assert_eq!(result.err().map(|failure| failure.kind), expected);
        }
    }
}
