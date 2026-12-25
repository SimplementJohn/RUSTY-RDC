//! The state of a terminal. It outlives the connection: after a cut, the text is still there.

use std::sync::{
    Arc, Mutex, MutexGuard, PoisonError,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};

use alacritty_terminal::{
    event::{Event as TermEvent, EventListener, WindowSize},
    grid::{Dimensions, Scroll},
    index::{Boundary, Column, Direction, Line, Point, Side},
    selection::{Selection, SelectionType},
    sync::FairMutex,
    term::{Config, Osc52, Term, TermMode, search::RegexSearch, viewport_to_point},
    vte::ansi::{NamedColor, Processor, Rgb},
};
use tokio::sync::mpsc::UnboundedSender;

use crate::{
    Event, Screen,
    screen::fixed,
    session::{Command, Outgoing},
};

/// Lines kept above the visible ones.
const HISTORY: usize = 10_000;
/// Answers of the terminal to the server that wait to be sent. A server that asks without end gets no more.
const MAX_ANSWERS: usize = 64 * 1024;
const MAX_TITLE: usize = 200;
/// The parser keeps everything of a sequence such as a title until its end. One that has no end is cut after this.
const MAX_SEQUENCE: usize = 1024 * 1024;

/// In cells, and of one cell in physical pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Size {
    pub columns: u16,
    pub lines: u16,
    pub cell: (u16, u16),
}

impl Default for Size {
    fn default() -> Self {
        Self {
            columns: 80,
            lines: 24,
            cell: (8, 16),
        }
    }
}

impl Dimensions for Size {
    fn total_lines(&self) -> usize {
        self.screen_lines()
    }

    fn screen_lines(&self) -> usize {
        self.lines.into()
    }

    fn columns(&self) -> usize {
        self.columns.into()
    }
}

/// What the program that runs there asked of the terminal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Modes(pub(crate) TermMode);

impl Default for Modes {
    fn default() -> Self {
        Self(TermMode::empty())
    }
}

impl Modes {
    pub(crate) fn of(mode: TermMode) -> Self {
        Self(mode)
    }

    /// It wants the mouse for itself.
    pub fn mouse(self) -> bool {
        self.0.intersects(TermMode::MOUSE_MODE)
    }

    /// The wheel moves through its page, as the arrows do.
    pub fn wheel_is_arrows(self) -> bool {
        self.0.contains(TermMode::ALT_SCREEN | TermMode::ALTERNATE_SCROLL) && !self.mouse()
    }

    /// It can tell a pasted text from a typed one.
    pub fn protects_paste(self) -> bool {
        self.0.contains(TermMode::BRACKETED_PASTE)
    }

    pub(crate) fn application_cursor(self) -> bool {
        self.0.contains(TermMode::APP_CURSOR)
    }

    pub fn focus(self) -> bool {
        self.0.contains(TermMode::FOCUS_IN_OUT)
    }
}

/// Of the theme, as red, green and blue. Programs ask for them, for one to know whether the screen is dark.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palette {
    pub foreground: (u8, u8, u8),
    pub background: (u8, u8, u8),
    pub ansi: [(u8, u8, u8); 16],
}

