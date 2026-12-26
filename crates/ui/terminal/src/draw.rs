//! From the cells of the terminal to the screen. A row is shaped again only when it changed.

use std::{rc::Rc, time::Instant};

use gpui_kit::*;
use ssh::{Color, CursorShape, Palette, Screen, Size, Style};
use ui_kit::{fonts, theme};

use crate::ink::{Ink, Moving};

/// Around the text.
pub const PADDING: f32 = 6.;

/// The size of the cells. Whole pixels of the screen, or neighbouring cells would show seams.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Metrics {
    pub text: Pixels,
    pub cell: gpui_kit::Size<Pixels>,
    scale: f32,
}

impl Metrics {
    pub fn new(text: f32, window: &Window) -> Self {
        let (text, scale) = (px(text), window.scale_factor());
        let system = window.text_system();
        let font = system.resolve_font(&font(fonts::MONO));
        let whole = |length: f32| px((length * scale).max(1.) / scale);
        let width = system.ch_advance(font, text).unwrap_or(text * 0.55);
        let height = system.ascent(font, text) + system.descent(font, text).abs();
        let snap = |length: Pixels, round: fn(f32) -> f32| whole(round(length.as_f32() * scale) / scale);
        Self {
            text,
            cell: size(snap(width, f32::round), snap(height * 1.08, f32::ceil)),
            scale,
        }
    }

    /// How many cells there are in this room, which includes the padding.
    pub fn fit(&self, room: gpui_kit::Size<Pixels>) -> Size {
        let count = |room: Pixels, cell: Pixels| {
            let count = ((room - px(2. * PADDING)) / cell + 0.01).floor();
            // Saturates.
            count.max(1.) as u16
        };
        let physical = |length: Pixels| (length.as_f32() * self.scale).round() as u16;
        Size {
            columns: count(room.width, self.cell.width),
            lines: count(room.height, self.cell.height),
            cell: (physical(self.cell.width), physical(self.cell.height)),
        }
    }

    pub fn place(&self, row: usize, column: usize) -> Point<Pixels> {
        point(self.cell.width * column as f32, self.cell.height * row as f32)
    }
}

struct DrawnRow {
    version: u64,
    texts: Vec<(usize, ShapedLine)>,
    backgrounds: Vec<(usize, usize, Rgba)>,
}

/// What the colours of a row depend on besides its content.
type Look = (bool, Metrics);

#[derive(Default)]
pub struct Rows {
    look: Option<Look>,
    rows: Vec<Rc<DrawnRow>>,
}

impl Rows {
    /// Returns how many rows were shaped again.
    pub fn update(&mut self, screen: &Screen, metrics: Metrics, window: &Window) -> usize {
        let look = Some((theme::is_dark(), metrics));
        if self.look != look {
            self.look = look;
            self.rows.clear();
        }
        self.rows.truncate(screen.rows.len());
        let mut shaped = 0;
        for (index, (row, version)) in screen.rows.iter().zip(&screen.versions).enumerate() {
            if self.rows.get(index).is_some_and(|drawn| drawn.version == *version) {
                continue;
            }
            shaped += 1;
            let texts = row.spans.iter().map(|span| {
                let line = shape(&span.text, span.style, rgba_of(span.style.color), metrics, window);
                (span.column, line)
            });
            let grounds = row.backgrounds.iter();
            let drawn = Rc::new(DrawnRow {
                version: *version,
                texts: texts.collect(),
                backgrounds: grounds.map(|(from, to, color)| (*from, *to, rgba_of(*color))).collect(),
            });
            if index < self.rows.len() {
                self.rows[index] = drawn;
            } else {
                self.rows.push(drawn);
            }
        }
        shaped
    }

