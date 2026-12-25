//! The small picture for the dock: every character is a bar of its colour, as in the overview of an editor.

use std::sync::Arc;

use gpui_kit::*;
use image::{Frame, RgbaImage};
use ssh::Screen;
use ui_kit::theme;

use crate::draw::rgba_of;

pub fn preview(screen: &Screen, most: (u32, u32), ratio: f32) -> Option<Arc<RenderImage>> {
    let (columns, lines) = (screen.columns, screen.rows.len());
    if columns == 0 || lines == 0 || most.0 == 0 || most.1 == 0 {
        return None;
    }
    // The form of the window, as large as it may be.
    let form = columns as f32 / (lines as f32 * ratio);
    let width = (most.0 as f32).min(most.1 as f32 * form).max(1.);
    let (width, height) = (width as u32, ((width / form) as u32).clamp(1, most.1));

    let ground = theme::terminal_ground();
    let mut cells = vec![(ground, ground); columns * lines];
    for (row, line) in screen.rows.iter().zip(cells.chunks_mut(columns)) {
        for (from, to, color) in &row.backgrounds {
            for cell in &mut line[*from..(*to).min(columns)] {
                *cell = (rgba_of(*color), rgba_of(*color));
            }
        }
        for span in &row.spans {
            for (cell, character) in line[span.column.min(columns)..].iter_mut().zip(span.text.chars()) {
                if character != ' ' {
                    cell.1 = rgba_of(span.style.color);
                }
            }
        }
    }
    let picture = RgbaImage::from_fn(width, height, |x, y| {
        let at = |place: u32, side: u32, count: usize| {
            let place = (place as f32 + 0.5) * count as f32 / side as f32;
            ((place as usize).min(count - 1), place.fract())
        };
        let ((column, _), (line, part)) = (at(x, width, columns), at(y, height, lines));
        let (back, front) = cells[line * columns + column];
        let amount = if (0.25..0.8).contains(&part) { 0.7 } else { 0. };
        let mix = |front: f32, back: f32| ((front * amount + back * (1. - amount)) * 255.).round() as u8;
        // GPUI wants blue first.
        image::Rgba([mix(front.b, back.b), mix(front.g, back.g), mix(front.r, back.r), 255])
    });
    Some(Arc::new(RenderImage::new(smallvec::smallvec![Frame::new(picture)])))
}