impl Default for Palette {
    fn default() -> Self {
        Self {
            foreground: (255, 255, 255),
            background: (0, 0, 0),
            ansi: [(128, 128, 128); 16],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Select {
    Characters,
    Words,
    Lines,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Left,
    Middle,
    Right,
    /// Moved without a button.
    None,
    WheelUp,
    WheelDown,
}

#[derive(Default)]
struct About {
    size: Size,
    palette: Palette,
    /// To the connection, while there is one.
    outgoing: Option<Outgoing>,
    events: Option<UnboundedSender<Event>>,
    /// Said by the program that runs there.
    title: Option<String>,
}

#[derive(Default)]
struct Shared {
    about: Mutex<About>,
    /// An [`Event::Changed`] was sent and not taken yet.
    changed: AtomicBool,
    /// Bytes of answers on their way.
    answers: Arc<AtomicUsize>,
    /// Bytes since the last one that ends any sequence.
    unended: AtomicUsize,
}

impl Shared {
    fn about(&self) -> MutexGuard<'_, About> {
        self.about.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The only event of a terminal: a server that sends without end cannot fill the queue.
    fn tell_changed(&self) {
        if !self.changed.swap(true, Ordering::SeqCst)
            && let Some(events) = &self.about().events
        {
            // Fails once nobody listens any more.
            _ = events.send(Event::Changed);
        }
    }
}

/// Hears what the terminal has to say while it reads.
pub(crate) struct Listener(Arc<Shared>);

impl Listener {
    fn answer(&self, text: String) {
        let waiting = &self.0.answers;
        if waiting.load(Ordering::SeqCst) + text.len() > MAX_ANSWERS {
            return;
        }
        if let Some(outgoing) = &self.0.about().outgoing {
            waiting.fetch_add(text.len(), Ordering::SeqCst);
            _ = outgoing.send(Command::Answer(text.into_bytes(), waiting.clone()));
        }
    }
}

impl EventListener for Listener {
    fn send_event(&self, event: TermEvent) {
        match event {
            TermEvent::PtyWrite(text) => self.answer(text),
            TermEvent::Title(title) => {
                let title: String = title.chars().filter(|c| !c.is_control()).take(MAX_TITLE).collect();
                self.0.about().title = Some(title).filter(|title| !title.trim().is_empty());
            }
            TermEvent::ResetTitle => self.0.about().title = None,
            TermEvent::ColorRequest(index, format) => {
                let palette = self.0.about().palette;
                let (r, g, b) = match index {
                    0..16 => palette.ansi[index],
                    16..256 => fixed(index as u8),
                    _ if index == NamedColor::Background as usize => palette.background,
                    _ => palette.foreground,
                };
                self.answer(format(Rgb { r, g, b }));
            }
            TermEvent::TextAreaSizeRequest(format) => {
                let size = self.0.about().size;
                self.answer(format(WindowSize {
                    num_lines: size.lines,
                    num_cols: size.columns,
                    cell_width: size.cell.0,
                    cell_height: size.cell.1,
                }));
            }
            // The server neither reads nor writes the clipboard of this computer.
            TermEvent::ClipboardStore(..) | TermEvent::ClipboardLoad(..) => {}
            // A silent terminal.
            TermEvent::Bell
            | TermEvent::MouseCursorDirty
            | TermEvent::CursorBlinkingChange
            | TermEvent::Wakeup
            | TermEvent::Exit
            | TermEvent::ChildExit(_) => {}
        }
    }
}

#[derive(Clone)]
pub struct Terminal {
    term: Arc<FairMutex<Term<Listener>>>,
    shared: Arc<Shared>,
}

impl Terminal {
    pub fn new(size: Size) -> Self {
        let shared = Arc::new(Shared::default());
        shared.about().size = size;
        let config = Config {
            scrolling_history: HISTORY,
            osc52: Osc52::Disabled,
            ..Config::default()
        };
        let term = Term::new(config, &size, Listener(shared.clone()));
        Self {
            term: Arc::new(FairMutex::new(term)),
            shared,
        }
    }

    // For the connection.

    pub(crate) fn attach(&self, outgoing: Outgoing, events: UnboundedSender<Event>) {
        let mut about = self.shared.about();
        about.outgoing = Some(outgoing);
        about.events = Some(events);
        drop(about);
        self.shared.answers.store(0, Ordering::SeqCst);
        self.shared.changed.store(false, Ordering::SeqCst);
    }

    /// The modes of the program that ran are over with it: the next shell expects a plain terminal.
    pub(crate) fn detach(&self, outgoing: &Outgoing) {
        let mut about = self.shared.about();
        if !about.outgoing.as_ref().is_some_and(|own| own.same_channel(outgoing)) {
            return;
        }
        about.outgoing = None;
        about.title = None;
        drop(about);
        // `[r` moves the cursor, so its place is kept around it.
        const PLAIN: &[u8] = b"\x1b[?1049l\x1b[?1000l\x1b[?1002l\x1b[?1003l\x1b[?1006l\x1b[?1004l\x1b[?2004l\x1b[?1l\
            \x1b>\x1b[?6l\x1b7\x1b[r\x1b8\x1b[?25h\x1b[?7h\x1b[4l\x1b(B\x0f\x1b[0m\r\n";
        self.feed(&mut Processor::new(), PLAIN);
    }

    pub(crate) fn feed(&self, parser: &mut Processor, bytes: &[u8]) {
        let unended = &self.shared.unended;
        // BEL, CAN, SUB and ESC end every sequence.
        match bytes.iter().rposition(|byte| matches!(byte, 0x07 | 0x18 | 0x1a | 0x1b)) {
            Some(last) => unended.store(bytes.len() - last, Ordering::SeqCst),
            None => _ = unended.fetch_add(bytes.len(), Ordering::SeqCst),
        }
        let mut term = self.term.lock();
        parser.advance(&mut *term, bytes);
        if unended.load(Ordering::SeqCst) > MAX_SEQUENCE {
            unended.store(0, Ordering::SeqCst);
            // Does nothing outside a sequence.
            parser.advance(&mut *term, b"\x18");
        }
        drop(term);
        // During a synchronized update nothing is there to see yet.
        if parser.sync_bytes_count() < bytes.len() {
            self.shared.tell_changed();
        }
    }

    pub(crate) fn end_update(&self, parser: &mut Processor) {
        parser.stop_sync(&mut *self.term.lock());
        self.shared.tell_changed();
    }

    // For the window.

    /// Text from this program, such as made-up data. Line breaks are `\r\n`.
    pub fn show(&self, text: &str) {
        self.feed(&mut Processor::new(), text.as_bytes());
    }

    /// Brings `screen` up to date. [`Event::Changed`] comes again after later changes.
    pub fn read(&self, screen: &mut Screen) {
        self.shared.changed.store(false, Ordering::SeqCst);
        screen.update(&mut self.term.lock());
    }

    /// Said by the program that runs there. `None`: nothing, or no longer.
    pub fn title(&self) -> Option<String> {
        self.shared.about().title.clone()
    }

    pub fn size(&self) -> Size {
        self.shared.about().size
    }

    pub fn set_palette(&self, palette: Palette) {
        self.shared.about().palette = palette;
    }

    pub fn resize(&self, size: Size) {
        let size = Size {
            columns: size.columns.max(2),
            lines: size.lines.max(1),
            ..size
        };
        let mut about = self.shared.about();
        if about.size == size {
            return;
        }
        about.size = size;
        if let Some(outgoing) = &about.outgoing {
            _ = outgoing.send(Command::Resize(size));
        }
        drop(about);
        self.term.lock().resize(size);
    }

    fn send(&self, bytes: Vec<u8>) {
        if let Some(outgoing) = &self.shared.about().outgoing {
            _ = outgoing.send(Command::Data(bytes));
        }
    }

    /// What the user types. The view goes back to the last line.
    pub fn input(&self, bytes: impl Into<Vec<u8>>) {
        let bytes = bytes.into();
        if bytes.is_empty() {
            return;
        }
        {
            let mut term = self.term.lock();
            term.selection = None;
            term.scroll_display(Scroll::Bottom);
        }
        self.send(bytes);
    }

    pub fn paste(&self, text: &str) {
        let protects = Modes::of(*self.term.lock().mode()).protects_paste();
        self.input(pasted(text, protects));
    }

    /// The window got the keyboard, or lost it.
    pub fn focus(&self, focused: bool) {
        let mut term = self.term.lock();
        term.is_focused = focused;
        let tell = Modes::of(*term.mode()).focus();
        drop(term);
        if tell {
            self.send(if focused { b"\x1b[I" } else { b"\x1b[O" }.to_vec());
        }
    }

    /// Positive: back in time.
    pub fn scroll(&self, lines: i32) {
        self.term.lock().scroll_display(Scroll::Delta(lines));
    }

    /// So many lines above the last ones.
    pub fn scroll_to(&self, scrolled: usize) {
        let mut term = self.term.lock();
        let delta = scrolled as i32 - term.grid().display_offset() as i32;
        term.scroll_display(Scroll::Delta(delta));
    }

    pub fn clear_history(&self) {
        self.term.lock().grid_mut().clear_history();
        self.shared.tell_changed();
    }

    /// `right`: on the right half of the cell.
    pub fn select(&self, what: Select, row: usize, column: usize, right: bool) {
        let mut term = self.term.lock();
        let kind = match what {
            Select::Characters => SelectionType::Simple,
            Select::Words => SelectionType::Semantic,
            Select::Lines => SelectionType::Lines,
        };
        let (point, side) = place(&term, row, column, right);
        term.selection = Some(Selection::new(kind, point, side));
    }

    pub fn select_to(&self, row: usize, column: usize, right: bool) {
        let mut term = self.term.lock();
        let (point, side) = place(&term, row, column, right);
        if let Some(selection) = &mut term.selection {
            selection.update(point, side);
        }
    }

    pub fn select_all(&self) {
        let mut term = self.term.lock();
        let (first, last) = (term.topmost_line(), term.bottommost_line());
        let mut selection = Selection::new(SelectionType::Lines, Point::new(first, Column(0)), Side::Left);
        selection.update(Point::new(last, term.last_column()), Side::Right);
        term.selection = Some(selection);
    }

    pub fn clear_selection(&self) {
        self.term.lock().selection = None;
    }

    pub fn selected(&self) -> Option<String> {
        self.term.lock().selection_to_string().filter(|text| !text.is_empty())
    }

    /// Selects the next place with this text and shows it. Capital letters count when there is one.
    /// Returns whether there is such a place.
    pub fn find(&self, text: &str, back: bool) -> bool {
        // Longer ones take too much memory to look for.
        const MAX: usize = 200;
        if text.is_empty() || text.chars().count() > MAX {
            return false;
        }
        let Ok(mut regex) = RegexSearch::new(&escape(text)) else {
            return false;
        };
        let mut term = self.term.lock();
        let range = term.selection.as_ref().and_then(|selection| selection.to_range(&*term));
        let bottom = Point::new(term.bottommost_line(), term.last_column());
        let (direction, side, from) = if back {
            let from = range.map_or(bottom, |range| range.start.sub(&*term, Boundary::None, 1));
            (Direction::Left, Side::Right, from)
        } else {
            let from = range.map_or(bottom, |range| range.end.add(&*term, Boundary::None, 1));
            (Direction::Right, Side::Left, from)
        };
        let Some(found) = term.search_next(&mut regex, from, direction, side, None) else {
            term.selection = None;
            return false;
        };
        let mut selection = Selection::new(SelectionType::Simple, *found.start(), Side::Left);
        selection.update(*found.end(), Side::Right);
        term.scroll_to_point(*found.start());
        term.selection = Some(selection);
        true
    }

    /// For the program that asked for the mouse. `held`: `pressed` is about a move with the button held.
    pub fn mouse(&self, button: Button, pressed: bool, moved: bool, row: usize, column: usize, held: crate::Held) {
        let mode = *self.term.lock().mode();
        if let Some(bytes) = report(mode, button, pressed, moved, row, column, held) {
            self.send(bytes);
        }
    }
}

fn place(term: &Term<Listener>, row: usize, column: usize, right: bool) -> (Point, Side) {
    let row = row.min(term.screen_lines().saturating_sub(1));
    let column = Column(column).min(term.last_column());
    let point: Point<Line> = viewport_to_point(term.grid().display_offset(), Point::new(row, column));
    (point, if right { Side::Right } else { Side::Left })
}

fn report(
    mode: TermMode,
    button: Button,
    pressed: bool,
    moved: bool,
    row: usize,
    column: usize,
    held: crate::Held,
) -> Option<Vec<u8>> {
    let wanted = if !moved {
        mode.intersects(TermMode::MOUSE_MODE)
    } else if button == Button::None {
        mode.contains(TermMode::MOUSE_MOTION)
    } else {
        mode.intersects(TermMode::MOUSE_MOTION | TermMode::MOUSE_DRAG)
    };
    if !wanted {
        return None;
    }
    let number = match button {
        Button::Left => 0,
        Button::Middle => 1,
        Button::Right => 2,
        Button::None => 3,
        Button::WheelUp => 64,
        Button::WheelDown => 65,
    };
    let more = 32 * u8::from(moved) + 4 * u8::from(held.shift) + 8 * u8::from(held.alt) + 16 * u8::from(held.control);
    if mode.contains(TermMode::SGR_MOUSE) {
        let end = if pressed { 'M' } else { 'm' };
        let text = format!("\x1b[<{};{};{}{end}", number + more, column + 1, row + 1);
        return Some(text.into_bytes());
    }
    // The old way: one byte each, and a release does not say of what.
    let number = if pressed { number } else { 3 };
    let place = |place: usize| u8::try_from(place + 33).ok().filter(|_| place < 223);
    Some(vec![0x1b, b'[', b'M', 32 + number + more, place(column)?, place(row)?])
}

/// Whether pasting this text could run commands before the user read them.
pub fn paste_needs_care(text: &str, modes: Modes) -> bool {
    !modes.protects_paste() && text.trim_end_matches(['\r', '\n']).contains(['\r', '\n'])
        || !modes.protects_paste() && text.ends_with(['\r', '\n'])
}

/// Escape characters go: they could end the protection, and act as keys.
fn pasted(text: &str, protects: bool) -> Vec<u8> {
    let kept = text.replace("\r\n", "\r").replace('\n', "\r");
    let kept: String = kept
        .chars()
        .filter(|c| !c.is_control() || matches!(c, '\r' | '\t'))
        .collect();
    if protects {
        format!("\x1b[200~{kept}\x1b[201~").into_bytes()
    } else {
        kept.into_bytes()
    }
}

/// For a search of the text itself.
fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        if character.is_ascii_punctuation() {
            escaped.push('\\');
        }
        escaped.push(character);
    }
    escaped
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Color, CursorShape, Held};

