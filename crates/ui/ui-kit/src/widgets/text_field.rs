mod buffer;

use std::{ops::Range, rc::Rc, time::Duration};

use gpui_kit::{prelude::FluentBuilder, *};

use self::buffer::Buffer;
use super::popup::{Popup, chevron, popup};
use crate::{
    keys::{self, Role},
    text::Line,
    theme,
};

const BLINK: Duration = Duration::from_millis(530);

pub enum TextFieldEvent {
    Changed(SharedString),
    /// Enter, when the window has no default button: that one goes first.
    Submitted,
}

impl EventEmitter<TextFieldEvent> for TextField {}

/// A one-line edit: selection, clipboard, undo, IME. With `history` it is the editable combo box of the launcher.
pub struct TextField {
    focus: FocusHandle,
    buffer: Buffer,
    placeholder: SharedString,
    password: bool,
    enabled: bool,
    history: Option<Vec<SharedString>>,
    /// The highlighted row, while the list is open.
    open: Option<Option<usize>>,
    list_scroll: ScrollHandle,
    bounds: Bounds<Pixels>,
    /// How far the text is shifted to keep the caret visible.
    scroll: Pixels,
    text_origin: Point<Pixels>,
    selecting: bool,
    was_focused: bool,
    caret_visible: bool,
    blink: Option<Task<()>>,
}

