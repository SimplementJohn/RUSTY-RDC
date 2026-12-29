//! Text laid out as GDI does it. mstsc places every character on a whole pixel, with the widths the font gives for
//! 8 points; GPUI uses the font's ideal widths, about 5 % wider, so its lines would wrap elsewhere.

use std::{ops::Range, sync::Arc};

use gpui_kit::*;

use crate::theme;

/// Distance from the top of a line to its baseline.
const ASCENT: f32 = 11.0;
/// DirectWrite draws a glyph this much further right than GDI does, in physical pixels.
const SHIFT: f32 = -0.75;

/// Advances of U+0020..=U+007E at 11 pixels.
#[rustfmt::skip]
const ASCII: [u8; 95] = [
    3, 3, 5, 7, 6, 8, 6, 2, 3, 3, 4, 6, 3, 3, 3, 5, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 3, 3, 6, 6, 6, 6,
    11, 7, 7, 7, 8, 7, 6, 8, 8, 3, 5, 7, 6, 9, 8, 8, 7, 8, 8, 7, 7, 8, 7, 11, 7, 7, 7, 3, 5, 3, 6, 6,
    3, 6, 6, 6, 6, 6, 3, 6, 6, 2, 2, 6, 2, 8, 6, 6, 6, 6, 3, 5, 3, 6, 6, 8, 5, 5, 5, 4, 2, 4, 7,
];

/// Advances of U+00A0..=U+00FF at 11 pixels.
#[rustfmt::skip]
const LATIN_1: [u8; 96] = [
    3, 3, 6, 6, 6, 6, 2, 6, 3, 9, 4, 6, 6, 3, 8, 6, 4, 6, 3, 3, 3, 6, 6, 3, 3, 3, 4, 6, 8, 8, 8, 6,
    7, 7, 7, 7, 7, 7, 10, 7, 7, 7, 7, 7, 3, 3, 3, 3, 8, 8, 8, 8, 8, 8, 8, 6, 8, 8, 8, 8, 8, 7, 7, 6,
    6, 6, 6, 6, 6, 6, 10, 6, 6, 6, 6, 6, 2, 4, 4, 4, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 5, 6, 5,
];

/// `None` leaves the character its ideal width.
fn gdi_advance(character: char) -> Option<f32> {
    let code = character as usize;
    let advance = match code {
        0x20..=0x7e => ASCII[code - 0x20],
        0xa0..=0xff => LATIN_1[code - 0xa0],
        0x0152 => 11,
        0x0153 => 10,
        0x2013 => 5,
        0x2014 | 0x2026 | 0x20ac => 6,
        0x2018 | 0x2019 => 3,
        0x201c | 0x201d => 4,
        _ => return None,
    };
    Some(f32::from(advance))
}

/// One line, ready to measure and paint.
#[derive(Clone)]
pub struct Line {
    layout: Arc<LineLayout>,
    /// Byte offset and left edge of each character, then the end of the text.
    stops: Vec<(usize, Pixels)>,
}

impl Line {
    pub fn new(text: &str, window: &Window) -> Self {
        Self::with_bold(text, &[], window)
    }

