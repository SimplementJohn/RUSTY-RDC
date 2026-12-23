//! The remote desktop picture, cut in tiles so that the window uploads only what changed.

/// Tile side, in pixels.
pub const TILE: u32 = 256;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// Opaque BGRA, top row first.
#[derive(Default)]
pub struct Framebuffer {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
    dirty: Vec<bool>,
}

impl Framebuffer {
    /// Everything becomes black and dirty.
    pub fn resize(&mut self, width: u32, height: u32) {
        self.width = width;
        self.height = height;
        self.pixels = [0, 0, 0, 255].repeat(width as usize * height as usize);
        self.dirty = vec![true; self.columns() * height.div_ceil(TILE) as usize];
    }

    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    fn columns(&self) -> usize {
        self.width.div_ceil(TILE) as usize
    }

    /// Copies `0x00RRGGBB` pixels, tightly packed, into `rect`. What falls outside is ignored.
    pub fn write(&mut self, rect: Rect, source: &[u32]) {
        let right = (rect.x.saturating_add(rect.width)).min(self.width);
        let bottom = (rect.y.saturating_add(rect.height)).min(self.height);
        if rect.x >= right || rect.y >= bottom {
            return;
        }
        let copied = (right - rect.x) as usize;
        for (row, line) in (rect.y..bottom).zip(source.chunks_exact(rect.width as usize)) {
            let start = (row as usize * self.width as usize + rect.x as usize) * 4;
            let target = &mut self.pixels[start..start + copied * 4];
            for (pixel, value) in target.as_chunks_mut::<4>().0.iter_mut().zip(line) {
                pixel.copy_from_slice(&(value | 0xff00_0000).to_le_bytes());
            }
        }
        let columns = self.columns();
        for row in rect.y / TILE..=(bottom - 1) / TILE {
            for column in rect.x / TILE..=(right - 1) / TILE {
                self.dirty[row as usize * columns + column as usize] = true;
            }
        }
    }

    /// Hands every changed tile out once: its index (row by row), its place, its BGRA pixels.
    pub fn take_dirty(&mut self, mut each: impl FnMut(usize, Rect, Vec<u8>)) {
        let columns = self.columns();
        for index in 0..self.dirty.len() {
            if !std::mem::take(&mut self.dirty[index]) {
                continue;
            }
            let x = (index % columns) as u32 * TILE;
            let y = (index / columns) as u32 * TILE;
            let rect = Rect {
                x,
                y,
                width: TILE.min(self.width - x),
                height: TILE.min(self.height - y),
            };
            let mut pixels = Vec::with_capacity(rect.width as usize * rect.height as usize * 4);
            for row in y..y + rect.height {
                let start = (row as usize * self.width as usize + x as usize) * 4;
                pixels.extend_from_slice(&self.pixels[start..start + rect.width as usize * 4]);
            }
            each(index, rect, pixels);
        }
    }

    /// The next [`Self::take_dirty`] returns every tile, for a window that lost its textures.
    pub fn mark_all(&mut self) {
        self.dirty.fill(true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dirty(frame: &mut Framebuffer) -> Vec<(usize, Rect, Vec<u8>)> {
        let mut tiles = Vec::new();
        frame.take_dirty(|index, rect, pixels| tiles.push((index, rect, pixels)));
        tiles
    }

    #[test]
    fn a_write_dirties_only_the_tiles_it_touches() {
        let mut frame = Framebuffer::default();
        frame.resize(600, 300);
        assert_eq!(dirty(&mut frame).len(), 6);
        assert!(dirty(&mut frame).is_empty());
        frame.write(
            Rect {
                x: 255,
                y: 0,
                width: 2,
                height: 1,
            },
            &[0x0011_2233, 0x0044_5566],
        );
        let tiles = dirty(&mut frame);
        assert_eq!(tiles.iter().map(|tile| tile.0).collect::<Vec<_>>(), [0, 1]);
        assert_eq!(tiles[0].2[255 * 4..256 * 4], [0x33, 0x22, 0x11, 0xff]);
        assert_eq!(tiles[1].2[..4], [0x66, 0x55, 0x44, 0xff]);
    }

    #[test]
    fn a_write_past_the_edge_is_clipped() {
        let mut frame = Framebuffer::default();
        frame.resize(10, 10);
        dirty(&mut frame);
        frame.write(
            Rect {
                x: 8,
                y: 9,
                width: 4,
                height: 4,
            },
            &[0x00ff_ffff; 16],
        );
        assert_eq!(dirty(&mut frame).len(), 1);
        frame.write(
            Rect {
                x: 10,
                y: 0,
                width: 1,
                height: 1,
            },
            &[0],
        );
        assert!(dirty(&mut frame).is_empty());
    }
}