    /// Everything one frame needs. `lit`: not the dark half of a blink.
    pub fn frame(
        &self,
        screen: &Screen,
        ink: &Ink,
        metrics: Metrics,
        focused: bool,
        lit: bool,
        window: &Window,
    ) -> Frame {
        let now = Instant::now();
        let letters = ink.moving(now).filter_map(|letter| {
            let row = screen.rows.get(letter.row)?;
            Some(DrawnLetter::new(&letter, row, metrics, window))
        });
        let seen = ink.cursor(now);
        let cursor = screen.cursor.map(|cursor| {
            let under = screen.rows[cursor.row]
                .spans
                .iter()
                .rev()
                .find(|span| span.column <= cursor.column)
                .and_then(|span| {
                    // Characters with accents, and wide ones, are alone in their span.
                    let alone = span.column == cursor.column;
                    let mut rest = span.text.chars().skip(cursor.column - span.column);
                    let first = rest.next()?;
                    let text = if alone && span.text.chars().count() <= 5 && !first.is_ascii() {
                        span.text.clone()
                    } else {
                        first.to_string()
                    };
                    Some(shape(&text, span.style, theme::on_terminal_cursor(), metrics, window))
                });
            DrawnCursor {
                at: metrics.place(cursor.row, cursor.column),
                seen: seen.map_or_else(
                    || metrics.place(cursor.row, cursor.column),
                    |(column, row)| point(metrics.cell.width * column, metrics.cell.height * row),
                ),
                width: metrics.cell.width * if cursor.wide { 2. } else { 1. },
                shape: cursor.shape,
                under,
                focused,
                lit,
            }
        });
        Frame {
            metrics,
            rows: self.rows.clone(),
            selection: screen.selection.clone(),
            letters: letters.collect(),
            cursor,
        }
    }
}

/// A letter on its way, over the line that has it already, or no longer.
struct DrawnLetter {
    at: Point<Pixels>,
    line: ShapedLine,
    /// How far from its place.
    low: Pixels,
    /// Hides the one of the line.
    ground: Option<Rgba>,
}

impl DrawnLetter {
    fn new(letter: &Moving, row: &ssh::Row, metrics: Metrics, window: &Window) -> Self {
        let mut grounds = row.backgrounds.iter();
        let ground = grounds.find(|(from, to, _)| (*from..*to).contains(&letter.column));
        let ground = ground.map_or_else(theme::terminal_ground, |(.., color)| rgba_of(*color));
        let color = rgba_of(letter.style.color);
        let color = if letter.style.dim { faded(color) } else { color };
        let color = Rgba {
            a: color.a * letter.there,
            ..color
        };
        let style = Style {
            dim: false,
            ..letter.style
        };
        Self {
            at: metrics.place(letter.row, letter.column),
            line: shape(&letter.text.to_string(), style, color, metrics, window),
            low: metrics.cell.height * 0.25 * (1. - letter.there),
            ground: letter.comes.then_some(ground),
        }
    }
}

struct DrawnCursor {
    at: Point<Pixels>,
    /// On its way there.
    seen: Point<Pixels>,
    width: Pixels,
    shape: CursorShape,
    /// The character, to be read on the cursor.
    under: Option<ShapedLine>,
    focused: bool,
    lit: bool,
}

pub struct Frame {
    metrics: Metrics,
    rows: Vec<Rc<DrawnRow>>,
    selection: Vec<(usize, usize, usize)>,
    letters: Vec<DrawnLetter>,
    cursor: Option<DrawnCursor>,
}

impl Frame {
    /// Where the cursor is, for the window of an input method.
    pub fn cursor(&self, origin: Point<Pixels>) -> Bounds<Pixels> {
        let at = self.cursor.as_ref().map_or(Point::default(), |cursor| cursor.at);
        Bounds::new(origin + at, self.metrics.cell)
    }

    /// `composed`: what an input method shows before it is typed.
    pub fn paint(self, origin: Point<Pixels>, composed: &str, window: &mut Window, cx: &mut App) {
        let Metrics { cell, .. } = self.metrics;
        let area = |row: usize, from: usize, to: usize| {
            let size = size(cell.width * (to - from) as f32, cell.height);
            Bounds::new(origin + self.metrics.place(row, from), size)
        };
        for (index, row) in self.rows.iter().enumerate() {
            for (from, to, color) in &row.backgrounds {
                window.paint_quad(fill(area(index, *from, *to), *color));
            }
        }
        for (row, from, to) in &self.selection {
            window.paint_quad(fill(area(*row, *from, *to), theme::terminal_selection()));
        }
        for (index, row) in self.rows.iter().enumerate() {
            for (column, line) in &row.texts {
                paint(
                    line,
                    origin + self.metrics.place(index, *column),
                    cell.height,
                    window,
                    cx,
                );
            }
        }
        for letter in &self.letters {
            let at = origin + letter.at;
            if let Some(ground) = letter.ground {
                // Wide characters too.
                let size = size(letter.line.width().max(cell.width), cell.height);
                window.paint_quad(fill(Bounds::new(at, size), ground));
            }
            paint(&letter.line, at + point(px(0.), letter.low), cell.height, window, cx);
        }
        if !composed.is_empty() {
            let at = self.cursor(origin).origin;
            let line = shape(composed, PLAIN, theme::terminal_text(), self.metrics, window);
            let back = Bounds::new(at, size(line.width(), cell.height));
            window.paint_quad(fill(back, theme::terminal_ground()));
            paint(&line, at, cell.height, window, cx);
            let under = Bounds::new(at + point(px(0.), cell.height - px(1.)), size(line.width(), px(1.)));
            window.paint_quad(fill(under, theme::terminal_text()));
        } else if let Some(cursor) = &self.cursor {
            self.paint_cursor(cursor, origin, window, cx);
        }
    }

