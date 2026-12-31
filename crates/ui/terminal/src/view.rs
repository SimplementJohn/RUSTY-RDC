//! What the window holds, and what the user does with it.

use std::{
    cell::Cell,
    ops::Range,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

use gpui_kit::*;
use ssh::{Button, Event, Failure, Held, Measure, Screen, Select, Size, Terminal, encode_key, paste_needs_care};
use ui_kit::{
    bar::Bar,
    i18n::tr,
    part::Part,
    theme,
    widgets::{self, Scrolled, scroll_bar, scroll_bar_width},
};
use win::monitors::{self, Monitor};

use crate::{
    DEFAULT_SIZE, Ended, Link, Options,
    draw::{self, Frame, Metrics, PADDING, Rows},
    files::Browser,
    ink::Ink,
    preview,
    search::Search,
    selection, stats,
};

/// Of the text.
const SIZES: (f32, f32) = (8., 40.);
/// Lines for a notch of the wheel.
const NOTCH: f32 = 3.;
/// In cells, when it opens.
const FIRST: (f32, f32) = (110., 32.);
/// How long full screen says how to leave it.
const HINT: Duration = Duration::from_secs(4);
/// After the window is maximized, before full screen.
const SETTLES: Duration = Duration::from_millis(50);
/// Each half of a blink of the cursor: slow, to say that the terminal waits for text without asking for attention.
const BLINK: Duration = Duration::from_millis(600);
/// The keys that GPUI would take for itself.
const CONTEXT: &str = "Terminal";
/// What files can be dropped on.
const DROP: &str = "terminal-drop";

pub struct View {
    pub terminal: Terminal,
    pub focus: FocusHandle,
    pub search: Option<Search>,
    pub browser: Option<Browser>,
    pub tiles: usize,
    pub options: Options,
    screen: Screen,
    rows: Rows,
    ink: Ink,
    metrics: Option<Metrics>,
    text_size: f32,
    pub link: Link,
    /// Since it is connected.
    pub since: Instant,
    pub reconnections: u32,
    /// Said by the program that runs there.
    program: Option<String>,
    /// Several lines that wait for a yes.
    pasting: Option<String>,
    /// Written by an input method, not typed yet.
    composed: String,
    /// The top left corner of the text.
    origin: Point<Pixels>,
    selecting: bool,
    /// The program there holds the mouse: with which button, and where it was last.
    held: Option<Button>,
    last_cell: Option<(usize, usize)>,
    /// Part of a line that the wheel has not moved yet.
    wheel: f32,
    pub covered: bool,
    pub fullscreen: bool,
    /// Of a split screen, which goes to full screen as a whole.
    pub part: Option<Part>,
    pub bar: Bar,
    /// Draws again once the bar may go.
    pub bar_leaves: Option<Task<()>>,
    pub stats_open: bool,
    pub history: stats::History,
    /// The last answer, in milliseconds.
    pub round_trip: Option<f32>,
    /// How often the connection is measured now.
    pub pace: Option<Duration>,
    hint: Option<Task<()>>,
    /// The cursor shows: not the dark half of a blink.
    lit: bool,
    /// While the terminal waits for text.
    blink: Option<Task<()>>,
    /// Where the cursor was drawn last.
    cursor_at: Option<(usize, usize)>,
    maximized: bool,
    window: Option<AnyWindowHandle>,
    hwnd: Rc<Cell<isize>>,
    dark: Option<bool>,
    ended: Option<Ended>,
    _closed: Subscription,
}

impl View {
    pub fn new(
        terminal: Terminal,
        options: Options,
        hwnd: Rc<Cell<isize>>,
        ended: Ended,
        cx: &mut Context<Self>,
    ) -> Self {
        let this = cx.weak_entity();
        cx.bind_keys(["tab", "shift-tab", "ctrl-c"].map(|key| KeyBinding::new(key, NoAction {}, Some(CONTEXT))));
        Self {
            terminal,
            focus: cx.focus_handle(),
            search: None,
            browser: None,
            tiles: 0,
            screen: Screen::default(),
            rows: Rows::default(),
            ink: Ink::default(),
            metrics: None,
            text_size: options.text_size.clamp(SIZES.0, SIZES.1),
            options,
            link: Link::Connected,
            since: Instant::now(),
            reconnections: 0,
            program: None,
            pasting: None,
            composed: String::new(),
            origin: Point::default(),
            selecting: false,
            held: None,
            last_cell: None,
            wheel: 0.,
            covered: false,
            fullscreen: false,
            part: None,
            bar: Bar::default(),
            bar_leaves: None,
            stats_open: false,
            history: stats::History::default(),
            round_trip: None,
            pace: None,
            hint: None,
            lit: true,
            blink: None,
            cursor_at: None,
            maximized: false,
            window: None,
            hwnd,
            dark: None,
            ended: Some(ended),
            // However the window goes, the session goes with it.
            _closed: cx.on_window_closed(move |cx, id| {
                _ = this.update(cx, |view, cx| {
                    if view.window.is_some_and(|window| window.window_id() == id) {
                        view.close(cx);
                    }
                });
            }),
        }
    }

    /// Of the window as it opens. About the size of a character of the font, which only a window can measure.
    pub fn first_size(&self) -> gpui_kit::Size<Pixels> {
        size(px(self.text_size * 0.55 * FIRST.0), px(self.text_size * 1.27 * FIRST.1))
    }

    pub fn window_options(&self, cx: &App) -> WindowOptions {
        WindowOptions {
            window_bounds: Some(WindowBounds::centered(None, self.first_size(), cx)),
            // Shown once it is drawn: no black window meanwhile.
            show: false,
            titlebar: Some(TitlebarOptions {
                title: Some(self.options.title.clone()),
                ..Default::default()
            }),
            window_min_size: Some(size(px(320.), px(200.))),
            ..Default::default()
        }
    }

    pub fn opened(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        theme::follow_windows(window, cx);
        self.hwnd.set(win::window::hwnd(window));
        self.window = Some(window.window_handle());
        self.focus.focus(window, cx);
        cx.observe_window_activation(window, |view, window, cx| {
            view.terminal.focus(window.is_window_active());
            cx.notify();
        })
        .detach();
        cx.observe_window_bounds(window, |view, window, cx| view.sized(window.is_maximized(), cx))
            .detach();
    }

    /// Maximized, it goes to full screen, as a remote desktop does: both have the same bar there.
    pub fn sized(&mut self, maximized: bool, cx: &mut Context<Self>) {
        let was = std::mem::replace(&mut self.maximized, maximized);
        if was || !maximized || self.fullscreen {
            return;
        }
        cx.spawn(async move |this, cx| {
            // Dropped on the top of the screen, the window is still held by Windows for a moment.
            cx.background_executor().timer(SETTLES).await;
            _ = this.update(cx, |view, cx| {
                if view.maximized && !view.fullscreen {
                    view.toggle_fullscreen(cx);
                }
            });
        })
        .detach();
    }

    pub fn hwnd(&self) -> isize {
        self.hwnd.get()
    }

    // From the application.

    pub fn handle(&mut self, event: Event, cx: &mut Context<Self>) {
        match event {
            Event::Changed if self.covered => return,
            Event::Measured(measure) => return self.measured(measure, cx),
            _ => {}
        }
        cx.notify();
    }

    fn measured(&mut self, measure: Measure, cx: &mut Context<Self>) {
        // One may still come after the last look.
        if self.pace.is_some() {
            self.round_trip = measure.round_trip;
            self.history.push(measure);
            cx.notify();
        }
    }

    pub fn set_link(&mut self, link: Link, cx: &mut Context<Self>) {
        if matches!((&self.link, &link), (Link::Connecting | Link::Lost(_), Link::Connected)) {
            self.since = Instant::now();
            self.reconnections += 1;
        }
        if !matches!(link, Link::Connected) {
            self.pasting = None;
            self.held = None;
        }
        self.link = link;
        if !self.is_connected() {
            self.round_trip = None;
        }
        self.follow_pace(cx);
        self.files_linked(cx);
        self.show_title(cx);
        cx.notify();
    }

    pub fn set_title(&mut self, title: SharedString, cx: &mut Context<Self>) {
        self.options.title = title;
        self.show_title(cx);
    }

    /// The name of the server comes first: the rest is what the server says of itself.
    pub fn shown_title(&self) -> String {
        match &self.program {
            Some(program) => format!("{} - {program}", self.options.title),
            None => self.options.title.to_string(),
        }
    }

    fn show_title(&self, cx: &mut Context<Self>) {
        let title = self.shown_title();
        let Some(window) = self.window else { return };
        cx.defer(move |cx| _ = window.update(cx, |_, window, _| window.set_window_title(&title)));
    }

    pub fn set_covered(&mut self, covered: bool, cx: &mut Context<Self>) {
        if covered {
            self.stay_lit();
        }
        if std::mem::replace(&mut self.covered, covered) && !covered {
            cx.notify();
        }
        self.follow_pace(cx);
    }

    /// Takes the full screen of the window it replaces, or its lack of it. The caller moves the window.
    pub fn set_fullscreen(&mut self, fullscreen: bool, cx: &mut Context<Self>) {
        self.fullscreen = fullscreen;
        self.hint = None;
        self.follow_pace(cx);
        cx.notify();
    }

    // The cursor.

    /// Whole again, until the next drawing makes it blink from the start.
    fn stay_lit(&mut self) {
        self.lit = true;
        self.blink = None;
    }

    /// Before each drawing. `waits`: the keyboard is here, and what is typed reaches the server.
    fn follow_cursor(&mut self, waits: bool, cx: &mut Context<Self>) {
        let at = self.screen.cursor.as_ref().map(|cursor| (cursor.row, cursor.column));
        let moved = std::mem::replace(&mut self.cursor_at, at) != at;
        if moved || !waits || at.is_none() {
            self.stay_lit();
        }
        if waits && at.is_some() && self.blink.is_none() && win::window::caret_blinks() {
            self.blink = Some(cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(BLINK).await;
                    let toggled = this.update(cx, |view, cx| {
                        view.lit = !view.lit;
                        cx.notify();
                    });
                    if toggled.is_err() {
                        break;
                    }
                }
            }));
        }
    }

    pub fn only_monitor(&self) -> Option<Monitor> {
        self.fullscreen.then(|| monitors::of_window(self.hwnd())).flatten()
    }

    pub fn minimize(&self, cx: &mut Context<Self>) {
        let Some(window) = self.window else { return };
        cx.defer(move |cx| _ = window.update(cx, |_, window, _| window.minimize_window()));
    }

    pub fn preview(&self, most: (u32, u32)) -> Option<Arc<RenderImage>> {
        let cell = self.metrics?.cell;
        preview::preview(&self.screen, most, cell.height / cell.width)
    }

    /// Closes the window, then tells the owner. Only the first call counts.
    pub fn close(&mut self, cx: &mut Context<Self>) {
        let Some(ended) = self.ended.take() else { return };
        self.hwnd.set(0);
        let window = self.window.take();
        // It may be in the middle of an update.
        cx.defer(move |cx| {
            if let Some(window) = window {
                // Fails for a window that is gone already.
                _ = window.update(cx, |_, window, _| window.remove_window());
            }
            ended(cx);
        });
    }

    // Full screen and the size of the text.

    pub fn toggle_fullscreen(&mut self, cx: &mut Context<Self>) {
        if let Some(part) = &self.part {
            // It reads this window.
            let toggle = part.toggle.clone();
            return cx.defer(move |cx| toggle(cx));
        }
        let hwnd = self.hwnd();
        self.fullscreen = !self.fullscreen;
        if self.fullscreen {
            let Some(monitor) = monitors::of_window(hwnd) else {
                self.fullscreen = false;
                return;
            };
            let bounds = (monitor.left, monitor.top, monitor.width, monitor.height);
            cx.spawn(async move |_, _| win::window::enter_fullscreen(hwnd, bounds))
                .detach();
            self.hint = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(HINT).await;
                _ = this.update(cx, |view, cx| {
                    view.hint = None;
                    cx.notify();
                });
            }));
        } else {
            self.hint = None;
            cx.spawn(async move |_, _| win::window::leave_fullscreen(hwnd)).detach();
        }
        self.follow_pace(cx);
        self.tell_arranged(cx);
        cx.notify();
    }

    pub fn tell_arranged(&self, cx: &mut Context<Self>) {
        // It reads this window.
        let arranged = self.options.arranged.clone();
        cx.defer(move |cx| arranged(cx));
    }

    fn set_text_size(&mut self, wanted: f32, cx: &mut Context<Self>) {
        let wanted = wanted.clamp(SIZES.0, SIZES.1);
        if wanted != self.text_size {
            self.text_size = wanted;
            (self.options.set_text_size.clone())(wanted, cx);
            cx.notify();
        }
    }

    // Keyboard.

    fn is_connected(&self) -> bool {
        matches!(self.link, Link::Connected)
    }

    pub fn run(&mut self, command: &str, cx: &mut Context<Self>) -> bool {
        // To the end of the line, then away with it: half a command in front would make another one.
        const CLEAR: &str = "\x05\x15";
        // The last one may not be drawn yet, for a terminal that nobody saw.
        self.terminal.read(&mut self.screen);
        cx.notify();
        let can = self.is_connected() && self.pasting.is_none() && !self.screen.is_alternate();
        if can {
            self.terminal.input(format!("{CLEAR}{command}\r"));
        }
        can
    }

    fn reconnect(&mut self, cx: &mut Context<Self>) {
        if matches!(self.link, Link::Lost(_)) {
            self.connect_again(cx);
        }
    }

    pub fn connect_again(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.link, Link::Connecting) {
            self.set_link(Link::Connecting, cx);
            let reconnect = self.options.reconnect.clone();
            cx.defer(move |cx| reconnect(cx));
        }
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // AltGr and dead keys: the character comes as text.
        if event.prefer_character_input {
            return;
        }
        if self.answers_key(event, window, cx) || self.shortcut(&event.keystroke, window, cx) {
            return cx.stop_propagation();
        }
        if !self.is_connected() {
            return;
        }
        let Keystroke {
            modifiers,
            key,
            key_char,
        } = &event.keystroke;
        // The menu of the window, and what closes it.
        if modifiers.platform || modifiers.alt && !modifiers.control && matches!(key.as_str(), "space" | "f4") {
            return;
        }
        let held = held(*modifiers);
        let mut bytes = encode_key(key, held, self.screen.modes);
        if bytes.is_none() && held.alt && !held.control {
            // As every terminal: Escape, then the character.
            let typed = key_char.as_deref().unwrap_or(key);
            bytes = (typed.chars().count() == 1).then(|| format!("\x1b{typed}").into_bytes());
        }
        if let Some(bytes) = bytes {
            cx.stop_propagation();
            self.stay_lit();
            self.ink.key(Instant::now());
            self.terminal.input(bytes);
            cx.notify();
        }
    }

    /// Enter and Escape for the strip at the top, when there is one.
    fn answers_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) -> bool {
        let modifiers = event.keystroke.modifiers;
        let key = (!modifiers.modified()).then_some(event.keystroke.key.as_str());
        if self.pasting.is_some() {
            match key {
                Some("enter") => self.paste_now(cx),
                Some("escape") => {
                    self.pasting = None;
                    cx.notify();
                }
                _ => {}
            }
            // Nothing else goes through while the question is there.
            return true;
        }
        // A key that is still down from before the cut is no answer.
        if key == Some("enter") && matches!(self.link, Link::Lost(_)) && !event.is_held {
            self.reconnect(cx);
            return true;
        }
        false
    }

    /// Returns whether the key is one of ours.
    fn shortcut(&mut self, keystroke: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Modifiers {
            control, alt, shift, ..
        } = keystroke.modifiers;
        if (control, alt, shift) == (false, true, false)
            && let Some(tile) = digit(&keystroke.key).filter(|tile| self.tiles > 1 && *tile < self.tiles)
        {
            let switch = self.options.switch.clone();
            cx.defer(move |cx| switch(tile, cx));
            return true;
        }
        let page = i32::try_from(self.screen.rows.len()).unwrap_or(1).max(2) - 1;
        match (control, alt, shift, keystroke.key.as_str()) {
            (true, false, false, "c") => return self.copy(cx),
            (true, false, true, "c") => _ = self.copy(cx),
            (true, false, _, "v") | (false, false, true, "insert") => self.paste(cx),
            (true, false, true, "f") => self.open_search(window, cx),
            (true, false, true, "e") => self.toggle_files(window, cx),
            (true, false, true, "a") => {
                self.terminal.select_all();
                selection::keep(self.terminal.selected(), cx);
            }
            (true, false, true, "s") => self.toggle_stats(cx),
            (true, false, _, "0") => self.set_text_size(DEFAULT_SIZE, cx),
            (true, false, _, "+" | "=") => self.set_text_size(self.text_size + 1., cx),
            (true, false, false, "-") => self.set_text_size(self.text_size - 1., cx),
            (false, false, false, "f11") | (false, true, false, "enter") => self.toggle_fullscreen(cx),
            (false, false, true, "pageup") if !self.screen.is_alternate() => self.terminal.scroll(page),
            (false, false, true, "pagedown") if !self.screen.is_alternate() => self.terminal.scroll(-page),
            (false, false, true, "home") if !self.screen.is_alternate() => self.terminal.scroll_to(usize::MAX >> 40),
            (false, false, true, "end") if !self.screen.is_alternate() => self.terminal.scroll_to(0),
            _ => return false,
        }
        cx.notify();
        true
    }

    /// Returns whether something was selected.
    fn copy(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(text) = self.terminal.selected() else {
            return false;
        };
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.terminal.clear_selection();
        cx.notify();
        true
    }

    fn paste(&mut self, cx: &mut Context<Self>) {
        self.paste_text(cx.read_from_clipboard().and_then(|item| item.text()), cx);
    }

    /// What was selected last, as terminals do on Linux. What was copied when nothing was.
    fn paste_selection(&mut self, cx: &mut Context<Self>) {
        match selection::last(cx) {
            Some(text) => self.paste_text(Some(text), cx),
            None => self.paste(cx),
        }
    }

    fn paste_text(&mut self, text: Option<String>, cx: &mut Context<Self>) {
        let Some(text) = text.filter(|text| self.is_connected() && !text.is_empty()) else {
            return;
        };
        if paste_needs_care(&text, self.screen.modes) {
            self.pasting = Some(text);
        } else {
            self.terminal.paste(&text);
        }
        cx.notify();
    }

    fn paste_now(&mut self, cx: &mut Context<Self>) {
        if let Some(text) = self.pasting.take() {
            self.terminal.paste(&text);
            cx.notify();
        }
    }

    // Mouse.

    /// Row, column, and whether it is the right half of the cell. The nearest one, outside of the text.
    fn cell_at(&self, position: Point<Pixels>) -> Option<(usize, usize, bool)> {
        let cell = self.metrics?.cell;
        let at = position - self.origin;
        let (column, row) = ((at.x / cell.width).max(0.), (at.y / cell.height).max(0.));
        let last = self.screen.columns.checked_sub(1)?;
        let row = (row as usize).min(self.screen.rows.len().checked_sub(1)?);
        Some(if column as usize > last {
            (row, last, true)
        } else {
            (row, column as usize, column.fract() >= 0.5)
        })
    }

    /// The program there gets the mouse, unless Shift is held: then it is ours.
    fn gives_mouse(&self, modifiers: Modifiers) -> bool {
        self.is_connected() && self.screen.modes.mouse() && !modifiers.shift
    }

    fn mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.focus.focus(window, cx);
        let Some((row, column, right)) = self.cell_at(event.position) else {
            return;
        };
        if self.gives_mouse(event.modifiers) {
            if let Some(button) = button(event.button) {
                self.held = Some(button);
                self.last_cell = Some((row, column));
                let held = held(event.modifiers);
                self.terminal.mouse(button, true, false, row, column, held);
            }
            return;
        }
        match event.button {
            MouseButton::Left => {
                let what = match event.click_count {
                    0 | 1 => Select::Characters,
                    2 => Select::Words,
                    _ => Select::Lines,
                };
                self.terminal.select(what, row, column, right);
                self.selecting = true;
                cx.notify();
            }
            MouseButton::Right => self.paste(cx),
            MouseButton::Middle => self.paste_selection(cx),
            _ => {}
        }
    }

    fn mouse_moved(&mut self, event: &MouseMoveEvent, hovered: bool, cx: &mut Context<Self>) {
        let Some((row, column, right)) = self.cell_at(event.position) else {
            return;
        };
        if self.selecting {
            // The release may have gone to another program.
            if event.pressed_button != Some(MouseButton::Left) {
                self.end_selection(cx);
                return;
            }
            let cell = self.metrics.map_or(px(16.), |metrics| metrics.cell.height);
            let bottom = self.origin.y + cell * self.screen.rows.len() as f32;
            if event.position.y < self.origin.y {
                self.terminal.scroll(1);
            } else if event.position.y > bottom {
                self.terminal.scroll(-1);
            }
            self.terminal.select_to(row, column, right);
            return cx.notify();
        }
        let ours = !self.gives_mouse(event.modifiers) || !hovered && self.held.is_none();
        if ours || self.last_cell == Some((row, column)) {
            return;
        }
        self.last_cell = Some((row, column));
        let button = self.held.unwrap_or(Button::None);
        self.terminal
            .mouse(button, true, true, row, column, held(event.modifiers));
    }

    fn end_selection(&mut self, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.selecting) {
            selection::keep(self.terminal.selected(), cx);
        }
    }

    fn mouse_up(&mut self, event: &MouseUpEvent, cx: &mut Context<Self>) {
        if event.button == MouseButton::Left {
            self.end_selection(cx);
        }
        if self.held.is_some()
            && self.held == button(event.button)
            && let Some(button) = self.held.take()
            && let Some((row, column, _)) = self.cell_at(event.position)
        {
            self.terminal
                .mouse(button, false, false, row, column, held(event.modifiers));
        }
    }

    fn scrolled(&mut self, event: &ScrollEvent, cx: &mut Context<Self>) {
        let Some(metrics) = self.metrics else { return };
        let notches = match event.delta {
            // Windows says how many lines the user chose for a notch.
            ScrollDelta::Lines(lines) => lines.y,
            ScrollDelta::Pixels(pixels) => pixels.y / metrics.cell.height,
        };
        if event.modifiers.control {
            return self.set_text_size(
                self.text_size + notches.signum() * f32::from(u8::from(notches != 0.)),
                cx,
            );
        }
        self.wheel += notches
            * if matches!(event.delta, ScrollDelta::Lines(_)) && notches.abs() <= 1. {
                NOTCH
            } else {
                1.
            };
        let lines = self.wheel.trunc();
        self.wheel -= lines;
        let lines = lines as i32;
        if lines == 0 {
            return;
        }
        if self.gives_mouse(event.modifiers) {
            if let Some((row, column, _)) = self.cell_at(event.position) {
                let button = if lines > 0 { Button::WheelUp } else { Button::WheelDown };
                // Programs move several lines for each one.
                for _ in 0..(lines.unsigned_abs().div_ceil(3)).min(10) {
                    let held = held(event.modifiers);
                    self.terminal.mouse(button, true, false, row, column, held);
                }
            }
        } else if self.is_connected() && self.screen.modes.wheel_is_arrows() {
            let arrow = if lines > 0 { "up" } else { "down" };
            if let Some(bytes) = encode_key(arrow, Held::default(), self.screen.modes) {
                self.terminal
                    .input(bytes.repeat(lines.unsigned_abs().min(100) as usize));
            }
        } else {
            self.terminal.scroll(lines);
        }
        cx.notify();
    }

    // Drawing.

    fn text(&self, frame: Frame, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let view = cx.entity();
        let focus = self.focus.clone();
        let composed = self.composed.clone();
        let origin = self.origin;
        canvas(
            |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |_, hitbox, window, cx| {
                window.set_cursor_style(CursorStyle::IBeam, &hitbox);
                let cursor = frame.cursor(origin);
                window.handle_input(&focus, ElementInputHandler::new(cursor, view.clone()), cx);
                frame.paint(origin, &composed, window, cx);
                let area = hitbox.id;
                let (down, moved, up, wheel) = (view.clone(), view.clone(), view.clone(), view);
                window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                    if phase == DispatchPhase::Bubble && area.is_hovered(window) {
                        down.update(cx, |view, cx| view.mouse_down(event, window, cx));
                    }
                });
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                    if phase == DispatchPhase::Bubble {
                        let hovered = area.is_hovered(window);
                        moved.update(cx, |view, cx| {
                            if !view.bar_moved(event, window, cx) {
                                view.mouse_moved(event, hovered, cx);
                            }
                        });
                    }
                });
                window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                    if phase == DispatchPhase::Bubble {
                        up.update(cx, |view, cx| {
                            view.bar_released(event.position, window, cx);
                            view.mouse_up(event, cx);
                        });
                    }
                });
                window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
                    if phase == DispatchPhase::Bubble && area.is_hovered(window) {
                        wheel.update(cx, |view, cx| view.scrolled(event, cx));
                    }
                });
            },
        )
        .absolute()
        .size_full()
    }

    fn bar(&self, metrics: Metrics, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let (cell, history) = (metrics.cell.height, self.screen.history);
        let scrolled = Scrolled {
            view: cell * self.screen.rows.len() as f32,
            hidden: cell * history as f32,
            above: cell * history.saturating_sub(self.screen.scrolled) as f32,
        };
        let view = cx.weak_entity();
        let go = Rc::new(move |above: Pixels, _: &mut Window, cx: &mut App| {
            _ = view.update(cx, |view, cx| {
                let above = (above / cell).round() as usize;
                view.terminal.scroll_to(history.saturating_sub(above));
                cx.notify();
            });
        });
        scroll_bar("history", scrolled, go, window, cx)
    }

    /// What the user has to know or to decide, over the first lines: the last ones matter more.
    fn strip(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        type Do = fn(&mut View, &mut Context<View>);
        let (text, actions): (String, Vec<(&str, Do)>) = if let Some(text) = &self.pasting {
            let lines = text.trim_end().lines().count().max(1);
            let question = tr(
                "Coller {} ligne(s) ? Chacune peut être exécutée aussitôt.",
                "Paste {} line(s)? Each of them may run at once.",
            );
            let refuse: Do = |view, cx| {
                view.pasting = None;
                cx.notify();
            };
            (
                question.replace("{}", &lines.to_string()),
                vec![
                    (tr("Coller", "Paste"), Self::paste_now),
                    (tr("Annuler", "Cancel"), refuse),
                ],
            )
        } else {
            match &self.link {
                Link::Connected => return None,
                Link::Connecting => (
                    tr("Connexion en cours...", "Connecting...").to_owned(),
                    vec![(tr("Fermer", "Close"), Self::close)],
                ),
                Link::Lost(failure) => (
                    lost(failure),
                    vec![
                        (tr("Reconnecter", "Reconnect"), Self::reconnect),
                        (tr("Fermer", "Close"), Self::close),
                    ],
                ),
            }
        };
        let actions = actions
            .into_iter()
            .map(|(caption, action)| {
                let view = cx.weak_entity();
                let run = move |(), window: &mut Window, cx: &mut App| {
                    _ = view.update(cx, |view, cx| {
                        view.focus.focus(window, cx);
                        action(view, cx);
                    });
                };
                (SharedString::from(caption), Rc::new(run) as widgets::Handler<()>)
            })
            .collect();
        Some(
            div()
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .h(theme::dp(30.))
                .occlude()
                .child(widgets::notice(text, actions, window, cx)),
        )
    }

    fn leave_hint(&self) -> Option<impl IntoElement + use<>> {
        self.hint.as_ref()?;
        let content = div()
            .px(theme::dp(12.))
            .py(theme::dp(6.))
            .rounded(theme::dp(5.))
            .bg(theme::notice())
            .child(widgets::text(
                tr("F11 pour quitter le plein écran", "F11 to leave full screen"),
                theme::on_notice(),
            ));
        Some(
            div()
                .absolute()
                .bottom(theme::dp(24.))
                .w_full()
                .flex()
                .justify_center()
                .child(content),
        )
    }

    #[cfg(test)]
    pub fn screen(&self) -> &Screen {
        &self.screen
    }

    #[cfg(test)]
    pub fn cursor_is_lit(&self) -> bool {
        self.lit
    }

    /// Where the text starts, and the size of a character.
    #[cfg(test)]
    pub fn first_cell(&self) -> (Point<Pixels>, gpui_kit::Size<Pixels>) {
        (self.origin, self.metrics.unwrap().cell)
    }

    #[cfg(test)]
    pub fn is_asking(&self) -> bool {
        self.pasting.is_some()
    }
}

