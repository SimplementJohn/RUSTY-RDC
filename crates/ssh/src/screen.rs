//! What a terminal shows, ready to draw: only the rows that changed are read again.

use alacritty_terminal::{
    grid::Dimensions as _,
    index::{Column, Line},
    term::{
        Term, TermDamage, TermMode,
        cell::{Cell, Flags},
        color::Colors,
        point_to_viewport,
    },
    vte::ansi::{self, NamedColor},
};

use crate::terminal::{Listener, Modes};

/// Accents and the like on one character. More would only slow the drawing down.
const MAX_MARKS: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Color {
    Foreground,
    Background,
    /// One of the 16 colours of the theme.
    Ansi(u8),
    Rgb(u8, u8, u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Style {
    pub color: Color,
    pub bold: bool,
    pub italic: bool,
    pub dim: bool,
    pub underline: bool,
    pub strike: bool,
}

/// Characters next to each other with the same style. A character two cells wide is alone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Span {
    pub column: usize,
    pub text: String,
    pub style: Style,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Row {
    pub spans: Vec<Span>,
    /// From a column to the one after the last, where the background is not that of the terminal.
    pub backgrounds: Vec<(usize, usize, Color)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CursorShape {
    Block,
    Beam,
    Underline,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cursor {
    pub row: usize,
    pub column: usize,
    pub shape: CursorShape,
    pub wide: bool,
}

/// The visible part of the terminal, as last read by [`crate::Terminal::read`].
#[derive(Default)]
pub struct Screen {
    pub columns: usize,
    pub rows: Vec<Row>,
    /// One for each row. It grows when the row changes, and never comes back to an old value.
    pub versions: Vec<u64>,
    pub cursor: Option<Cursor>,
    /// Row, first column, and the one after the last.
    pub selection: Vec<(usize, usize, usize)>,
    pub modes: Modes,
    /// Lines above the visible ones that the user scrolled back to, and all there are.
    pub scrolled: usize,
    pub history: usize,
    version: u64,
}

impl Screen {
    pub(crate) fn update(&mut self, term: &mut Term<Listener>) {
        let (columns, lines) = (term.columns(), term.screen_lines());
        let resized = self.columns != columns || self.rows.len() != lines;
        let damaged: Option<Vec<usize>> = match term.damage() {
            TermDamage::Full => None,
            TermDamage::Partial(lines) => Some(lines.map(|line| line.line).collect()),
        };
        term.reset_damage();
        if resized {
            self.columns = columns;
            self.rows = vec![Row::default(); lines];
            self.version += 1;
            self.versions = vec![self.version; lines];
        }
        let offset = term.grid().display_offset();
        let mut refresh = |row: usize| {
            let line = Line(row as i32 - offset as i32);
            let new = read_row(&term.grid()[line][..Column(columns)], term.colors());
            // The line of the cursor always counts as changed.
            if self.rows[row] != new {
                self.rows[row] = new;
                self.version += 1;
                self.versions[row] = self.version;
            }
        };
        match damaged.filter(|_| !resized) {
            Some(rows) => rows.into_iter().filter(|row| *row < lines).for_each(&mut refresh),
            None => (0..lines).for_each(&mut refresh),
        }

        let content = term.renderable_content();
        self.scrolled = offset;
        self.history = term.grid().history_size();
        self.modes = Modes::of(content.mode);
        let shape = match content.cursor.shape {
            ansi::CursorShape::Hidden => None,
            ansi::CursorShape::Beam => Some(CursorShape::Beam),
            ansi::CursorShape::Underline => Some(CursorShape::Underline),
            ansi::CursorShape::Block | ansi::CursorShape::HollowBlock => Some(CursorShape::Block),
        };
        self.cursor = shape.and_then(|shape| {
            let at = point_to_viewport(offset, content.cursor.point).filter(|at| at.line < lines)?;
            Some(Cursor {
                row: at.line,
                column: at.column.0,
                shape,
                wide: term.grid()[content.cursor.point].flags.contains(Flags::WIDE_CHAR),
            })
        });
        self.selection.clear();
        if let Some(range) = content.selection {
            for row in 0..lines {
                let line = Line(row as i32 - offset as i32);
                if line < range.start.line || line > range.end.line {
                    continue;
                }
                let first = if line == range.start.line {
                    range.start.column.0
                } else {
                    0
                };
                let last = if line == range.end.line {
                    range.end.column.0 + 1
                } else {
                    columns
                };
                self.selection.push((row, first, last.min(columns)));
            }
        }
    }

    /// Whether a full-screen program such as an editor runs.
    pub fn is_alternate(&self) -> bool {
        self.modes.0.contains(TermMode::ALT_SCREEN)
    }
}

fn read_row(cells: &[Cell], colors: &Colors) -> Row {
    let mut row = Row::default();
    // Whether the last span can go on in the next cell.
    let mut open = false;
    for (column, cell) in cells.iter().enumerate() {
        let (mut color, mut ground) = (resolve(cell.fg, colors), resolve(cell.bg, colors));
        if cell.flags.contains(Flags::INVERSE) {
            std::mem::swap(&mut color, &mut ground);
        }
        if ground != Color::Background {
            match row.backgrounds.last_mut() {
                Some((_, end, last)) if *end == column && *last == ground => *end += 1,
                _ => row.backgrounds.push((column, column + 1, ground)),
            }
        }
        if cell
            .flags
            .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
        {
            open = false;
            continue;
        }
        let style = Style {
            color,
            bold: cell.flags.contains(Flags::BOLD),
            italic: cell.flags.contains(Flags::ITALIC),
            dim: cell.flags.contains(Flags::DIM),
            underline: cell.flags.intersects(Flags::ALL_UNDERLINES),
            strike: cell.flags.contains(Flags::STRIKEOUT),
        };
        let hidden = cell.flags.contains(Flags::HIDDEN) || cell.c.is_control();
        let character = if hidden { ' ' } else { cell.c };
        let blank = character == ' ' && !style.underline && !style.strike;
        let marks = cell.zerowidth().unwrap_or_default();
        let alone = cell.flags.contains(Flags::WIDE_CHAR) || !marks.is_empty();
        match row.spans.last_mut() {
            Some(span) if open && !alone && (span.style == style || blank) => span.text.push(character),
            _ if blank => {
                open = false;
                continue;
            }
            _ => {
                let mut text = String::from(character);
                if !hidden {
                    text.extend(marks.iter().take(MAX_MARKS));
                }
                row.spans.push(Span { column, text, style });
            }
        }
        open = !alone;
    }
    for span in &mut row.spans {
        if !span.style.underline && !span.style.strike {
            span.text.truncate(span.text.trim_end_matches(' ').len());
        }
    }
    row
}

fn resolve(color: ansi::Color, colors: &Colors) -> Color {
    let index = match color {
        ansi::Color::Spec(rgb) => return Color::Rgb(rgb.r, rgb.g, rgb.b),
        ansi::Color::Indexed(index) => index.into(),
        ansi::Color::Named(name) => name as usize,
    };
    // Changed by the program that runs there.
    if let Some(rgb) = colors[index] {
        return Color::Rgb(rgb.r, rgb.g, rgb.b);
    }
    match index {
        0..16 => Color::Ansi(index as u8),
        16..256 => {
            let (red, green, blue) = fixed(index as u8);
            Color::Rgb(red, green, blue)
        }
        _ if index == NamedColor::Background as usize => Color::Background,
        _ if (NamedColor::DimBlack as usize..=NamedColor::DimWhite as usize).contains(&index) => {
            Color::Ansi((index - NamedColor::DimBlack as usize) as u8)
        }
        _ => Color::Foreground,
    }
}

/// The colours 16 to 255, the same in every terminal: a cube of 6 by 6 by 6, then greys.
pub(crate) fn fixed(index: u8) -> (u8, u8, u8) {
    if index >= 232 {
        let grey = 8 + 10 * (index - 232);
        return (grey, grey, grey);
    }
    let index = index.saturating_sub(16);
    let level = |step: u8| if step == 0 { 0 } else { 55 + 40 * step };
    (level(index / 36), level(index / 6 % 6), level(index % 6))
}
