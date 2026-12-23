//! Modal windows. Each opens above `owner` (an HWND, 0 for none), disables it, and calls back exactly once:
//! `None` when cancelled or closed.

use engine::{CertificateInfo, CertificateReply, Failure, SignIn};
use gpui_kit::*;
use rdpfile::{AudioCapture, AudioPlayback, AudioQuality, Drives, Gateway};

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

/// `retry`: the previous sign-in was refused.
pub fn sign_in(_owner: isize, _host: &str, _username: &str, _retry: bool, _done: Done<SignInAnswer>, _cx: &mut App) {
    todo!()
}

/// The answer's `bool`: do not ask again for this computer.
pub fn certificate(_owner: isize, _info: CertificateInfo, _done: Done<(CertificateReply, bool)>, _cx: &mut App) {
    todo!()
}

pub fn audio(_owner: isize, _current: AudioChoice, _done: Done<AudioChoice>, _cx: &mut App) {
    todo!()
}

/// `drives`: letter and label of each local drive.
pub fn resources(
    _owner: isize,
    _current: ResourceChoice,
    _drives: Vec<(char, String)>,
    _done: Done<ResourceChoice>,
    _cx: &mut App,
) {
    todo!()
}

pub fn gateway(_owner: isize, _current: Gateway, _done: Done<Gateway>, _cx: &mut App) {
    todo!()
}

pub fn failure(_owner: isize, _host: &str, _failure: &Failure, _done: Done<()>, _cx: &mut App) {
    todo!()
}

pub fn message(_owner: isize, _title: &str, _text: &str, _done: Done<()>, _cx: &mut App) {
    todo!()
}

/// Yes or no; `Some(())` is yes.
pub fn confirm(_owner: isize, _title: &str, _text: &str, _done: Done<()>, _cx: &mut App) {
    todo!()
}

/// "Connecting to ...". Dropping the handle closes it; `cancelled` runs when the user cancels.
pub struct Progress {
    _private: (),
}

pub fn progress(_owner: isize, _host: &str, _cancelled: Box<dyn FnOnce(&mut App)>, _cx: &mut App) -> Progress {
    todo!()
}

/// `/?` and Help.
pub fn usage(_owner: isize, _cx: &mut App) {
    todo!()
}
