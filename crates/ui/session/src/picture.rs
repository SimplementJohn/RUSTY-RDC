//! The remote picture as GPUI images, one per tile, shared by every window of the session.

use std::sync::{Arc, PoisonError};

use engine::{Rect, Session, TILE};
use gpui_kit::*;
use image::{Frame, RgbaImage};

use crate::{placement::Placement, switch::reduce};

#[derive(Default)]
pub struct Picture {
    size: (u32, u32),
    tiles: Vec<Option<Tile>>,
    /// The engine announced changes that are not here yet.
    stale: bool,
}

#[derive(Clone)]
pub struct Tile {
    rect: Rect,
    image: Arc<RenderImage>,
}

impl Picture {
    pub fn mark_stale(&mut self) {
        self.stale = true;
    }

    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    #[cfg(test)]
    pub fn set_size(&mut self, size: (u32, u32)) {
        self.size = size;
    }

    /// Replaces the tiles that changed. Called while a window draws, so at most once per screen refresh however many
    /// updates the server sends, and never while every window is minimized.
    pub fn refresh(&mut self, session: &Session, window: &mut Window, cx: &mut App) {
        if !std::mem::take(&mut self.stale) {
            return;
        }
        session.take_frame_signal();
        let (changed, size) = {
            let framebuffer = session.framebuffer();
            // Nothing slow here: the engine waits for this lock.
            let mut framebuffer = framebuffer.lock().unwrap_or_else(PoisonError::into_inner);
            (framebuffer.take_dirty(), framebuffer.size())
        };
        if size != self.size {
            self.size = size;
            let count = size.0.div_ceil(TILE) * size.1.div_ceil(TILE);
            for old in std::mem::replace(&mut self.tiles, vec![None; count as usize]) {
                release(old, window, cx);
            }
        }
        for engine::Tile { index, rect, pixels } in changed {
            // GPUI wants pixels of its own.
            let pixels = Arc::unwrap_or_clone(pixels);
            // GPUI keeps images in BGRA too: the "RGBA" of the type is only a name here.
            let tile = RgbaImage::from_raw(rect.width, rect.height, pixels).map(|pixels| Tile {
                rect,
                image: Arc::new(RenderImage::new(smallvec::smallvec![Frame::new(pixels)])),
            });
            release(std::mem::replace(&mut self.tiles[index], tile), window, cx);
        }
    }

    /// A small copy, for the dock.
    pub fn reduced(&self, most: (u32, u32)) -> Option<Arc<RenderImage>> {
        let columns = self.size.0.div_ceil(TILE);
        reduce(self.size, most, |x, y| {
            let index = (y / TILE * columns + x / TILE) as usize;
            let color = self.tiles.get(index).and_then(Option::as_ref).and_then(|tile| {
                let place = ((y - tile.rect.y) * tile.rect.width + x - tile.rect.x) as usize * 4;
                tile.image.as_bytes(0)?.get(place..place + 4)?.try_into().ok()
            });
            color.unwrap_or_default()
        })
    }

    /// The tiles a window shows, with their place in logical pixels. The others must not go to its graphics memory.
    pub fn visible(&self, placement: Placement, client: (u32, u32), scale_factor: f32) -> Vec<(Bounds<Pixels>, Tile)> {
        self.tiles
            .iter()
            .flatten()
            .filter_map(|tile| {
                let [left, top, right, bottom] = placement.edges(tile.rect);
                let shown = right > 0. && bottom > 0. && left < client.0 as f32 && top < client.1 as f32;
                let corner = |x: f32, y: f32| point(px(x / scale_factor), px(y / scale_factor));
                shown.then(|| {
                    (
                        Bounds::from_corners(corner(left, top), corner(right, bottom)),
                        tile.clone(),
                    )
                })
            })
            .collect()
    }
}

impl Tile {
    /// Out of the graphics memory. A window that still shows it takes it again.
    pub fn release(self, window: &mut Window, cx: &mut App) {
        release(Some(self), window, cx);
    }

    pub fn paint(self, bounds: Bounds<Pixels>, window: &mut Window) {
        if let Err(error) = window.paint_image(bounds, bounds, Corners::default(), self.image, 0, false) {
            log::error!("cannot draw a part of the remote desktop: {error:#}");
        }
    }
}

/// Every window keeps its own copy in graphics memory.
fn release(tile: Option<Tile>, window: &mut Window, cx: &mut App) {
    if let Some(tile) = tile {
        cx.drop_image(tile.image, Some(window));
    }
}
