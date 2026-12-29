//! Modal windows. Each opens above `owner` (an HWND, 0 for none), disables it, and calls back exactly once:
//! `None` when cancelled or closed.

mod ask;
mod audio;
mod certificate;
mod drives;
mod format;
mod frame;
mod gateway;
mod group;
mod host_key;
mod import;
mod message;
mod native;
mod parts;
mod progress;
mod resources;
mod server;
mod sign_in;
mod usage;

use engine::{CertificateInfo, CertificateReply, Failure, SignIn};
use gpui_kit::*;
use rdpfile::{AudioCapture, AudioPlayback, AudioQuality, Drives, Gateway, Group, Server};
use tokio::sync::oneshot;
use ui_kit::{i18n::tr, tile::Picture};
use zeroize::Zeroizing;

use frame::{Closer, open};

pub type Done<T> = Box<dyn FnOnce(Option<T>, &mut App)>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AudioChoice {
    pub playback: AudioPlayback,
    pub capture: AudioCapture,
    pub quality: AudioQuality,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResourceChoice {
    pub smart_cards: bool,
    pub webauthn: bool,
    pub ports: bool,
    pub drives: Drives,
}

#[derive(Debug)]
pub struct SignInAnswer {
    pub sign_in: SignIn,
    pub remember: bool,
}

/// Questions for one sign-in, all at once.
#[derive(Clone, Debug, Default)]
pub struct Asked {
    pub heading: SharedString,
    /// May come from the server.
    pub text: SharedString,
    pub fields: Vec<AskedField>,
    /// The caption of a box to tick, where the answers can be kept.
    pub remember: Option<&'static str>,
    /// Below, such as what was wrong with the last answer.
    pub remark: SharedString,
}

#[derive(Clone, Debug, Default)]
pub struct AskedField {
    /// `&` marks its access key.
    pub caption: String,
    /// Not a secret.
    pub visible: bool,
    pub required: bool,
    pub value: String,
}

/// One answer for each field.
pub struct AskAnswer {
    pub answers: Vec<Zeroizing<String>>,
    pub remember: bool,
}

/// What an SSH server proves to be.
#[derive(Clone, Debug)]
pub struct HostKeyQuestion {
    pub host: String,
    pub algorithm: String,
    pub fingerprint: String,
    /// The fingerprint accepted before, when it was another one.
    pub known: Option<String>,
}

#[derive(Debug)]
pub struct ServerAnswer {
    pub server: Server,
    /// A PNG file, when the user chose another picture.
    pub picture: Option<Vec<u8>>,
    pub password: PasswordChange,
    /// The user goes on with the settings the dialog does not have.
    pub more: bool,
}

/// A computer that can go in a group.
pub struct GroupEntry {
    pub server: Server,
    pub picture: Option<Picture>,
    /// The PNG file of the picture.
    pub file: Option<Vec<u8>>,
    pub chosen: bool,
}

#[derive(Debug)]
pub struct GroupAnswer {
    pub group: Group,
    /// Where to save it. `None`: connect to its computers.
    pub file: Option<std::path::PathBuf>,
}

/// The kind of file a saved server goes to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// One `.rrdp` for this many servers.
    Every(usize),
    /// `.rrdp`, with its name and its look.
    Rusty,
    /// `.rdp`, the settings alone.
    Windows,
}

/// A computer another program knows.
pub struct ImportEntry {
    pub server: Server,
    /// Saved here already.
    pub known: bool,
    pub chosen: bool,
}

pub enum PasswordChange {
    Keep,
    Replace(Zeroizing<String>),
    Delete,
}

impl std::fmt::Debug for PasswordChange {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Keep => "Keep",
            Self::Replace(_) => "Replace(..)",
            Self::Delete => "Delete",
        })
    }
}