    /// `bold`: byte ranges, in order.
    fn with_bold(text: &str, bold: &[Range<usize>], window: &Window) -> Self {
        let run = |len: usize, weight: FontWeight| TextRun {
            len,
            font: Font {
                weight,
                ..font(theme::font())
            },
            color: black(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let mut runs = Vec::with_capacity(2 * bold.len() + 1);
        let mut end = 0;
        for range in bold {
            runs.push(run(range.start - end, FontWeight::NORMAL));
            runs.push(run(range.len(), FontWeight::BOLD));
            end = range.end;
        }
        runs.push(run(text.len() - end, FontWeight::NORMAL));
        runs.retain(|run| run.len > 0);
        let layout =
            window
                .text_system()
                .layout_line(SharedString::from(text.to_owned()), theme::text_size(), &runs, None);
        let mut x = px(0.);
        let mut stops = Vec::with_capacity(text.len() + 1);
        for (index, character) in text.char_indices() {
            stops.push((index, x));
            // The Rusty style keeps the widths of its font, and the table has none for bold characters.
            let is_bold = bold.iter().any(|range| range.contains(&index));
            let advance = gdi_advance(character).filter(|_| !theme::is_rusty() && !is_bold);
            x += advance.map_or_else(
                || layout.x_for_index(index + character.len_utf8()) - layout.x_for_index(index),
                px,
            );
        }
        stops.push((text.len(), x));
        Self { layout, stops }
    }

    pub fn width(&self) -> Pixels {
        self.x_for_index(usize::MAX)
    }

    pub fn x_for_index(&self, index: usize) -> Pixels {
        let after = self.stops.partition_point(|(stop, _)| *stop < index);
        self.stops[after.min(self.stops.len() - 1)].1
    }

    /// The character boundary nearest to `x`.
    pub fn index_for_x(&self, x: Pixels) -> usize {
        self.stops
            .windows(2)
            .find(|pair| x < (pair[0].1 + pair[1].1) / 2.)
            .map_or_else(|| self.stops.last().map_or(0, |(index, _)| *index), |pair| pair[0].0)
    }

    /// `origin` is the top left corner. `color` is asked for each character, by byte offset.
    pub fn paint(&self, origin: Point<Pixels>, color: impl Fn(usize) -> Hsla, window: &mut Window) {
        let shift = px(if theme::is_rusty() { 0. } else { SHIFT } / window.scale_factor());
        for run in &self.layout.runs {
            for glyph in run.glyphs.iter() {
                // GDI also widens the few glyphs it gives much more room than their ideal width, the slashes: centre them.
                let next = glyph.index + 1;
                let room = self.x_for_index(next) - self.x_for_index(glyph.index);
                let slack = room - (self.layout.x_for_index(next) - self.layout.x_for_index(glyph.index));
                let centring = if slack > theme::dp(1.) {
                    slack / 2.
                } else {
                    theme::dp(0.)
                };
                let position = origin + point(self.x_for_index(glyph.index) + shift + centring, theme::dp(ASCENT));
                let color = color(glyph.index);
                // A glyph that cannot be drawn leaves a gap, as everywhere in GPUI.
                let _ = if glyph.is_emoji {
                    window.paint_emoji(position, run.font_id, glyph.id, self.layout.font_size)
                } else {
                    window.paint_glyph(position, run.font_id, glyph.id, self.layout.font_size, color)
                };
            }
        }
    }

    pub fn paint_underline(&self, origin: Point<Pixels>, range: Range<usize>, color: Hsla, window: &mut Window) {
        let (left, right) = (self.x_for_index(range.start), self.x_for_index(range.end));
        let bounds = Bounds::new(
            origin + point(left, theme::dp(ASCENT + 1.)),
            size(right - left, theme::dp(1.)),
        );
        window.paint_quad(fill(bounds, color));
    }
}

/// Splits a Win32 label: the text to show, and the byte offset of its access key. `&&` is a plain ampersand.
pub fn parse_label(label: &str) -> (String, Option<usize>) {
    let mut text = String::with_capacity(label.len());
    let mut access = None;
    let mut characters = label.chars();
    while let Some(character) = characters.next() {
        if character != '&' {
            text.push(character);
        } else if let Some(next) = characters.next() {
            if next != '&' {
                access = Some(text.len());
            }
            text.push(next);
        }
    }
    (text, access)
}

/// Where a text names the kinds of files, `.rdp` and `.rrdp`.
pub fn file_kinds(text: &str) -> Vec<Range<usize>> {
    let mut found: Vec<_> = [".rdp", ".rrdp"]
        .into_iter()
        .flat_map(|kind| text.match_indices(kind))
        .map(|(start, kind)| start..start + kind.len())
        .collect();
    found.sort_by_key(|range| range.start);
    found
}

/// The parts of `ranges` that are in `line`, counted from its start.
fn within(ranges: &[Range<usize>], line: &Range<usize>) -> Vec<Range<usize>> {
    ranges
        .iter()
        .map(|range| range.start.max(line.start)..range.end.min(line.end))
        .filter(|range| !range.is_empty())
        .map(|range| range.start - line.start..range.end - line.start)
        .collect()
}

/// The byte ranges of the lines `text` takes in `width`, without the spaces around the breaks.
fn wrap(text: &str, width: Pixels, measure: impl Fn(Range<usize>) -> Pixels) -> Vec<Range<usize>> {
    let mut lines = Vec::new();
    let mut start = 0;
    for hard_line in text.split('\n') {
        let hard_end = start + hard_line.len();
        let mut end = start;
        for (offset, _) in hard_line.match_indices(' ').chain([(hard_line.len(), "")]) {
            let next = hard_end - hard_line.len() + offset;
            if end > start && measure(start..next) > width {
                lines.push(start..end);
                start = end + 1;
            }
            end = next;
        }
        lines.push(start..hard_end);
        start = hard_end + 1;
    }
    lines
}

/// Builds the invisible, focusable area over a link.
pub type LinkArea = Box<dyn FnOnce(Size<Pixels>) -> AnyElement>;

/// Text that wraps in the width it is given.
pub struct Paragraph {
    text: SharedString,
    color: Hsla,
    align: TextAlign,
    underlined: Option<usize>,
    bold: Vec<Range<usize>>,
    links: Vec<(Range<usize>, Option<LinkArea>)>,
}

impl Paragraph {
    pub fn new(text: impl Into<SharedString>, color: impl Into<Hsla>) -> Self {
        Self {
            text: text.into(),
            color: color.into(),
            align: TextAlign::Left,
            underlined: None,
            bold: Vec::new(),
            links: Vec::new(),
        }
    }

    pub fn align(mut self, align: TextAlign) -> Self {
        self.align = align;
        self
    }

    /// Underlines the character at this byte offset.
    pub fn underlined(mut self, index: Option<usize>) -> Self {
        self.underlined = index;
        self
    }

    /// Byte ranges, in order.
    pub fn bold(mut self, ranges: Vec<Range<usize>>) -> Self {
        self.bold = ranges;
        self
    }

    pub fn link(mut self, range: Range<usize>, area: LinkArea) -> Self {
        self.links.push((range, Some(area)));
        self
    }
}

pub struct PlacedLine {
    range: Range<usize>,
    line: Line,
    origin: Point<Pixels>,
}

impl Element for Paragraph {
    type RequestLayoutState = ();
    type PrepaintState = (Vec<PlacedLine>, Vec<AnyElement>);

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        _: &mut App,
    ) -> (LayoutId, ()) {
        let (text, bold) = (self.text.clone(), self.bold.clone());
        let layout = window.request_measured_layout(Style::default(), move |known, available, window, _| {
            let width = known.width.unwrap_or(match available.width {
                AvailableSpace::Definite(width) => width,
                AvailableSpace::MinContent => theme::dp(0.),
                AvailableSpace::MaxContent => Pixels::MAX,
            });
            let measure =
                |part: Range<usize>| Line::with_bold(&text[part.clone()], &within(&bold, &part), window).width();
            let lines = wrap(&text, width, measure);
            let widest = lines
                .iter()
                .map(|range| measure(range.clone()))
                .max()
                .unwrap_or_default();
            size(
                known.width.unwrap_or(widest),
                known.height.unwrap_or(theme::line_height() * lines.len()),
            )
        });
        (layout, ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        // A rounding error in the layout must not wrap a line that was measured to fit.
        let ranges = wrap(&self.text, bounds.size.width + theme::dp(0.5), |part| {
            Line::with_bold(&self.text[part.clone()], &within(&self.bold, &part), window).width()
        });
        let mut top = bounds.origin.y;
        let mut lines = Vec::with_capacity(ranges.len());
        for range in ranges {
            let line = Line::with_bold(&self.text[range.clone()], &within(&self.bold, &range), window);
            let slack = bounds.size.width - line.width();
            let left = match self.align {
                TextAlign::Left => theme::dp(0.),
                TextAlign::Center => (slack / 2.).floor(),
                TextAlign::Right => slack,
            };
            lines.push(PlacedLine {
                range,
                line,
                origin: point(bounds.origin.x + left, top),
            });
            top += theme::line_height();
        }

        let mut areas = Vec::new();
        for (range, area) in &mut self.links {
            let Some(placed) = lines.iter().find(|placed| placed.range.contains(&range.start)) else {
                continue;
            };
            let start = range.start - placed.range.start;
            let end = range.end.min(placed.range.end) - placed.range.start;
            let left = placed.line.x_for_index(start);
            let area_size = size(placed.line.x_for_index(end) - left, theme::line_height());
            if let Some(area) = area.take() {
                let mut element = area(area_size);
                element.prepaint_as_root(placed.origin + point(left, theme::dp(0.)), area_size.into(), window, cx);
                areas.push(element);
            }
        }
        (lines, areas)
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        (lines, areas): &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let link_color = theme::link().into();
        for PlacedLine { range, line, origin } in lines {
            let start = range.start;
            line.paint(
                *origin,
                |index| {
                    let linked = self.links.iter().any(|(link, _)| link.contains(&(start + index)));
                    if linked { link_color } else { self.color }
                },
                window,
            );
            for (link, _) in &self.links {
                let visible = link.start.max(range.start)..link.end.min(range.end);
                if !visible.is_empty() {
                    line.paint_underline(*origin, visible.start - start..visible.end - start, link_color, window);
                }
            }
            if let Some(index) = self.underlined.filter(|index| range.contains(index)) {
                let next = self.text[index..].chars().next().map_or(0, char::len_utf8);
                line.paint_underline(*origin, index - start..index - start + next, self.color, window);
            }
        }
        for area in areas {
            area.paint(window, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{file_kinds, gdi_advance, parse_label, within, wrap};
    use gpui_kit::px;

    fn lines(text: &str, width: f32) -> Vec<&str> {
        let measure = |part: std::ops::Range<usize>| px(text[part].chars().filter_map(gdi_advance).sum());
        wrap(text, px(width), measure)
            .into_iter()
            .map(|range| &text[range])
            .collect()
    }

    #[test]
    fn access_key_is_taken_out_of_the_label() {
        assert_eq!(parse_label("Or&dinateur"), ("Ordinateur".into(), Some(2)));
        assert_eq!(parse_label("Son && image"), ("Son & image".into(), None));
        assert_eq!(parse_label("Aide"), ("Aide".into(), None));
    }

    #[test]
    fn kinds_of_files_are_found_in_each_line() {
        let text = "un .rdp ou\nun .rrdp";
        let found = file_kinds(text);
        assert_eq!(found, [3..7, 14..19]);
        assert_eq!(within(&found, &(0..10)).first(), Some(&(3..7)));
        assert_eq!(within(&found, &(11..19)).first(), Some(&(3..8)));
        assert!(file_kinds("RDP").is_empty());
    }

    /// The references break this text there, in the 300 pixels of its Win32 control.
    #[test]
    fn wraps_where_mstsc_does() {
        let text = "Choisissez la taille de votre Bureau à distance. Déplacez le curseur à l’extrême droite pour \
                    utiliser la totalité de l’écran.";
        assert_eq!(
            lines(text, 305.),
            [
                "Choisissez la taille de votre Bureau à distance. Déplacez le",
                "curseur à l’extrême droite pour utiliser la totalité de l’écran."
            ]
        );
    }

    #[test]
    fn keeps_line_breaks_and_words_wider_than_the_line() {
        assert_eq!(lines("a\n\nb", 100.), ["a", "", "b"]);
        assert_eq!(lines("w interminable x", 10.), ["w", "interminable", "x"]);
    }
}