impl TextField {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            focus: cx.focus_handle(),
            buffer: Buffer::new(),
            placeholder: SharedString::default(),
            password: false,
            enabled: true,
            history: None,
            open: None,
            list_scroll: ScrollHandle::new(),
            bounds: Bounds::default(),
            scroll: theme::dp(0.),
            text_origin: Point::default(),
            selecting: false,
            was_focused: false,
            caret_visible: true,
            blink: None,
        }
    }

    /// Shows dots, refuses copy and cut.
    pub fn password(mut self) -> Self {
        self.password = true;
        self.buffer.keep_history = false;
        self
    }

    pub fn history(mut self, entries: Vec<SharedString>) -> Self {
        self.history = Some(entries);
        self
    }

    /// Replaces the entries given to [`Self::history`].
    pub fn set_history(&mut self, entries: Vec<SharedString>, cx: &mut Context<Self>) {
        self.history = Some(entries);
        self.open = None;
        cx.notify();
    }

    pub fn text(&self) -> SharedString {
        self.buffer.text().to_owned().into()
    }

    /// Emits nothing.
    pub fn set_text(&mut self, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.buffer.reset(text.into().to_string());
        self.scroll = theme::dp(0.);
        cx.notify();
    }

    pub fn set_enabled(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.enabled = enabled;
        self.open = None;
        cx.notify();
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    pub fn set_placeholder(&mut self, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.placeholder = text.into();
        cx.notify();
    }

    pub fn select_all(&mut self, cx: &mut Context<Self>) {
        self.buffer.select_all();
        cx.notify();
    }

    /// What is drawn: dots stand for a password.
    fn shown(&self) -> String {
        if self.password {
            "●".repeat(self.buffer.text().chars().count())
        } else {
            self.buffer.text().to_owned()
        }
    }

    /// From an offset in the text to one in [`Self::shown`].
    fn shown_offset(&self, offset: usize) -> usize {
        if self.password {
            self.buffer.text()[..offset].chars().count() * '●'.len_utf8()
        } else {
            offset
        }
    }

    fn offset_at(&self, position: Point<Pixels>, window: &Window) -> usize {
        let shown = Line::new(&self.shown(), window).index_for_x(position.x - self.text_origin.x);
        if self.password {
            let count = shown / '●'.len_utf8();
            self.buffer
                .text()
                .char_indices()
                .nth(count)
                .map_or(self.buffer.text().len(), |(index, _)| index)
        } else {
            shown
        }
    }

    /// Shows the caret at once, then lets it blink again.
    fn moved(&mut self, cx: &mut Context<Self>) {
        self.caret_visible = true;
        self.blink = Some(cx.spawn(async move |field, cx| {
            loop {
                cx.background_executor().timer(BLINK).await;
                let toggled = field.update(cx, |field, cx| {
                    field.caret_visible = !field.caret_visible;
                    cx.notify();
                });
                if toggled.is_err() {
                    break;
                }
            }
        }));
        cx.notify();
    }

    fn changed(&mut self, cx: &mut Context<Self>) {
        self.moved(cx);
        cx.emit(TextFieldEvent::Changed(self.text()));
    }

    fn insert(&mut self, text: &str, cx: &mut Context<Self>) {
        self.buffer.replace(None, text);
        self.changed(cx);
    }

    fn set_open(&mut self, open: bool, cx: &mut Context<Self>) {
        let Some(history) = self.history.as_ref().filter(|history| !history.is_empty()) else {
            return;
        };
        self.open = open.then(|| history.iter().position(|entry| entry.as_ref() == self.buffer.text()));
        cx.notify();
    }

    fn pick(&mut self, index: usize, cx: &mut Context<Self>) {
        self.open = None;
        if let Some(entry) = self.history.as_ref().and_then(|history| history.get(index)).cloned() {
            self.buffer.select_all();
            self.buffer.replace(None, &entry);
            self.buffer.select_all();
            self.changed(cx);
        }
    }

    /// Moves the highlight of the open list, or the value itself when it is closed.
    fn step_history(&mut self, forward: bool, cx: &mut Context<Self>) -> bool {
        let Some(history) = &self.history else { return false };
        let current = match self.open {
            Some(highlighted) => highlighted,
            None => history.iter().position(|entry| entry.as_ref() == self.buffer.text()),
        };
        let next = match current {
            Some(index) if forward => index + 1,
            Some(index) => index.saturating_sub(1),
            None => 0,
        };
        if next < history.len() && current != Some(next) {
            if self.open.is_some() {
                self.open = Some(Some(next));
                self.list_scroll.scroll_to_item(next);
                cx.notify();
            } else {
                self.pick(next, cx);
            }
        }
        true
    }

    fn on_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let modifiers = event.keystroke.modifiers;
        let shift = modifiers.shift;
        // AltGr is Control and Alt: it types characters.
        let control = modifiers.control && !modifiers.alt;
        let handled = match event.keystroke.key.as_str() {
            "down" | "up" if modifiers.alt => {
                self.set_open(self.open.is_none(), cx);
                true
            }
            "f4" if self.history.is_some() => {
                self.set_open(self.open.is_none(), cx);
                true
            }
            "down" => self.step_history(true, cx),
            "up" => self.step_history(false, cx),
            "enter" => {
                match self.open {
                    Some(Some(index)) => self.pick(index, cx),
                    Some(None) => self.set_open(false, cx),
                    None => cx.emit(TextFieldEvent::Submitted),
                }
                true
            }
            "escape" if self.open.is_some() => {
                self.set_open(false, cx);
                true
            }
            "left" | "right" | "home" | "end" => {
                let selection = self.buffer.selection();
                let collapse = !shift && !control && !selection.is_empty();
                let target = match event.keystroke.key.as_str() {
                    "home" => 0,
                    "end" => self.buffer.text().len(),
                    "left" if collapse => selection.start,
                    "right" if collapse => selection.end,
                    // The words of a password are not to be guessed from the caret.
                    "left" if control && self.password => 0,
                    "right" if control && self.password => self.buffer.text().len(),
                    "left" if control => self.buffer.previous_word(),
                    "left" => self.buffer.previous_character(),
                    _ if control => self.buffer.next_word(),
                    _ => self.buffer.next_character(),
                };
                self.buffer.move_to(target, shift);
                self.moved(cx);
                true
            }
            "backspace" | "delete" => {
                if self.buffer.selection().is_empty() {
                    let target = match (event.keystroke.key.as_str(), control && !self.password) {
                        ("backspace", false) => self.buffer.previous_character(),
                        ("backspace", true) => self.buffer.previous_word(),
                        (_, false) => self.buffer.next_character(),
                        (_, true) => self.buffer.next_word(),
                    };
                    self.buffer.move_to(target, true);
                }
                if !self.buffer.selection().is_empty() {
                    self.insert("", cx);
                }
                true
            }
            "a" if control => {
                self.select_all(cx);
                true
            }
            "c" | "x" if control => {
                if !self.password && !self.buffer.selection().is_empty() {
                    cx.write_to_clipboard(ClipboardItem::new_string(self.buffer.selected_text().to_owned()));
                    if event.keystroke.key == "x" {
                        self.insert("", cx);
                    }
                }
                true
            }
            "v" if control => {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    // One line only, as a Win32 edit.
                    self.insert(text.lines().next().unwrap_or_default(), cx);
                }
                true
            }
            "z" if control => {
                if self.buffer.undo() {
                    self.changed(cx);
                }
                true
            }
            "y" if control => {
                if self.buffer.redo() {
                    self.changed(cx);
                }
                true
            }
            _ => false,
        };
        if handled {
            cx.stop_propagation();
        }
    }

    fn on_mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let offset = self.offset_at(event.position, window);
        match event.click_count {
            1 => self.buffer.move_to(offset, event.modifiers.shift),
            2 if !self.password => {
                let word = self.buffer.word_at(offset);
                self.buffer.select(word);
            }
            _ => self.buffer.select_all(),
        }
        self.selecting = event.click_count == 1;
        self.open = None;
        self.moved(cx);
    }

    fn on_mouse_move(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !self.selecting {
            return;
        }
        if event.pressed_button == Some(MouseButton::Left) {
            self.buffer.move_to(self.offset_at(event.position, window), true);
            self.moved(cx);
        } else {
            self.selecting = false;
        }
    }

    fn paint_text(&mut self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let focused = self.enabled && self.focus.is_focused(window);
        let line = Line::new(&self.shown(), window);
        let caret = line.x_for_index(self.shown_offset(self.buffer.caret()));
        // One pixel is kept for the caret after the last character.
        let room = bounds.size.width - theme::dp(1.);
        self.scroll = self
            .scroll
            .min(caret)
            .max(caret - room)
            .min((line.width() - room).max(theme::dp(0.)));
        self.text_origin = bounds.origin - point(self.scroll, theme::dp(0.));
        let origin = self.text_origin;

        if self.buffer.text().is_empty() {
            Line::new(&self.placeholder, window).paint(origin, |_| theme::disabled_text().into(), window);
        }
        let selection = self.buffer.selection();
        let selection = if focused {
            self.shown_offset(selection.start)..self.shown_offset(selection.end)
        } else {
            0..0
        };
        if !selection.is_empty() {
            let left = line.x_for_index(selection.start);
            let marked = size(line.x_for_index(selection.end) - left, bounds.size.height);
            window.paint_quad(fill(
                Bounds::new(origin + point(left, theme::dp(0.)), marked),
                theme::selection(),
            ));
        }
        let color = if self.enabled {
            theme::text()
        } else {
            theme::disabled_text()
        };
        let paint_color = |index: usize| {
            if selection.contains(&index) {
                theme::on_selection()
            } else {
                color
            }
            .into()
        };
        line.paint(origin, paint_color, window);
        if let Some(marked) = &self.buffer.marked {
            let marked = self.shown_offset(marked.start)..self.shown_offset(marked.end);
            line.paint_underline(origin, marked, color.into(), window);
        }
        if focused && self.caret_visible {
            window.paint_quad(fill(
                Bounds::new(
                    origin + point(caret, theme::dp(0.)),
                    size(theme::dp(1.), bounds.size.height),
                ),
                theme::text(),
            ));
        }
        if self.enabled {
            window.handle_input(&self.focus, ElementInputHandler::new(bounds, cx.entity()), cx);
        }
    }

    fn list(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (highlighted, history) = (self.open?, self.history.as_ref()?);
        let (picked, dismissed) = (cx.entity(), cx.entity());
        Some(popup(
            Popup {
                id: "history".into(),
                options: history,
                highlighted,
                owner: self.bounds,
                scroll: &self.list_scroll,
                on_pick: Rc::new(move |index, _, cx| picked.update(cx, |field, cx| field.pick(index, cx))),
                on_dismiss: Rc::new(move |(), _, cx| dismissed.update(cx, |field, cx| field.set_open(false, cx))),
            },
            window,
        ))
    }
}