/// A saved server, or a new one. `picture`: the one it has. `has_password`: one is saved for it; `None` for a server of
/// a file, which holds none.
pub fn server(
    owner: isize,
    server: Server,
    picture: Option<Picture>,
    has_password: Option<bool>,
    done: Done<ServerAnswer>,
    cx: &mut App,
) {
    open(
        Closer::new(owner, done),
        if has_password.is_some() {
            tr("Serveur enregistré", "Saved server")
        } else {
            tr("Serveur du fichier", "Server of the file")
        },
        server::WIDTH,
        move |closer, window, cx| server::ServerForm::new(server, picture, has_password, closer, window, cx),
        cx,
    );
}

/// `file`: the one the group comes from.
pub fn group(
    owner: isize,
    name: String,
    entries: Vec<GroupEntry>,
    file: Option<std::path::PathBuf>,
    done: Done<GroupAnswer>,
    cx: &mut App,
) {
    open(
        Closer::new(owner, done),
        tr("Groupe de serveurs", "Group of servers"),
        group::WIDTH,
        move |closer, window, cx| group::GroupForm::new(name, entries, file, closer, window, cx),
        cx,
    );
}

pub fn ask(owner: isize, title: &str, asked: Asked, done: Done<AskAnswer>, cx: &mut App) {
    open(
        Closer::new(owner, done),
        title,
        ask::WIDTH,
        move |closer, window, cx| ask::AskForm::new(asked, closer, window, cx),
        cx,
    );
}

/// `Some(())`: the user trusts it.
pub fn host_key(owner: isize, asked: HostKeyQuestion, done: Done<()>, cx: &mut App) {
    open(
        Closer::new(owner, done),
        "SSH",
        host_key::WIDTH,
        move |closer, _, _| host_key::HostKeyForm::new(asked, closer),
        cx,
    );
}

/// The first of `choices` is the recommended one.
pub fn format(owner: isize, choices: Vec<Format>, done: Done<Format>, cx: &mut App) {
    open(
        Closer::new(owner, done),
        tr("Enregistrer sous", "Save As"),
        format::WIDTH,
        move |closer, _, _| format::FormatForm::new(choices, closer),
        cx,
    );
}

/// `remarks`: what was left out. Answers with the chosen computers.
pub fn import(
    owner: isize,
    entries: Vec<ImportEntry>,
    remarks: Vec<SharedString>,
    done: Done<Vec<Server>>,
    cx: &mut App,
) {
    open(
        Closer::new(owner, done),
        tr("Importer des serveurs", "Import servers"),
        import::WIDTH,
        move |closer, _, _| import::ImportForm::new(entries, remarks, closer),
        cx,
    );
}

/// A name a file can have.
pub fn file_name(title: &str, extension: &str) -> String {
    let clean: String = title
        .chars()
        .map(|c| {
            if c.is_control() || r#"<>:"/\|?*"#.contains(c) {
                '_'
            } else {
                c
            }
        })
        .take(100)
        .collect();
    format!("{}.{extension}", clean.trim_matches([' ', '.']))
}

/// `retry`: the previous sign-in was refused.
pub fn sign_in(owner: isize, host: &str, username: &str, retry: bool, done: Done<SignInAnswer>, cx: &mut App) {
    let (host, username) = (host.to_owned(), username.to_owned());
    open(
        Closer::new(owner, done),
        if cfg!(windows) {
            tr("Sécurité Windows", "Windows Security")
        } else {
            "RUSTY-RDC"
        },
        sign_in::WIDTH,
        move |closer, window, cx| sign_in::SignInForm::new(host, username, retry, closer, window, cx),
        cx,
    );
}

/// The answer's `bool`: do not ask again for this computer.
pub fn certificate(owner: isize, info: CertificateInfo, done: Done<(CertificateReply, bool)>, cx: &mut App) {
    open(
        Closer::new(owner, done),
        parts::app_title(),
        certificate::WIDTH,
        move |closer, _, _| certificate::Certificate::new(info, closer),
        cx,
    );
}