fn lost(failure: &Failure) -> String {
    let text = tr("La connexion est perdue.", "The connection is lost.");
    if failure.detail.is_empty() {
        text.to_owned()
    } else {
        format!("{text} {}", failure.detail)
    }
}

/// Which key of the row above the letters, from 0 for 1. GPUI names a key by what it types, and on a French keyboard
/// that is `&` or `é`: then the key itself tells.
fn digit(key: &str) -> Option<usize> {
    const DIGIT_1: u16 = 0x31;
    const RIGHT_ALT: u16 = 0xa5;
    if let Ok(digit @ 1..=9) = key.parse::<usize>() {
        return Some(digit - 1);
    }
    let types = key.chars().count() == 1 && !key.chars().all(|c| c.is_ascii_alphanumeric());
    // The right one types characters.
    if !types || win::keyboard::is_held(RIGHT_ALT) {
        return None;
    }
    (0..9).find(|tile| win::keyboard::is_held(DIGIT_1 + *tile as u16))
}

fn held(modifiers: Modifiers) -> Held {
    Held {
        shift: modifiers.shift,
        alt: modifiers.alt,
        control: modifiers.control,
    }
}

fn button(button: MouseButton) -> Option<Button> {
    match button {
        MouseButton::Left => Some(Button::Left),
        MouseButton::Right => Some(Button::Right),
        MouseButton::Middle => Some(Button::Middle),
        MouseButton::Navigate(_) => None,
    }
}

