//! The pointer of the remote desktop, as one of the X server: it moves without waiting for any program.

use std::fmt;

use x11rb::{
    connection::Connection as _,
    protocol::{
        render::{ConnectionExt as _, CreatePictureAux, PictType},
        xproto::{ConnectionExt as _, CreateGCAux, ImageFormat, ImageOrder},
    },
};

use super::x11::{Display, display, on};

pub struct Cursor(u32);

#[derive(Debug)]
pub struct Error(Box<dyn std::error::Error>);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl std::error::Error for Error {}

impl Cursor {
    /// `bgra`: straight alpha, top row first.
    pub fn new(width: u32, height: u32, hotspot: (u32, u32), bgra: &[u8]) -> Result<Self, Error> {
        assert_eq!(bgra.len(), width as usize * height as usize * 4);
        let display = display().ok_or_else(|| Error("there is no X server".into()))?;
        create(display, width, height, hotspot, bgra).map_err(Error)
    }
}

fn create(
    display: &Display,
    width: u32,
    height: u32,
    hotspot: (u32, u32),
    bgra: &[u8],
) -> Result<Cursor, Box<dyn std::error::Error>> {
    let x = &display.connection;
    let size = (u16::try_from(width)?, u16::try_from(height)?);
    if x.setup().image_byte_order != ImageOrder::LSB_FIRST {
        return Err("the X server is of another kind of computer".into());
    }
    let formats = x.render_query_pict_formats()?.reply()?.formats;
    let with_alpha = |format: &&x11rb::protocol::render::Pictforminfo| {
        let colors = format.direct;
        format.type_ == PictType::DIRECT
            && format.depth == 32
            && (
                colors.alpha_shift,
                colors.red_shift,
                colors.green_shift,
                colors.blue_shift,
            ) == (24, 16, 8, 0)
    };
    let format = formats.iter().find(with_alpha).ok_or("no pictures with transparency")?;
    // The X server wants the colours multiplied by the transparency.
    let mut pixels = bgra.to_vec();
    for pixel in pixels.as_chunks_mut::<4>().0 {
        let alpha = u32::from(pixel[3]);
        for color in &mut pixel[..3] {
            *color = ((u32::from(*color) * alpha + 127) / 255) as u8;
        }
    }
    let (pixmap, context, picture, cursor) = (x.generate_id()?, x.generate_id()?, x.generate_id()?, x.generate_id()?);
    x.create_pixmap(32, pixmap, display.root, size.0, size.1)?;
    x.create_gc(context, pixmap, &CreateGCAux::new())?;
    x.put_image(
        ImageFormat::Z_PIXMAP,
        pixmap,
        context,
        size.0,
        size.1,
        0,
        0,
        0,
        32,
        &pixels,
    )?;
    x.render_create_picture(picture, pixmap, format.id, &CreatePictureAux::new())?;
    let created = x
        .render_create_cursor(cursor, picture, hotspot.0 as u16, hotspot.1 as u16)?
        .check();
    x.render_free_picture(picture)?;
    x.free_gc(context)?;
    x.free_pixmap(pixmap)?;
    x.flush()?;
    created?;
    Ok(Cursor(cursor))
}

impl Drop for Cursor {
    fn drop(&mut self) {
        // It stays on the screen for as long as a window has it.
        if let Some(display) = display() {
            display.send(display.connection.free_cursor(self.0));
        }
    }
}

/// What the mouse looks like over a window. `None`: as usual.
pub fn show(hwnd: isize, cursor: Option<&Cursor>) {
    if let Some((display, window)) = on(hwnd) {
        display.set_cursor(window, cursor.map_or(0, |cursor| cursor.0));
    }
}