impl Focusable for TextField {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for TextField {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let focused = self.enabled && self.focus.is_focused(window);
        if focused != self.was_focused {
            self.was_focused = focused;
            if focused {
                // Tab and access keys select everything, a click places the caret.
                if window.last_input_was_keyboard() {
                    self.buffer.select_all();
                }
                self.moved(cx);
            } else {
                self.open = None;
                self.selecting = false;
                self.blink = None;
            }
        }
        let role = if self.open.is_some() {
            Role::KeepsEnter
        } else {
            Role::Plain
        };
        keys::register(&self.focus, role, None, window, cx);

        let combo = self.history.is_some();
        let (background, border) = match (self.enabled, focused) {
            (false, _) => (theme::page(), theme::disabled_field_border()),
            (true, true) => (theme::field(), theme::focus_border()),
            (true, false) => (theme::field(), theme::field_border()),
        };
        let field = cx.entity();
        let measured = field.clone();
        let inset = if combo { theme::dp(3.) } else { theme::dp(2.) };
        div()
            .track_focus(&self.focus.clone().tab_stop(self.enabled))
            .relative()
            .w_full()
            .h(theme::dp(if combo { 22. } else { 21. }))
            .rounded(theme::dp(if combo { 3. } else { 2. }))
            .border_1()
            .border_color(border)
            .bg(background)
            .child(
                canvas(
                    move |bounds, _, cx| measured.update(cx, |field, _| field.bounds = bounds),
                    |_, _, _, _| (),
                )
                .absolute()
                .inset(theme::dp(-1.)),
            )
            .child(
                div()
                    .id("text")
                    .absolute()
                    .inset_0()
                    .when(combo, |text| text.right(theme::dp(18.)))
                    .overflow_hidden()
                    .when(self.enabled, |text| {
                        text.cursor_text()
                            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
                            .on_mouse_move(cx.listener(Self::on_mouse_move))
                    })
                    .child(
                        canvas(
                            |_, _, _| (),
                            move |bounds, (), window, cx| {
                                field.update(cx, |field, cx| field.paint_text(bounds, window, cx));
                            },
                        )
                        .absolute()
                        .top(theme::dp(if combo { 4. } else { 2. }))
                        .left(inset)
                        .right(inset)
                        .h(theme::line_height()),
                    ),
            )
            .when(combo, |this| {
                this.child(
                    div()
                        .absolute()
                        .top_0()
                        .right_0()
                        .bottom_0()
                        .w(theme::dp(18.))
                        .flex()
                        .items_center()
                        .pt(theme::dp(1.))
                        .child(chevron(self.enabled))
                        .when(self.enabled, |arrow| {
                            arrow.on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|field, _, _, cx| field.set_open(field.open.is_none(), cx)),
                            )
                        }),
                )
            })
            .when(self.enabled, |this| {
                // A drag may leave the field.
                this.on_key_down(cx.listener(Self::on_key))
                    .on_mouse_up_out(MouseButton::Left, cx.listener(|field, _, _, _| field.selecting = false))
            })
            .children(self.list(window, cx))
    }
}