    fn paint_cursor(&self, cursor: &DrawnCursor, origin: Point<Pixels>, window: &mut Window, cx: &mut App) {
        let height = self.metrics.cell.height;
        let whole = Bounds::new(origin + cursor.seen, size(cursor.width, height));
        let color = theme::terminal_cursor();
        if !cursor.focused {
            // The keyboard is elsewhere.
            window.paint_quad(outline(whole, color, BorderStyle::Solid));
            return;
        }
        if !cursor.lit {
            return;
        }
        let part = match cursor.shape {
            CursorShape::Block => whole,
            CursorShape::Beam => Bounds::new(whole.origin, size(px(2.), height)),
            CursorShape::Underline => Bounds::new(
                whole.origin + point(px(0.), height - px(2.)),
                size(cursor.width, px(2.)),
            ),
        };
        window.paint_quad(fill(part, color));
        if let Some(line) = cursor.under.as_ref().filter(|_| cursor.shape == CursorShape::Block) {
            // The letter stays in its place: the cursor uncovers it as it comes.
            window.with_content_mask(Some(ContentMask { bounds: whole }), |window| {
                paint(line, origin + cursor.at, height, window, cx);
            });
        }
    }
}

const PLAIN: Style = Style {
    color: Color::Foreground,
    bold: false,
    italic: false,
    dim: false,
    underline: false,
    strike: false,
};

fn paint(line: &ShapedLine, at: Point<Pixels>, height: Pixels, window: &mut Window, cx: &mut App) {
    if let Err(error) = line.paint(at, height, TextAlign::Left, None, window, cx) {
        log::warn!("a line is not drawn: {error:#}");
    }
}

fn shape(text: &str, style: Style, color: Rgba, metrics: Metrics, window: &Window) -> ShapedLine {
    let mut font = font(fonts::MONO);
    // Letters that join would no longer be one to a cell.
    font.features = FontFeatures::disable_ligatures();
    if style.bold {
        font.weight = FontWeight::BOLD;
    }
    if style.italic {
        font.style = FontStyle::Italic;
    }
    let color = if style.dim { faded(color) } else { color };
    let run = TextRun {
        len: text.len(),
        font,
        color: color.into(),
        background_color: None,
        underline: style.underline.then(|| UnderlineStyle {
            thickness: px(1.),
            color: None,
            wavy: false,
        }),
        strikethrough: style.strike.then(|| StrikethroughStyle {
            thickness: px(1.),
            color: None,
        }),
    };
    let text = SharedString::from(text.to_owned());
    window
        .text_system()
        .shape_line(text, metrics.text, &[run], Some(metrics.cell.width))
}

fn faded(color: Rgba) -> Rgba {
    let ground = theme::terminal_ground();
    let mix = |front: f32, back: f32| front * 0.6 + back * 0.4;
    Rgba {
        r: mix(color.r, ground.r),
        g: mix(color.g, ground.g),
        b: mix(color.b, ground.b),
        a: 1.,
    }
}

pub fn rgba_of(color: Color) -> Rgba {
    match color {
        Color::Foreground => theme::terminal_text(),
        Color::Background => theme::terminal_ground(),
        Color::Ansi(index) => theme::terminal_color(index),
        Color::Rgb(red, green, blue) => Rgba {
            r: f32::from(red) / 255.,
            g: f32::from(green) / 255.,
            b: f32::from(blue) / 255.,
            a: 1.,
        },
    }
}

/// Of the theme, for programs that ask.
pub fn palette() -> Palette {
    let bytes = |color: Rgba| {
        let byte = |part: f32| (part * 255.).round() as u8;
        (byte(color.r), byte(color.g), byte(color.b))
    };
    Palette {
        foreground: bytes(theme::terminal_text()),
        background: bytes(theme::terminal_ground()),
        ansi: std::array::from_fn(|index| bytes(theme::terminal_color(index as u8))),
    }
}