pub fn audio(owner: isize, current: AudioChoice, done: Done<AudioChoice>, cx: &mut App) {
    open(
        Closer::new(owner, done),
        parts::app_title(),
        audio::WIDTH,
        move |closer, _, _| audio::Audio::new(current, closer),
        cx,
    );
}

/// `drives`: letter and label of each local drive.
pub fn resources(
    owner: isize,
    current: ResourceChoice,
    drives: Vec<(char, String)>,
    done: Done<ResourceChoice>,
    cx: &mut App,
) {
    open(
        Closer::new(owner, done),
        parts::app_title(),
        resources::WIDTH,
        move |closer, _, _| resources::Resources::new(current, drives, closer),
        cx,
    );
}

pub fn gateway(owner: isize, current: Gateway, done: Done<Gateway>, cx: &mut App) {
    open(
        Closer::new(owner, done),
        tr(
            "Paramètres du serveur de passerelle Bureau à distance",
            "RD Gateway Server Settings",
        ),
        gateway::WIDTH,
        move |closer, _, cx| gateway::GatewayForm::new(current, closer, cx),
        cx,
    );
}

pub fn failure(owner: isize, host: &str, failure: &Failure, done: Done<()>, cx: &mut App) {
    let text = message::explain(failure.kind).replace("{host}", host);
    show_failure(owner, parts::app_title(), text, failure.detail.clone(), done, cx);
}

pub fn ssh_failure(owner: isize, host: &str, failure: &ssh::Failure, done: Done<()>, cx: &mut App) {
    let text = message::explain_ssh(failure.kind).replace("{host}", host);
    show_failure(owner, "SSH", text, failure.detail.clone(), done, cx);
}

fn show_failure(owner: isize, title: &str, text: String, detail: String, done: Done<()>, cx: &mut App) {
    open(
        Closer::new(owner, done),
        title,
        message::FAILURE_WIDTH,
        move |closer, _, _| message::FailureMessage::new(text, detail, closer),
        cx,
    );
}

pub fn message(owner: isize, title: &str, text: &str, done: Done<()>, cx: &mut App) {
    let text = text.to_owned();
    open(
        Closer::new(owner, done),
        title,
        message::WIDTH,
        move |closer, _, _| message::Message::new(text, false, closer),
        cx,
    );
}

/// Yes or no; `Some(())` is yes.
pub fn confirm(owner: isize, title: &str, text: &str, done: Done<()>, cx: &mut App) {
    let text = text.to_owned();
    open(
        Closer::new(owner, done),
        title,
        message::WIDTH,
        move |closer, _, _| message::Message::new(text, true, closer),
        cx,
    );
}

/// "Connecting to ...". Dropping the handle closes it; `cancelled` runs when the user cancels.
pub struct Progress {
    _alive: oneshot::Sender<()>,
}

pub fn progress(owner: isize, host: &str, cancelled: Box<dyn FnOnce(&mut App)>, cx: &mut App) -> Progress {
    let host = host.to_owned();
    let (alive, dropped) = oneshot::channel();
    let done: Done<()> = Box::new(|finished, cx| {
        if finished.is_none() {
            cancelled(cx);
        }
    });
    open(
        Closer::new(owner, done),
        parts::app_title(),
        progress::WIDTH,
        move |closer, window, cx| progress::ProgressView::new(host, dropped, closer, window, cx),
        cx,
    );
    Progress { _alive: alive }
}

/// `/?` and Help.
pub fn usage(owner: isize, cx: &mut App) {
    open(
        Closer::new(owner, Box::new(|_, _| {})),
        tr(
            "Syntaxe de la Connexion Bureau à distance",
            "Remote Desktop Connection Usage",
        ),
        usage::WIDTH,
        move |closer, _, _| usage::Usage::new(closer),
        cx,
    );
}

#[cfg(test)]
mod tests;
