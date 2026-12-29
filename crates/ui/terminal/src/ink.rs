//! What is typed appears softly, what is erased goes the same way, and the cursor glides between them. Only beside the
//! cursor and only after a key: what programs write is drawn at once, and a terminal at rest draws nothing.

use std::time::{Duration, Instant};

use ssh::{Cursor, Row, Screen, Style};

/// For a letter to come or to go.
const LETTER: Duration = Duration::from_millis(150);
const GLIDE: Duration = Duration::from_millis(90);
/// Between a key and its echo: the server may be far.
const ECHO: Duration = Duration::from_millis(1000);
/// Cells. A completion or a word, not a line that a program writes.
const MOST: usize = 40;

#[derive(Clone, Debug, PartialEq)]
struct Letter {
    column: usize,
    text: char,
    style: Style,
}

struct Change {
    letter: Letter,
    row: usize,
    comes: bool,
    since: Instant,
}

/// One letter in one frame.
pub struct Moving {
    pub row: usize,
    pub column: usize,
    pub text: char,
    pub style: Style,
    pub comes: bool,
    /// From 0, not there, to 1.
    pub there: f32,
}

#[derive(Default)]
pub struct Ink {
    /// The last key.
    typed: Option<Instant>,
    /// The line of the cursor as last drawn.
    line: Vec<Letter>,
    cursor: Option<Cursor>,
    scrolled: (usize, usize),
    changes: Vec<Change>,
    /// Column and row, in cells, that the cursor left.
    glide: Option<((f32, f32), Instant)>,
}

/// Fast at first, soft at the end.
fn ease(since: Instant, lasts: Duration, now: Instant) -> f32 {
    let part = now.saturating_duration_since(since).as_secs_f32() / lasts.as_secs_f32();
    1. - (1. - part.clamp(0., 1.)).powi(3)
}

/// Without accents of their own character: they come with the line.
fn letters(row: &Row) -> Vec<Letter> {
    let spans = row.spans.iter();
    let letters = spans.flat_map(|span| {
        let cells = span.text.chars().enumerate();
        cells.map(|(index, text)| Letter {
            column: span.column + index,
            text,
            style: span.style,
        })
    });
    let is_mark = |c: char| matches!(c, '\u{300}'..='\u{36f}' | '\u{200b}'..='\u{200f}' | '\u{fe00}'..='\u{fe0f}');
    letters
        .filter(|letter| !letter.text.is_whitespace() && !is_mark(letter.text))
        .collect()
}

impl Ink {
    pub fn key(&mut self, now: Instant) {
        self.typed = Some(now);
    }

    /// Before each drawing. `animated`: Windows allows it, and somebody sees it.
    pub fn follow(&mut self, screen: &Screen, animated: bool, now: Instant) {
        let was_typed = self
            .typed
            .is_some_and(|typed| now.saturating_duration_since(typed) < ECHO);
        let line = screen
            .cursor
            .map(|cursor| letters(&screen.rows[cursor.row]))
            .unwrap_or_default();
        let scrolled = (screen.scrolled, screen.history);
        let is_same_place = std::mem::replace(&mut self.scrolled, scrolled) == scrolled;
        let before = std::mem::replace(&mut self.cursor, screen.cursor);
        let old = std::mem::replace(&mut self.line, line);
        let (Some(from), Some(to)) = (before, screen.cursor) else {
            return self.stop();
        };
        if !animated || !was_typed || !is_same_place {
            return self.stop();
        }
        if (from.row, from.column) != (to.row, to.column) {
            let is_near = from.row.abs_diff(to.row) <= 2 && from.column.abs_diff(to.column) <= MOST;
            // From where it is seen now.
            let seen = self.glide_from(from, now);
            self.glide = is_near.then_some((seen, now));
        }
        if from.row != to.row {
            self.changes.clear();
            return;
        }
        // What has another letter by now is over.
        let is_there = |letter: &Letter| self.line.contains(letter);
        let has_letter = |column: usize| self.line.iter().any(|letter| letter.column == column);
        self.changes.retain(|change| {
            let is_right = if change.comes {
                is_there(&change.letter)
            } else {
                !has_letter(change.letter.column)
            };
            is_right && change.row == to.row && now.saturating_duration_since(change.since) < LETTER
        });
        let (first, last) = (from.column.min(to.column), from.column.max(to.column));
        if last - first > MOST {
            return;
        }
        let between = |letter: &&Letter| (first..last).contains(&letter.column);
        let comes = to.column > from.column;
        let changed: Vec<_> = if comes {
            let new = self.line.iter().filter(between);
            new.filter(|letter| !old.contains(letter)).cloned().collect()
        } else {
            let gone = old.iter().filter(between);
            gone.filter(|letter| !has_letter(letter.column)).cloned().collect()
        };
        self.changes.extend(changed.into_iter().map(|letter| Change {
            letter,
            row: to.row,
            comes,
            since: now,
        }));
    }