impl Focusable for View {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for View {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.dark != Some(theme::is_dark()) {
            self.dark = Some(theme::is_dark());
            self.terminal.set_palette(draw::palette());
        }
        let metrics = Metrics::new(self.text_size, window);
        let changed = self.metrics.replace(metrics) != Some(metrics);
        let viewport = window.viewport_size();
        let room = size(
            viewport.width - scroll_bar_width() - self.side(viewport.width),
            viewport.height - px(self.top()),
        );
        let wanted: Size = metrics.fit(room);
        // A minimized window has no size, and the lines must not be cut for that.
        if room.width > px(100.) && room.height > px(40.) && (changed || self.terminal.size() != wanted) {
            self.terminal.resize(wanted);
        }
        self.origin = point(px(PADDING), px(PADDING + self.top()));
        self.terminal.read(&mut self.screen);
        let program = self.terminal.title();
        if self.program != program {
            self.program = program;
            self.show_title(cx);
        }
        self.rows.update(&self.screen, metrics, window);
        let focused = self.is_connected() && window.is_window_active() && self.focus.is_focused(window);
        self.follow_cursor(focused && !self.covered && self.pasting.is_none(), cx);
        let now = Instant::now();
        let animated = focused && !self.covered && win::window::has_animations();
        self.ink.follow(&self.screen, animated, now);
        if self.ink.is_moving(now) {
            window.request_animation_frame();
        }
        let frame = self
            .rows
            .frame(&self.screen, &self.ink, metrics, focused, self.lit, window);
        widgets::keep_all_keys(&self.focus, window, cx);