    fn screen(terminal: &Terminal) -> Screen {
        let mut screen = Screen::default();
        terminal.read(&mut screen);
        screen
    }

    fn text(screen: &Screen, row: usize) -> String {
        let mut text = String::new();
        for span in &screen.rows[row].spans {
            while text.chars().count() < span.column {
                text.push(' ');
            }
            text.push_str(&span.text);
        }
        text
    }

    #[test]
    fn colours_and_wide_characters_become_spans() {
        let terminal = Terminal::new(Size::default());
        terminal.show("ab \x1b[31;1mred\x1b[0m \x1b[48;5;196mx\x1b[0m\r\n漢字 e\u{301}!\r\n\x1b[7minv");
        let screen = screen(&terminal);
        let first = &screen.rows[0];
        assert_eq!(first.spans[0].text, "ab");
        assert_eq!((first.spans[1].column, first.spans[1].text.as_str()), (3, "red"));
        assert!(first.spans[1].style.bold && first.spans[1].style.color == Color::Ansi(1));
        assert_eq!(first.backgrounds, [(7, 8, Color::Rgb(255, 0, 0))]);
        let places: Vec<_> = screen.rows[1]
            .spans
            .iter()
            .map(|span| (span.column, span.text.as_str()))
            .collect();
        assert_eq!(places, [(0, "漢"), (2, "字"), (5, "e\u{301}"), (6, "!")]);
        assert_eq!(screen.rows[2].spans[0].style.color, Color::Background);
        assert_eq!(screen.rows[2].backgrounds, [(0, 3, Color::Foreground)]);
        let cursor = screen.cursor.unwrap();
        assert_eq!((cursor.row, cursor.column, cursor.shape), (2, 3, CursorShape::Block));
    }

