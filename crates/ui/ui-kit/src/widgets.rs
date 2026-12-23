//! Controlled widgets: the caller owns the value and gets the new one in `on_change`. All are reachable with Tab,
//! activated with Space or Enter, and draw a focus rectangle when focused from the keyboard.
//! In labels, `&` marks the access key as in Win32 (`"&Connexion"`), underlined.

use std::rc::Rc;

use gpui_kit::*;

pub type Handler<T> = Rc<dyn Fn(T, &mut Window, &mut App)>;

/// A push button. `default`: accent border, and Enter triggers it from anywhere in the window.
pub fn button(
    _id: impl Into<ElementId>,
    _label: &str,
    _default: bool,
    _enabled: bool,
    _on_click: Handler<()>,
    _window: &mut Window,
    _cx: &mut App,
) -> AnyElement {
    todo!()
}

pub fn checkbox(
    _id: impl Into<ElementId>,
    _label: &str,
    _checked: bool,
    _enabled: bool,
    _on_change: Handler<bool>,
    _window: &mut Window,
    _cx: &mut App,
) -> AnyElement {
    todo!()
}

pub fn radio(
    _id: impl Into<ElementId>,
    _label: &str,
    _selected: bool,
    _enabled: bool,
    _on_select: Handler<()>,
    _window: &mut Window,
    _cx: &mut App,
) -> AnyElement {
    todo!()
}

/// A closed list. Up/Down change the value, Alt+Down or F4 opens it.
pub fn dropdown(
    _id: impl Into<ElementId>,
    _options: Vec<SharedString>,
    _selected: usize,
    _enabled: bool,
    _on_change: Handler<usize>,
    _window: &mut Window,
    _cx: &mut App,
) -> AnyElement {
    todo!()
}

/// A trackbar with one tick per position, `0..=max`.
pub fn slider(
    _id: impl Into<ElementId>,
    _max: usize,
    _value: usize,
    _enabled: bool,
    _on_change: Handler<usize>,
    _window: &mut Window,
    _cx: &mut App,
) -> AnyElement {
    todo!()
}

/// The title breaks the top border, as in a Win32 group box.
pub fn group_box(_title: &str, _content: impl IntoElement) -> AnyElement {
    todo!()
}

/// The tab strip and the page under it. Ctrl+Tab and Left/Right switch.
pub fn tabs(
    _id: impl Into<ElementId>,
    _titles: Vec<SharedString>,
    _selected: usize,
    _page: impl IntoElement,
    _on_change: Handler<usize>,
    _window: &mut Window,
    _cx: &mut App,
) -> AnyElement {
    todo!()
}

/// Running text where the parts in `[brackets]` are links, numbered from 0.
pub fn text_with_links(
    _id: impl Into<ElementId>,
    _text: &str,
    _on_click: Handler<usize>,
    _window: &mut Window,
    _cx: &mut App,
) -> AnyElement {
    todo!()
}

pub enum TextFieldEvent {
    Changed(SharedString),
    /// Enter.
    Submitted,
}

impl EventEmitter<TextFieldEvent> for TextField {}

/// A one-line edit: selection, clipboard, undo, IME. With `history` it is the editable combo box of the launcher.
pub struct TextField {
    focus: FocusHandle,
    text: SharedString,
}

impl TextField {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            focus: cx.focus_handle(),
            text: SharedString::default(),
        }
    }

    /// Shows dots, refuses copy and cut.
    pub fn password(self) -> Self {
        todo!()
    }

    pub fn history(self, _entries: Vec<SharedString>) -> Self {
        todo!()
    }

    pub fn text(&self) -> SharedString {
        self.text.clone()
    }

    /// Emits nothing.
    pub fn set_text(&mut self, _text: impl Into<SharedString>, _cx: &mut Context<Self>) {
        todo!()
    }

    pub fn set_enabled(&mut self, _enabled: bool, _cx: &mut Context<Self>) {
        todo!()
    }

    pub fn set_placeholder(&mut self, _text: impl Into<SharedString>, _cx: &mut Context<Self>) {
        todo!()
    }

    pub fn select_all(&mut self, _cx: &mut Context<Self>) {
        todo!()
    }
}

impl Focusable for TextField {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for TextField {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}
