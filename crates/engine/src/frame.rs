//! The remote desktop picture, cut in tiles so that the window uploads only what changed.
//!
//! The engine and the interface share each tile until one of them is done with it: taking the changes copies nothing, so
//! the interface never holds the lock while the engine has pixels to write.

use std::sync::Arc;

/// Tile side, in pixels.
pub const TILE: u32 = 256;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// Its pixels are opaque BGRA, tightly packed, top row first.
#[derive(Clone, Debug)]
pub struct Tile {
    /// Row by row.
    pub index: usize,
    pub rect: Rect,
    pub pixels: Arc<Vec<u8>>,
}

#[derive(Default)]
pub struct Framebuffer {
    width: u32,
    height: u32,
    tiles: Vec<Arc<Vec<u8>>>,
    dirty: Vec<bool>,
}

impl Framebuffer {
    /// Everything becomes black and dirty.
    pub fn resize(&mut self, width: u32, height: u32) {
        self.width = width;
        self.height = height;
        let count = self.columns() * height.div_ceil(TILE) as usize;
        self.tiles = (0..count)
            .map(|index| {
                let rect = self.place(index);
                Arc::new([0, 0, 0, 255].repeat(rect.width as usize * rect.height as usize))
            })
            .collect();
        self.dirty = vec![true; count];
    }

    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    fn columns(&self) -> usize {
        self.width.div_ceil(TILE) as usize
    }

    fn place(&self, index: usize) -> Rect {
        let x = (index % self.columns()) as u32 * TILE;
        let y = (index / self.columns()) as u32 * TILE;
        Rect {
            x,
            y,
            width: TILE.min(self.width - x),
            height: TILE.min(self.height - y),
        }
    }

    /// Copies `0x00RRGGBB` pixels, tightly packed, into `rect`. What falls outside is ignored.
    pub fn write(&mut self, rect: Rect, source: &[u32]) {
        let right = (rect.x.saturating_add(rect.width)).min(self.width);
        // A source that is too short ends the picture earlier.
        let rows = (source.len() / rect.width.max(1) as usize) as u32;
        let bottom = (rect.y.saturating_add(rect.height.min(rows))).min(self.height);
        if rect.x >= right || rect.y >= bottom {
            return;
        }
        for row in rect.y / TILE..=(bottom - 1) / TILE {
            for column in rect.x / TILE..=(right - 1) / TILE {
                let index = row as usize * self.columns() + column as usize;
                let tile = self.place(index);
                let (left, end) = (rect.x.max(tile.x), right.min(tile.x + tile.width));
                // Copies the tile first when the interface still reads the last one.
                let pixels = Arc::make_mut(&mut self.tiles[index]);
                for y in rect.y.max(tile.y)..bottom.min(tile.y + tile.height) {
                    let from = (y - rect.y) as usize * rect.width as usize + (left - rect.x) as usize;
                    let to = ((y - tile.y) * tile.width + left - tile.x) as usize * 4;
                    let length = (end - left) as usize;
                    let target = pixels[to..to + length * 4].as_chunks_mut::<4>().0;
                    for (pixel, value) in target.iter_mut().zip(&source[from..from + length]) {
                        *pixel = (value | 0xff00_0000).to_le_bytes();
                    }
                }
                self.dirty[index] = true;
            }
        }
    }

    /// Hands every changed tile out once. Let go of them soon: writing to a tile that is still held copies it.
    pub fn take_dirty(&mut self) -> Vec<Tile> {
        let mut changed = Vec::new();
        for index in 0..self.dirty.len() {
            if std::mem::take(&mut self.dirty[index]) {
                changed.push(Tile {
                    index,
                    rect: self.place(index),
                    pixels: self.tiles[index].clone(),
                });
            }
        }
        changed
    }

    /// The next [`Self::take_dirty`] returns every tile, for a window that lost its textures.
    pub fn mark_all(&mut self) {
        self.dirty.fill(true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_write_dirties_only_the_tiles_it_touches() {
        let mut frame = Framebuffer::default();
        frame.resize(600, 300);
        assert_eq!(frame.take_dirty().len(), 6);
        assert!(frame.take_dirty().is_empty());
        frame.write(
            Rect {
                x: 255,
                y: 0,
                width: 2,
                height: 1,
            },
            &[0x0011_2233, 0x0044_5566],
        );
        let tiles = frame.take_dirty();
        assert_eq!(tiles.iter().map(|tile| tile.index).collect::<Vec<_>>(), [0, 1]);
        assert_eq!(tiles[0].pixels[255 * 4..256 * 4], [0x33, 0x22, 0x11, 0xff]);
        assert_eq!(tiles[1].pixels[..4], [0x66, 0x55, 0x44, 0xff]);
    }

    #[test]
    fn a_write_past_the_edge_is_clipped() {
        let mut frame = Framebuffer::default();
        frame.resize(10, 10);
        frame.take_dirty();
        frame.write(
            Rect {
                x: 8,
                y: 9,
                width: 4,
                height: 4,
            },
            &[0x00ff_ffff; 16],
        );
        assert_eq!(frame.take_dirty().len(), 1);
        frame.write(
            Rect {
                x: 10,
                y: 0,
                width: 1,
                height: 1,
            },
            &[0],
        );
        assert!(frame.take_dirty().is_empty());
    }

    #[test]
    fn a_tile_that_was_taken_does_not_change_any_more() {
        let mut frame = Framebuffer::default();
        frame.resize(4, 1);
        let everything = Rect {
            width: 4,
            height: 1,
            ..Rect::default()
        };
        frame.write(everything, &[0x0011_1111; 4]);
        let before = frame.take_dirty();
        frame.write(
            Rect {
                x: 1,
                width: 1,
                ..everything
            },
            &[0x0022_2222],
        );
        let after = frame.take_dirty();
        assert_eq!(before[0].pixels[4], 0x11);
        assert_eq!(after[0].pixels[..8], [0x11, 0x11, 0x11, 0xff, 0x22, 0x22, 0x22, 0xff]);
    }

    /// The same picture as writing it pixel by pixel, whatever the place.
    #[test]
    fn writes_over_several_tiles_land_in_the_right_place() {
        let (width, height) = (TILE * 2 + 40, TILE + 30);
        let mut frame = Framebuffer::default();
        frame.resize(width, height);
        let rect = Rect {
            x: 200,
            y: 100,
            width: 340,
            height: 180,
        };
        let source: Vec<u32> = (0..rect.width * rect.height).collect();
        frame.write(rect, &source);
        for tile in frame.take_dirty() {
            for (at, pixel) in tile.pixels.as_chunks::<4>().0.iter().enumerate() {
                let (x, y) = (
                    tile.rect.x + at as u32 % tile.rect.width,
                    tile.rect.y + at as u32 / tile.rect.width,
                );
                let inside = (200..540).contains(&x) && (100..280).contains(&y);
                let expected = if inside { (y - 100) * 340 + x - 200 } else { 0 };
                assert_eq!(u32::from_le_bytes(*pixel), expected | 0xff00_0000, "{x}, {y}");
            }
        }
    }
}
