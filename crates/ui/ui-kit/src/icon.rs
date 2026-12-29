use std::{cell::RefCell, collections::HashMap, sync::Arc};

use gpui_kit::*;
use image::{Frame, RgbaImage, imageops::FilterType};
use win::icons::Icon;

use crate::theme;

/// By icon, whether it is ours, and physical size.
type Loaded = HashMap<(Icon, bool, u32), Option<Arc<RenderImage>>>;

thread_local! {
    /// `None` when this Windows does not have the icon.
    static LOADED: RefCell<Loaded> = RefCell::default();
}

/// Our logo, scaled here: the GPU would leave jagged edges.
pub fn logo(size: f32, window: &Window) -> AnyElement {
    thread_local! {
        static LOADED: RefCell<HashMap<u32, Option<Arc<RenderImage>>>> = RefCell::default();
    }
    let physical = (size * window.scale_factor()).round() as u32;
    let image = LOADED.with_borrow_mut(|loaded| loaded.entry(physical).or_insert_with(|| draw_logo(physical)).clone());
    match image {
        Some(image) => img(image).size(px(size)).into_any_element(),
        None => drawing(Icon::App, size).into_any_element(),
    }
}

fn scaled_logo(physical: u32) -> Option<RgbaImage> {
    const LOGO: &[u8] = include_bytes!("../../../app/assets/icon/rusty-rdc-512.png");
    let logo = image::load_from_memory(LOGO).ok()?;
    Some(logo.resize(physical, physical, FilterType::Lanczos3).into_rgba8())
}

/// Windows takes it from the program.
#[cfg(not(windows))]
pub(crate) fn use_for_windows() {
    const SIDE: u32 = 128;
    if let Some(logo) = scaled_logo(SIDE) {
        win::window::use_icon(SIDE, &logo);
    }
}

fn draw_logo(physical: u32) -> Option<Arc<RenderImage>> {
    let mut pixels = scaled_logo(physical)?;
    // GPUI wants BGRA.
    for pixel in pixels.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Some(Arc::new(RenderImage::new(smallvec::smallvec![Frame::new(pixels)])))
}

/// Ours, or in the original style the one of mstsc when this computer has it, else a plain drawing. `size` in logical
/// pixels.
pub fn icon(icon: Icon, size: f32, window: &Window) -> AnyElement {
    let physical = (size * window.scale_factor()).round() as u32;
    let own = theme::has_own_icons();
    let image = LOADED.with_borrow_mut(|loaded| {
        loaded
            .entry((icon, own, physical))
            .or_insert_with(|| {
                if own {
                    draw(icon, physical)
                } else {
                    load(icon, physical)
                }
            })
            .clone()
    });
    match image {
        Some(image) => img(image).size(px(size)).into_any_element(),
        None => drawing(icon, size).into_any_element(),
    }
}

fn draw(icon: Icon, physical: u32) -> Option<Arc<RenderImage>> {
    thread_local! {
        // Our drawings name no other file and hold no text.
        static RENDERER: SvgRenderer = SvgRenderer::new(Arc::new(()));
    }
    let side = DevicePixels(physical as i32);
    RENDERER.with(|renderer| {
        let svg = renderer.parse_svg(drawn(icon)?).ok()?;
        renderer.render_parsed(&svg, SvgSize::ExactSize(size(side, side))).ok()
    })
}

fn drawn(icon: Icon) -> Option<&'static [u8]> {
    macro_rules! svg {
        ($name:literal) => {
            include_bytes!(concat!("../assets/icons/", $name, ".svg"))
        };
    }
    Some(match icon {
        // It has a function of its own.
        Icon::App => return None,
        Icon::LogonSettings => svg!("logon-settings"),
        Icon::ConnectionFile => svg!("connection-file"),
        Icon::DisplayConfig => svg!("display"),
        Icon::Colors => svg!("colors"),
        Icon::Audio => svg!("audio"),
        Icon::Keyboard => svg!("keyboard"),
        Icon::LocalDevices => svg!("local-devices"),
        Icon::Performance => svg!("performance"),
        Icon::ServerAuth => svg!("server-authentication"),
        Icon::Gateway => svg!("gateway"),
        Icon::UserAuth => svg!("user-authentication"),
        Icon::Warning => svg!("warning"),
        Icon::Error => svg!("error"),
    })
}

fn load(icon: Icon, physical: u32) -> Option<Arc<RenderImage>> {
    let bitmap = win::icons::load(icon, physical)?;
    // GPUI keeps images in BGRA too: the "RGBA" of the type is only a name here.
    let pixels = RgbaImage::from_raw(bitmap.width, bitmap.height, bitmap.bgra)?;
    Some(Arc::new(RenderImage::new(smallvec::smallvec![Frame::new(pixels)])))
}

/// A coloured disc for messages, a small screen for everything else.
fn drawing(icon: Icon, size: f32) -> impl IntoElement {
    let unit = move |value: f32| px(value * size / 32.);
    let part = move |left: f32, top: f32, width: f32, height: f32, color: u32| {
        div()
            .absolute()
            .left(unit(left))
            .top(unit(top))
            .w(unit(width))
            .h(unit(height))
            .bg(rgb(color))
    };
    let drawing = div().relative().flex_none().size(px(size));
    match icon {
        Icon::Warning | Icon::Error => {
            let color = if icon == Icon::Warning { 0xe8a600 } else { 0xc42b1c };
            drawing
                .child(part(2., 2., 28., 28., color).rounded_full())
                .child(part(14., 8., 4., 10., 0xffffff))
                .child(part(14., 21., 4., 4., 0xffffff))
        }
        _ => drawing
            .child(part(2., 4., 28., 20., 0x8a93a0).rounded(unit(2.)))
            .child(part(4., 6., 24., 16., 0x1f5fbf))
            .child(part(13., 24., 6., 3., 0x8a93a0))
            .child(part(9., 27., 14., 2., 0x8a93a0)),
    }
}

#[cfg(test)]
mod tests {
    // Not everything: GPUI has a `test` macro of its own.
    use super::{Icon, draw};

    #[test]
    fn every_icon_of_ours_is_drawn_at_the_exact_size() {
        for icon in [
            Icon::LogonSettings,
            Icon::ConnectionFile,
            Icon::DisplayConfig,
            Icon::Colors,
            Icon::Audio,
            Icon::Keyboard,
            Icon::LocalDevices,
            Icon::Performance,
            Icon::ServerAuth,
            Icon::Gateway,
            Icon::UserAuth,
            Icon::Warning,
            Icon::Error,
        ] {
            for physical in [32, 48, 64] {
                let image = draw(icon, physical).unwrap();
                let size = image.size(0);
                assert_eq!((size.width.0, size.height.0), (physical as i32, physical as i32));
                let orange = |pixel: &[u8; 4]| pixel[2] > 180 && pixel[2] > pixel[0].saturating_add(80);
                let pixels = image.as_bytes(0).unwrap();
                assert!(pixels.as_chunks::<4>().0.iter().any(orange), "{icon:?} is not drawn");
            }
        }
    }
}
