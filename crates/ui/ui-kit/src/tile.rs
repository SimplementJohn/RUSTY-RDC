//! The logo of a saved server: a drawing or a picture of the user, on a tile of its colour.

use std::{cell::RefCell, collections::HashMap, io::Cursor, rc::Rc, sync::Arc};

use gpui_kit::*;
use image::{Frame, ImageFormat, ImageReader, Limits, RgbaImage, imageops::FilterType};

use crate::theme;

macro_rules! logos {
    ($($name:literal),* $(,)?) => {
        /// The drawings a server can have. Their names are saved: never change one.
        pub const LOGOS: [&str; [$($name),*].len()] = [$($name),*];

        fn drawing(name: &str) -> Option<&'static str> {
            Some(match name {
                $($name => include_str!(concat!("../assets/logos/", $name, ".svg")),)*
                _ => return None,
            })
        }
    };
}

logos![
    "server",
    "monitor",
    "laptop",
    "database",
    "hard-drive",
    "cloud",
    "network",
    "globe",
    "shield",
    "terminal",
    "code",
    "printer",
    "building-2",
    "factory",
    "warehouse",
    "store",
    "house",
    "hospital",
    "school",
    "landmark",
    "briefcase",
    "users",
    "truck",
    "wine",
];

/// Longest side of a picture we keep.
const KEPT: u32 = 128;
/// Larger files and pictures are refused before they are read.
pub const MAX_FILE: u64 = 8 * 1024 * 1024;
const MAX_SIDE: u32 = 8192;
const MAX_MEMORY: u64 = 256 * 1024 * 1024;

/// A picture of the user, ready to draw at any size.
#[derive(Clone)]
pub struct Picture(Rc<Kept>);

struct Kept {
    image: RgbaImage,
    /// By physical size.
    scaled: RefCell<HashMap<u32, Arc<RenderImage>>>,
}

/// The logo of one server.
#[derive(Clone)]
pub struct Face {
    pub color: u8,
    /// A name of [`LOGOS`].
    pub drawing: SharedString,
    /// Instead of the drawing.
    pub picture: Option<Picture>,
}

impl Face {
    /// `size` in logical pixels.
    pub fn tile(&self, size: f32, window: &Window) -> Div {
        tile(self.color, &self.drawing, self.picture.as_ref(), size, window)
    }
}

impl Default for Face {
    /// Of a computer that is not saved.
    fn default() -> Self {
        Self {
            // The grey one.
            color: theme::SERVER_COLORS - 1,
            drawing: LOGOS[0].into(),
            picture: None,
        }
    }
}

/// Decoded, on any thread.
pub struct Decoded(RgbaImage);

impl Decoded {
    /// A PNG, JPEG or ICO file. `None` for anything else, or when it is too large.
    pub fn read(file: &[u8]) -> Option<Self> {
        if file.len() as u64 > MAX_FILE {
            return None;
        }
        let mut limits = Limits::default();
        limits.max_image_width = Some(MAX_SIDE);
        limits.max_image_height = Some(MAX_SIDE);
        limits.max_alloc = Some(MAX_MEMORY);
        let mut reader = ImageReader::new(Cursor::new(file)).with_guessed_format().ok()?;
        reader.limits(limits);
        if !matches!(
            reader.format()?,
            ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::Ico
        ) {
            return None;
        }
        let image = reader.decode().ok()?;
        let image = if image.width().max(image.height()) > KEPT {
            image.resize(KEPT, KEPT, FilterType::Lanczos3)
        } else {
            image
        };
        Some(Self(image.into_rgba8()))
    }

    pub fn to_png(&self) -> Option<Vec<u8>> {
        let mut png = Vec::new();
        self.0.write_to(&mut Cursor::new(&mut png), ImageFormat::Png).ok()?;
        Some(png)
    }
}

impl From<Decoded> for Picture {
    fn from(decoded: Decoded) -> Self {
        Self(Rc::new(Kept {
            image: decoded.0,
            scaled: RefCell::default(),
        }))
    }
}

impl Picture {
    /// Scaled here: the GPU would leave jagged edges.
    fn at(&self, physical: u32) -> Arc<RenderImage> {
        let mut scaled = self.0.scaled.borrow_mut();
        let image = scaled.entry(physical).or_insert_with(|| {
            let (width, height) = self.0.image.dimensions();
            let longest = width.max(height).max(1);
            let side = |length: u32| (length * physical / longest).max(1);
            let mut pixels = image::imageops::resize(&self.0.image, side(width), side(height), FilterType::Lanczos3);
            // GPUI wants BGRA.
            for pixel in pixels.pixels_mut() {
                pixel.0.swap(0, 2);
            }
            Arc::new(RenderImage::new(smallvec::smallvec![Frame::new(pixels)]))
        });
        image.clone()
    }
}