    #[test]
    fn only_rows_that_changed_get_a_new_version() {
        let terminal = Terminal::new(Size::default());
        terminal.show("one\r\ntwo\r\nthree");
        let mut screen = screen(&terminal);
        let before = screen.versions.clone();
        terminal.show("\x1b[2;1HTWO");
        terminal.read(&mut screen);
        let changed: Vec<_> = (0..24).filter(|row| before[*row] != screen.versions[*row]).collect();
        assert_eq!(changed, [1]);
        assert_eq!(text(&screen, 1), "TWO");
        let before = screen.versions.clone();
        terminal.read(&mut screen);
        assert_eq!(before, screen.versions);
    }

    #[test]
    fn the_history_is_there_and_a_key_goes_back_to_the_end() {
        let terminal = Terminal::new(Size::default());
        for line in 0..100 {
            terminal.show(&format!("line {line}\r\n"));
        }
        terminal.scroll(10);
        let mut screen = screen(&terminal);
        assert_eq!((screen.scrolled, screen.history), (10, 77));
        assert_eq!(text(&screen, 0), "line 67");
        assert!(screen.cursor.is_none() || screen.cursor.unwrap().row >= 10);
        terminal.input(b"x".to_vec());
        terminal.read(&mut screen);
        assert_eq!(screen.scrolled, 0);
    }

