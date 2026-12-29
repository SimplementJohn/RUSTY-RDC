//! Controlled widgets: the caller owns the value and gets the new one in `on_change`. All are reachable with Tab,
//! activated with Space or Enter, and draw a focus rectangle when focused from the keyboard.
//! In labels, `&` marks the access key as in Win32 (`"&Connexion"`): Alt with the letter, which is underlined once Alt
//! has been used.
//!
//! Widgets fill the width they are given, so put them in a sized box. The default button takes Enter before a
//! [`TextField`] can emit [`TextFieldEvent::Submitted`].

mod button;
mod containers;
mod disclosure;
mod dropdown;
mod focus;
mod hint;
mod labels;
mod notice;
mod popup;
mod pressable;
mod progress;
mod scroll;
mod slider;
mod text_field;
mod toggle;

use std::rc::Rc;

use gpui_kit::{App, Window};

pub use crate::{keys::keep_all as keep_all_keys, text::file_kinds};
pub use button::{button, button_width};
pub use containers::{group_box, tabs};
pub use disclosure::disclosure;
pub use dropdown::dropdown;
pub use focus::focus_rectangle;
pub use hint::hint_view;
pub use labels::{label, text, text_about_files, text_with_links};
pub use notice::notice;
pub use popup::{Popup, popup};
pub use pressable::pressable;
pub use progress::progress_bar;
pub use scroll::{Scrolled, scroll_bar, scroll_bar_width, scroll_list};
pub use slider::slider;
pub use text_field::{TextField, TextFieldEvent};
pub use toggle::{checkbox, radio};

pub type Handler<T> = Rc<dyn Fn(T, &mut Window, &mut App)>;
