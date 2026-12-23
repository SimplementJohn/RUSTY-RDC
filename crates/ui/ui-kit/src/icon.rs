use std::{cell::RefCell, collections::HashMap, sync::Arc};

use gpui_kit::*;
use image::{Frame, RgbaImage};
use win::icons::Icon;

type Loaded = HashMap<(Icon, u32), Option<Arc<RenderImage>>>;

thread_local! {
    /// By icon and physical size. `None` when this Windows does not have the icon.
    static LOADED: RefCell<Loaded> = RefCell::default();
}

/// Windows' own mstsc icon when this computer has it, else a plain drawing. `size` in logical pixels.
pub fn icon(icon: Icon, size: f32, window: &Window) -> AnyElement {
    let physical = (size * window.scale_factor()).round() as u32;
    let image = LOADED.with_borrow_mut(|loaded| {
        loaded
            .entry((icon, physical))
            .or_insert_with(|| load(icon, physical))
            .clone()
    });
    match image {
        Some(image) => img(image).size(px(size)).into_any_element(),
        None => drawing(icon, size).into_any_element(),
    }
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