    fn stop(&mut self) {
        self.changes.clear();
        self.glide = None;
    }

    pub fn is_moving(&self, now: Instant) -> bool {
        let lasts = |since: Instant, lasts: Duration| now.saturating_duration_since(since) < lasts;
        self.glide.is_some_and(|(_, since)| lasts(since, GLIDE))
            || self.changes.iter().any(|change| lasts(change.since, LETTER))
    }

    pub fn moving(&self, now: Instant) -> impl Iterator<Item = Moving> {
        self.changes.iter().filter_map(move |change| {
            let part = ease(change.since, LETTER, now);
            (part < 1.).then_some(Moving {
                row: change.row,
                column: change.letter.column,
                text: change.letter.text,
                style: change.letter.style,
                comes: change.comes,
                there: if change.comes { part } else { 1. - part },
            })
        })
    }

    /// Column and row of the cursor, in cells.
    pub fn cursor(&self, now: Instant) -> Option<(f32, f32)> {
        self.cursor.map(|cursor| self.glide_from(cursor, now))
    }

    fn glide_from(&self, to: Cursor, now: Instant) -> (f32, f32) {
        let to = (to.column as f32, to.row as f32);
        let Some((from, since)) = self.glide else { return to };
        let part = ease(since, GLIDE, now);
        (from.0 + (to.0 - from.0) * part, from.1 + (to.1 - from.1) * part)
    }
}

#[cfg(test)]
mod tests {
    use ssh::{Size, Terminal};

    use super::*;

    struct Bench {
        terminal: Terminal,
        screen: Screen,
        ink: Ink,
        now: Instant,
    }

    impl Bench {
        fn new() -> Self {
            let mut bench = Self {
                terminal: Terminal::new(Size::default()),
                screen: Screen::default(),
                ink: Ink::default(),
                now: Instant::now(),
            };
            bench.show("$ ", 0);
            bench
        }

        /// After so many milliseconds.
        fn show(&mut self, text: &str, after: u64) {
            self.now += Duration::from_millis(after);
            self.terminal.show(text);
            self.terminal.read(&mut self.screen);
            self.ink.follow(&self.screen, true, self.now);
        }

        fn moving(&self) -> Vec<(char, bool)> {
            self.ink
                .moving(self.now)
                .map(|letter| (letter.text, letter.comes))
                .collect()
        }
    }

    #[test]
    fn typed_letters_come_and_erased_ones_go() {
        let mut bench = Bench::new();
        bench.ink.key(bench.now);
        bench.show("l", 20);
        bench.show("s", 40);
        assert_eq!(bench.moving(), [('l', true), ('s', true)]);
        // Between the last place and the new one.
        let (column, row) = bench.ink.cursor(bench.now).unwrap();
        assert!((2. ..4.).contains(&column) && row == 0., "{column}");
        bench.show("", 200);
        assert!(bench.moving().is_empty() && !bench.ink.is_moving(bench.now));
        assert_eq!(bench.ink.cursor(bench.now), Some((4., 0.)));

        bench.ink.key(bench.now);
        bench.show("\x08 \x08", 20);
        assert_eq!(bench.moving(), [('s', false)]);
        // Another letter in its place.
        bench.show("x", 20);
        assert_eq!(bench.moving(), [('x', true)]);
    }

    #[test]
    fn what_programs_write_is_there_at_once() {
        let mut bench = Bench::new();
        bench.show("hello", 0);
        assert!(!bench.ink.is_moving(bench.now), "no key");
        bench.ink.key(bench.now);
        bench.show("\r\nfile1  file2\r\n$ ", 20);
        assert!(bench.moving().is_empty(), "other lines");
        bench.ink.key(bench.now);
        bench.show(&"x".repeat(MOST + 1), 20);
        assert!(bench.moving().is_empty(), "too much for a key");
        bench.ink.key(bench.now);
        bench.terminal.show("a");
        bench.terminal.read(&mut bench.screen);
        bench.ink.follow(&bench.screen, false, bench.now);
        assert!(!bench.ink.is_moving(bench.now), "Windows does not want any");
    }
}
