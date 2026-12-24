//! The keyring of the desktop (Secret Service): GNOME Keyring, KWallet, KeePassXC... Without one, nothing is saved.
//!
//! The windows call these functions, so none of them waits for the user. When the desktop has to ask for the password of
//! the keyring, a thread waits for the answer.

use std::{
    collections::HashMap,
    future::Future,
    sync::{
        Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use async_io::Timer;
use oo7::{
    dbus::{Collection, Service},
    zbus,
};
use zeroize::Zeroizing;

use crate::{Kind, Saved, target};

const APPLICATION: &str = "rusty-rdc";
const USERNAME: &str = "username";
/// The program with the keyring runs on this computer.
const PATIENCE: Duration = Duration::from_secs(if cfg!(test) { 60 } else { 4 });
/// Before a keyring that did not answer is asked again.
const REST: Duration = Duration::from_secs(60);

static MAY_ASK: AtomicBool = AtomicBool::new(true);
static QUESTION: Mutex<Option<Question>> = Mutex::new(None);
/// Held during each access, so that they come one after the other.
static SILENT_SINCE: Mutex<Option<Instant>> = Mutex::new(None);

/// About the password of the keyring.
#[derive(Default)]
struct Question {
    /// The desktop asks now.
    open: bool,
    refused: bool,
    /// What to save once the keyring is open, by target.
    waiting: HashMap<String, (String, Zeroizing<String>)>,
}

/// Never hold it during an access to the keyring.
fn question() -> MutexGuard<'static, Option<Question>> {
    QUESTION.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The newest word on `target` is another one now.
fn forget_waiting(target: &str) {
    if let Some(question) = &mut *question() {
        question.waiting.remove(target);
    }
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("keyring: {0}")]
    Keyring(#[from] oo7::dbus::Error),
    #[error("the keyring is locked")]
    Locked,
    #[error("the keyring does not answer")]
    Silent,
    #[error("this name cannot be saved")]
    BadName,
}

/// For a screen that shows only our windows: nobody would see the question.
pub fn never_ask() {
    MAY_ASK.store(false, Ordering::Relaxed);
}

/// Waits, but not for ever.
fn wait<T>(work: impl Future<Output = Result<T, Error>>) -> Result<T, Error> {
    let mut silent = SILENT_SINCE.lock().unwrap_or_else(PoisonError::into_inner);
    if silent.is_some_and(|since| since.elapsed() < REST) {
        return Err(Error::Silent);
    }
    let result = async_io::block_on(futures_lite::future::or(work, async {
        Timer::after(PATIENCE).await;
        Err(Error::Silent)
    }));
    *silent = matches!(result, Err(Error::Silent)).then(Instant::now);
    result
}

/// No program here keeps passwords, so none is kept.
fn is_absent(error: &Error) -> bool {
    use oo7::dbus::{Error as Dbus, ServiceError};
    let Error::Keyring(Dbus::ZBus(error) | Dbus::Service(ServiceError::ZBus(error))) = error else {
        return false;
    };
    match error {
        zbus::Error::Address(_) | zbus::Error::InputOutput(_) | zbus::Error::Connection(..) => true,
        zbus::Error::MethodError(name, ..) => name.as_str() == "org.freedesktop.DBus.Error.ServiceUnknown",
        zbus::Error::FDO(error) => matches!(**error, zbus::fdo::Error::ServiceUnknown(_)),
        _ => false,
    }
}

/// What finds an item again.
fn attributes(target: &str) -> HashMap<&'static str, &str> {
    HashMap::from([("application", APPLICATION), ("target", target)])
}

/// Where the user keeps passwords. A new user has no such place yet.
async fn collection() -> Result<Option<Collection>, Error> {
    Ok(Service::new().await?.with_alias(Service::DEFAULT_COLLECTION).await?)
}

async fn write(collection: &Collection, target: &str, username: &str, password: &str) -> Result<(), Error> {
    // One for each target, whatever the user name was.
    remove(collection, target).await?;
    let mut attributes = attributes(target);
    attributes.insert(USERNAME, username);
    let secret = oo7::Secret::text(password);
    collection.create_item(target, &attributes, secret, true, None).await?;
    Ok(())
}

async fn remove(collection: &Collection, target: &str) -> Result<(), Error> {
    for item in collection.search_items(&attributes(target)).await? {
        item.delete(None).await?;
    }
    Ok(())
}

/// Opens the keyring in the background, then saves what waits for it. One question at a time.
fn ask(save: Option<(&str, &str, &str)>) -> Result<(), Error> {
    if !MAY_ASK.load(Ordering::Relaxed) {
        return Err(Error::Locked);
    }
    let mut state = question();
    let question = state.get_or_insert_default();
    // After a refusal only something to save brings the question back.
    if save.is_none() && (question.open || question.refused) {
        return Err(Error::Locked);
    }
    if let Some((target, username, password)) = save {
        let sign_in = (username.to_owned(), password.to_owned().into());
        question.waiting.insert(target.to_owned(), sign_in);
    }
    if question.open {
        return Ok(());
    }
    let started = std::thread::Builder::new().name("keyring".into()).spawn(open_and_save);
    question.open = started.is_ok();
    if started.is_err() {
        question.waiting.clear();
    }
    started.map(drop).map_err(|_| Error::Locked)
}

fn open_and_save() {
    let opened = async_io::block_on(async {
        let collection = Service::new().await?.default_collection().await?;
        collection.unlock(None).await?;
        Ok::<_, Error>(collection)
    });
    let result = opened.and_then(|collection| {
        while wait(save_one(&collection))? {}
        Ok(())
    });
    if let Err(error) = result {
        log::warn!("the keyring stays closed, nothing is saved: {error}");
        *question() = Some(Question {
            refused: true,
            ..Question::default()
        });
    }
}

/// Taken only here, during an access: what is deleted or replaced before is gone, and what comes after waits its turn.
async fn save_one(collection: &Collection) -> Result<bool, Error> {
    let next = {
        let mut state = question();
        let waiting = &mut state.get_or_insert_default().waiting;
        let target = waiting.keys().next().cloned();
        let next = target.and_then(|target| waiting.remove_entry(&target));
        if next.is_none() {
            *state = None;
        }
        next
    };
    let Some((target, (username, password))) = next else {
        return Ok(false);
    };
    write(collection, &target, &username, &password).await?;
    Ok(true)
}

/// `host` may carry a port, which is ignored. Case does not matter.
pub fn load(kind: Kind, host: &str) -> Result<Option<Saved>, Error> {
    let Some(target) = target(kind, host) else {
        return Ok(None);
    };
    if let Some((username, password)) = question().as_ref().and_then(|question| question.waiting.get(&target)) {
        return Ok(Some(Saved {
            username: username.clone(),
            password: password.clone(),
        }));
    }
    let loaded = wait(async {
        let Some(collection) = collection().await? else {
            return Ok(None);
        };
        let items = collection.search_items(&attributes(&target)).await?;
        let Some(item) = items.first() else { return Ok(None) };
        if item.is_locked().await? {
            return Err(Error::Locked);
        }
        let username = item.attributes().await?.remove(USERNAME).unwrap_or_default();
        let secret = item.secret().await?;
        // Of our own making, so it is always text.
        let password = String::from_utf8_lossy(secret.as_bytes()).into_owned();
        Ok(Some(Saved {
            username,
            password: Zeroizing::new(password),
        }))
    });
    if matches!(loaded, Err(Error::Locked)) {
        // For the next time.
        _ = ask(None);
    }
    if loaded.as_ref().is_err_and(is_absent) {
        return Ok(None);
    }
    loaded
}

/// With a closed keyring it succeeds before the user has opened it.
pub fn save(kind: Kind, host: &str, username: &str, password: &str) -> Result<(), Error> {
    let target = target(kind, host).filter(|_| !username.contains('\0'));
    let target = target.ok_or(Error::BadName)?;
    forget_waiting(&target);
    let saved = wait(async {
        match collection().await? {
            Some(collection) if !collection.is_locked().await? => write(&collection, &target, username, password).await,
            _ => Err(Error::Locked),
        }
    });
    match saved {
        Err(Error::Locked) => ask(Some((&target, username, password))),
        saved => saved,
    }
}

/// Succeeds when nothing was saved.
pub fn delete(kind: Kind, host: &str) -> Result<(), Error> {
    let Some(target) = target(kind, host) else {
        return Ok(());
    };
    forget_waiting(&target);
    let deleted = wait(async {
        let Some(collection) = collection().await? else {
            return Ok(());
        };
        if collection.is_locked().await? {
            let nothing = collection.search_items(&attributes(&target)).await?.is_empty();
            return if nothing { Ok(()) } else { Err(Error::Locked) };
        }
        remove(&collection, &target).await
    });
    if matches!(deleted, Err(Error::Locked)) {
        _ = ask(None);
    }
    if deleted.as_ref().is_err_and(is_absent) {
        return Ok(());
    }
    deleted
}

/// There is no mstsc here.
pub fn mstsc_username(_: &str) -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a bus without any keyring answers, both ways.
    #[test]
    fn no_keyring_is_no_error() {
        let unknown = || zbus::Error::from(zbus::fdo::Error::ServiceUnknown("org.freedesktop.secrets".into()));
        let service = oo7::dbus::ServiceError::ZBus(unknown());
        assert!(is_absent(&Error::Keyring(unknown().into())));
        assert!(is_absent(&Error::Keyring(service.into())));
        assert!(!is_absent(&Error::Locked));
    }

    #[test]
    fn what_waits_is_the_newest_and_can_be_forgotten() {
        let target = "RustyRDC/saved/waiting-test";
        let mut state = question();
        let waiting = &mut state.get_or_insert_default().waiting;
        waiting.insert(target.into(), ("alice".into(), "one".to_owned().into()));
        drop(state);
        let saved = load(Kind::Saved, "waiting-test").unwrap().unwrap();
        assert_eq!((saved.username.as_str(), saved.password.as_str()), ("alice", "one"));
        delete(Kind::Saved, "waiting-test").unwrap();
        assert!(load(Kind::Saved, "waiting-test").unwrap().is_none());
    }
}