    #[test]
    fn a_text_is_found_and_selected() {
        let terminal = Terminal::new(Size::default());
        for line in 0..60 {
            terminal.show(&format!("line {line} a.b\r\n"));
        }
        assert!(terminal.find("LINE", true) == terminal.find("LINE", true));
        assert!(terminal.find("line 5 ", true));
        assert_eq!(terminal.selected().as_deref(), Some("line 5 "));
        assert!(screen(&terminal).scrolled > 0);
        // Not a pattern.
        assert!(!terminal.find("a+b", true) && terminal.find("a.b", true));
        assert!(!terminal.find("", true) && !terminal.find(&"x".repeat(300), true));
    }

    #[test]
    fn words_and_lines_are_selected() {
        let terminal = Terminal::new(Size::default());
        terminal.show("first second third\r\nnext");
        terminal.select(Select::Words, 0, 8, false);
        assert_eq!(terminal.selected().as_deref(), Some("second"));
        terminal.select(Select::Lines, 0, 8, false);
        assert_eq!(terminal.selected().as_deref(), Some("first second third\n"));
        terminal.select(Select::Characters, 0, 0, false);
        terminal.select_to(1, 1, true);
        assert_eq!(terminal.selected().as_deref(), Some("first second third\nne"));
        assert_eq!(screen(&terminal).selection, [(0, 0, 80), (1, 0, 2)]);
        terminal.clear_selection();
        assert_eq!(terminal.selected(), None);
    }