impl EntityInputHandler for TextField {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        adjusted_range: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        if self.password {
            return None;
        }
        let range = self.buffer.offset_from_utf16(range.start)..self.buffer.offset_from_utf16(range.end);
        adjusted_range.replace(self.buffer.offset_to_utf16(range.start)..self.buffer.offset_to_utf16(range.end));
        Some(self.buffer.text()[range].to_owned())
    }

    fn selected_text_range(&mut self, _: bool, _: &mut Window, _: &mut Context<Self>) -> Option<UTF16Selection> {
        let selection = self.buffer.selection();
        Some(UTF16Selection {
            range: self.buffer.offset_to_utf16(selection.start)..self.buffer.offset_to_utf16(selection.end),
            reversed: self.buffer.is_reversed(),
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        let marked = self.buffer.marked.as_ref()?;
        Some(self.buffer.offset_to_utf16(marked.start)..self.buffer.offset_to_utf16(marked.end))
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.buffer.marked = None;
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range =
            range.map(|range| self.buffer.offset_from_utf16(range.start)..self.buffer.offset_from_utf16(range.end));
        self.open = None;
        self.buffer.replace(range, text);
        self.changed(cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        new_text: &str,
        new_selected_range: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range =
            range.map(|range| self.buffer.offset_from_utf16(range.start)..self.buffer.offset_from_utf16(range.end));
        let selection = new_selected_range.map(|selected| {
            // Both ends count UTF-16 units of the new text.
            let mut composed = Buffer::new();
            composed.reset(new_text.to_owned());
            composed.offset_from_utf16(selected.start)..composed.offset_from_utf16(selected.end)
        });
        self.buffer.compose(range, new_text, selection);
        self.changed(cx);
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let line = Line::new(&self.shown(), window);
        let x =
            |offset| self.text_origin.x + line.x_for_index(self.shown_offset(self.buffer.offset_from_utf16(offset)));
        Some(Bounds::from_corners(
            point(x(range.start), bounds.top()),
            point(x(range.end), bounds.bottom()),
        ))
    }

    fn character_index_for_point(
        &mut self,
        point: Point<Pixels>,
        window: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        Some(self.buffer.offset_to_utf16(self.offset_at(point, window)))
    }

    fn accepts_text_input(&self, _: &mut Window, _: &mut Context<Self>) -> bool {
        self.enabled
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::{ClipboardItem, Entity, TestAppContext, VisualTestContext};

    use super::TextField;

    fn focused(cx: &mut TestAppContext, password: bool) -> (Entity<TextField>, &mut VisualTestContext) {
        let (field, cx) = cx.add_window_view(|_, cx| {
            let field = TextField::new(cx);
            if password { field.password() } else { field }
        });
        field.update_in(cx, |field, window, cx| field.focus.focus(window, cx));
        cx.run_until_parked();
        (field, cx)
    }

    #[gpui_kit::test]
    fn cuts_pastes_one_line_and_undoes(cx: &mut TestAppContext) {
        let (field, cx) = focused(cx, false);
        cx.simulate_input("serveur");
        cx.simulate_keystrokes("shift-left shift-left ctrl-x");
        assert_eq!(
            cx.read_from_clipboard().and_then(|item| item.text()).as_deref(),
            Some("ur")
        );
        cx.write_to_clipboard(ClipboardItem::new_string("un\ndeux".into()));
        cx.simulate_keystrokes("home ctrl-v");
        assert_eq!(field.read_with(cx, |field, _| field.text()), "unserve");
        cx.simulate_keystrokes("ctrl-z");
        assert_eq!(field.read_with(cx, |field, _| field.text()), "serve");
    }

    #[gpui_kit::test]
    fn a_password_cannot_be_copied_or_cut(cx: &mut TestAppContext) {
        let (field, cx) = focused(cx, true);
        cx.simulate_input("example");
        cx.simulate_keystrokes("ctrl-a ctrl-c ctrl-x");
        assert!(cx.read_from_clipboard().is_none());
        field.read_with(cx, |field, _| {
            assert_eq!(field.text(), "example");
            assert_eq!(field.shown(), "●●●●●●●");
        });
    }
}