        let content = div()
            .absolute()
            .top(px(self.top()))
            .bottom_0()
            .left_0()
            .right(self.side(viewport.width))
            .child(
                div()
                    .key_context(CONTEXT)
                    .track_focus(&self.focus)
                    .on_key_down(cx.listener(Self::on_key))
                    .size_full()
                    .child(self.text(frame, cx)),
            )
            .child(self.bar(metrics, window, cx))
            .children(self.search_bar(window, cx))
            .children(self.strip(window, cx))
            .children(self.leave_hint())
            .children(self.drop_hint(DROP));
        div()
            .group(DROP)
            .on_drop(cx.listener(|view, paths: &ExternalPaths, _, cx| {
                view.send_files(paths.paths().to_vec(), None, cx);
            }))
            .relative()
            .size_full()
            .overflow_hidden()
            .bg(theme::terminal_ground())
            .child(content)
            .children(self.files_panel(window, cx))
            .children(self.stats(cx))
            .children(self.connection_bar(window, cx))
    }
}

/// Text that is typed: accents, AltGr, input methods.
impl EntityInputHandler for View {
    fn text_for_range(
        &mut self,
        _: Range<usize>,
        _: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        None
    }

    fn selected_text_range(&mut self, _: bool, _: &mut Window, _: &mut Context<Self>) -> Option<UTF16Selection> {
        let end = self.composed.encode_utf16().count();
        Some(UTF16Selection {
            range: end..end,
            reversed: false,
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        (!self.composed.is_empty()).then(|| 0..self.composed.encode_utf16().count())
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.composed.clear();
        cx.notify();
    }

    fn replace_text_in_range(&mut self, _: Option<Range<usize>>, text: &str, _: &mut Window, cx: &mut Context<Self>) {
        self.composed.clear();
        if self.is_connected() && self.pasting.is_none() {
            // The keys that send control characters came as keys.
            let typed: String = text.chars().filter(|c| !c.is_control()).collect();
            self.stay_lit();
            self.ink.key(Instant::now());
            self.terminal.input(typed);
        }
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        text: &str,
        _: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        text.clone_into(&mut self.composed);
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        _: Range<usize>,
        cursor: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        Some(cursor)
    }

    fn character_index_for_point(&mut self, _: Point<Pixels>, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        None
    }
}