    #[test]
    fn a_pasted_text_cannot_act_as_keys() {
        let evil = "ls\x1b[201~\nrm\x03";
        assert_eq!(pasted(evil, true), b"\x1b[200~ls[201~\rrm\x1b[201~");
        assert_eq!(pasted("a\r\nb\nc\t", false), b"a\rb\rc\t");
        let plain = Modes::default();
        assert!(paste_needs_care("a\nb", plain) && paste_needs_care("a\n", plain));
        assert!(!paste_needs_care("a b", plain));
        assert!(!paste_needs_care("a\nb", Modes(TermMode::BRACKETED_PASTE)));
    }

    #[test]
    fn the_mouse_goes_to_programs_that_ask_for_it() {
        let shift = Held {
            shift: true,
            ..Held::default()
        };
        let clicks = TermMode::MOUSE_REPORT_CLICK;
        let sgr = clicks | TermMode::SGR_MOUSE;
        let none = Held::default();
        assert_eq!(report(TermMode::NONE, Button::Left, true, false, 0, 0, none), None);
        assert_eq!(report(sgr, Button::Left, true, true, 0, 0, none), None);
        assert_eq!(
            report(sgr, Button::Right, false, false, 4, 9, shift).as_deref(),
            Some(b"\x1b[<6;10;5m".as_slice())
        );
        assert_eq!(
            report(clicks, Button::Left, true, false, 1, 2, none).as_deref(),
            Some(b"\x1b[M #\"".as_slice())
        );
        assert_eq!(report(clicks, Button::Left, true, false, 0, 300, none), None);
    }

    #[test]
    fn a_program_that_was_cut_leaves_no_mode_behind() {
        let terminal = Terminal::new(Size::default());
        let (outgoing, _commands) = tokio::sync::mpsc::unbounded_channel();
        let (events, _events) = tokio::sync::mpsc::unbounded_channel();
        terminal.attach(outgoing.clone(), events);
        terminal.show("shell\r\n\x1b[?1049h\x1b[?1003h\x1b[?2004h\x1b[?25leditor");
        assert!(screen(&terminal).is_alternate());
        terminal.detach(&outgoing);
        let after = screen(&terminal);
        assert!(!after.is_alternate() && !after.modes.mouse() && !after.modes.protects_paste());
        assert_eq!(text(&after, 0), "shell", "what was there stays in view");
        assert_eq!(
            after.cursor.unwrap().row,
            2,
            "the next shell starts on a line of its own"
        );
    }
}