/// `drawing`: a name of [`LOGOS`], the first one when it is unknown. A `picture` replaces it. `size` in logical pixels.
pub fn tile(color: u8, drawing: &str, picture: Option<&Picture>, size: f32, window: &Window) -> Div {
    let physical = |length: f32| (length * window.scale_factor()).round() as u32;
    let (image, side) = match picture {
        Some(picture) => {
            let side = size * 0.8;
            (Some(picture.at(physical(side))), side)
        }
        None => {
            let side = size * 0.6;
            (draw(drawing, physical(side)), side)
        }
    };
    div()
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .size(px(size))
        .rounded(px(size * 0.22))
        .bg(theme::server_color(color))
        .children(image.map(|image| img(image).size(px(side)).object_fit(ObjectFit::Contain)))
}

fn draw(name: &str, physical: u32) -> Option<Arc<RenderImage>> {
    type Drawn = HashMap<(&'static str, u32), Option<Arc<RenderImage>>>;
    thread_local! {
        // Our drawings name no other file and hold no text.
        static RENDERER: SvgRenderer = SvgRenderer::new(Arc::new(()));
        static DRAWN: RefCell<Drawn> = RefCell::default();
    }
    let name = LOGOS.iter().find(|known| **known == name).unwrap_or(&LOGOS[0]);
    DRAWN.with_borrow_mut(|drawn| {
        drawn
            .entry((name, physical))
            .or_insert_with(|| {
                // White reads on every colour of the palette.
                let svg = drawing(name)?.replace("currentColor", "#ffffff");
                let side = DevicePixels(physical as i32);
                RENDERER.with(|renderer| {
                    let svg = renderer.parse_svg(svg.as_bytes()).ok()?;
                    renderer.render_parsed(&svg, SvgSize::ExactSize(size(side, side))).ok()
                })
            })
            .clone()
    })
}

#[cfg(test)]
mod tests {
    // Not everything: GPUI has a `test` macro of its own.
    use super::{Cursor, Decoded, ImageFormat, KEPT, LOGOS, Picture, RgbaImage, draw};

    fn file(width: u32, height: u32, format: ImageFormat) -> Vec<u8> {
        let mut file = Vec::new();
        let image = image::DynamicImage::from(RgbaImage::from_pixel(width, height, image::Rgba([200, 10, 20, 255])));
        let image = if format == ImageFormat::Jpeg {
            image.into_rgb8().into()
        } else {
            image
        };
        image.write_to(&mut Cursor::new(&mut file), format).unwrap();
        file
    }

    #[test]
    fn every_logo_is_drawn() {
        for name in LOGOS {
            let image = draw(name, 40).unwrap();
            let white = |pixel: &[u8; 4]| pixel[0] > 250 && pixel[3] > 250;
            assert!(
                image.as_bytes(0).unwrap().as_chunks::<4>().0.iter().any(white),
                "{name} is empty"
            );
        }
        assert!(draw("unknown", 40).is_some());
    }

    #[test]
    fn pictures_are_made_small_and_keep_their_shape() {
        for format in [ImageFormat::Png, ImageFormat::Jpeg] {
            let decoded = Decoded::read(&file(600, 300, format)).unwrap();
            assert_eq!(decoded.0.dimensions(), (KEPT, KEPT / 2));
            let png = decoded.to_png().unwrap();
            let again = Decoded::read(&png).unwrap();
            assert_eq!(again.0.dimensions(), (KEPT, KEPT / 2));
            let size = Picture::from(again).at(32).size(0);
            assert_eq!((size.width.0, size.height.0), (32, 16));
        }
        assert!(Decoded::read(&file(64, 64, ImageFormat::Ico)).is_some());
    }

    #[test]
    fn other_files_and_huge_pictures_are_refused() {
        assert!(Decoded::read(b"<svg xmlns='http://www.w3.org/2000/svg'/>").is_none());
        assert!(Decoded::read(b"").is_none());
        assert!(Decoded::read(&file(9000, 1, ImageFormat::Png)).is_none());
    }
}
