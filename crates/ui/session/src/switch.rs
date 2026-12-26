//! From one session to another: which one is in front, the picture that pushes the other one away, and the small
//! picture for the dock.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use gpui_kit::*;
use image::{Frame, RgbaImage};
use ui_kit::part::Part;

use crate::{SessionHandle, picture::Tile, remote::Remote};

const LASTS: Duration = Duration::from_millis(220);
/// For the window to draw the other picture, before it comes in front of it.
const DRAWS: Duration = Duration::from_millis(50);

/// The picture of the session that leaves.
pub struct Slide {
    tiles: Vec<(Bounds<Pixels>, Tile)>,
    /// `None`: it still covers everything.
    since: Option<Instant>,
    /// The new picture comes from below.
    from_below: bool,
}

impl Slide {
    /// How far both pictures are, as parts of the height: the one that leaves, then the one that comes.
    pub fn offsets(&self, now: Instant) -> (f32, f32) {
        let part = self.since.map_or(0., |since| {
            now.saturating_duration_since(since).as_secs_f32() / LASTS.as_secs_f32()
        });
        offsets(part, self.from_below)
    }

    pub fn tiles(&self) -> Vec<(Bounds<Pixels>, Tile)> {
        self.tiles.clone()
    }

    pub fn is_over(&self, now: Instant) -> bool {
        self.since
            .is_some_and(|since| now.saturating_duration_since(since) >= LASTS)
    }

    /// Out of the graphics memory of this window.
    pub fn release(self, window: &mut Window, cx: &mut App) {
        for (_, tile) in self.tiles {
            tile.release(window, cx);
        }
    }
}

fn offsets(part: f32, from_below: bool) -> (f32, f32) {
    // Fast at first, soft at the end.
    let gone = 1. - (1. - part.clamp(0., 1.)).powi(3);
    let direction = if from_below { 1. } else { -1. };
    (-gone * direction, (1. - gone) * direction)
}

impl SessionHandle {
    /// Every window of the session.
    pub fn windows(&self, cx: &App) -> Vec<isize> {
        self.remote.read(cx).hwnds()
    }

    /// In front of `other`, which was there before. In full screen on the same monitor its picture is pushed away. `show`
    /// brings the main window to the front, given as its number.
    pub fn activate(&self, other: Option<&Self>, from_below: bool, show: impl FnOnce(isize) + 'static, cx: &mut App) {
        let hwnd = self.hwnd();
        let slides = other.is_some_and(|other| self.slides_over(other, cx));
        if slides && let Some(other) = other {
            let tiles = other.remote.read(cx).tiles_on_screen();
            self.remote.update(cx, |remote, cx| {
                remote.covered = false;
                remote.slide = Some(Slide {
                    tiles,
                    since: None,
                    from_below,
                });
                cx.notify();
            });
        }
        let remote = self.remote.downgrade();
        cx.spawn(async move |cx| {
            if slides {
                cx.background_executor().timer(DRAWS).await;
            }
            if hwnd != 0 {
                show(hwnd);
            }
            _ = remote.update(cx, |remote, cx| {
                if let Some(slide) = &mut remote.slide {
                    slide.since = Some(Instant::now());
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn slides_over(&self, other: &Self, cx: &App) -> bool {
        let (this, other) = (self.remote.read(cx), other.remote.read(cx));
        let same = this
            .only_monitor()
            .is_some_and(|monitor| Some(monitor) == other.only_monitor());
        let there = |hwnd| hwnd != 0 && !win::foreground::is_minimized(hwnd);
        same && there(self.hwnd()) && there(other.main()) && win::window::has_animations()
    }

    pub fn minimize(&self, cx: &mut App) {
        let hwnd = self.hwnd();
        cx.spawn(async move |_| win::window::minimize(hwnd)).detach();
    }

    /// As the button of its window.
    pub fn close(&self, cx: &mut App) {
        self.remote.update(cx, |remote, cx| remote.finish(None, cx));
    }

    /// Nobody sees it: it draws nothing until this is over.
    pub fn set_covered(&self, covered: bool, cx: &mut App) {
        self.remote.update(cx, |remote, cx| {
            if std::mem::replace(&mut remote.covered, covered) && !covered {
                cx.notify();
            }
        });
    }

    /// Takes the full screen of the window it replaces, on this monitor, or its lack of it. The caller moves the window.
    pub fn set_fullscreen(&self, on: Option<win::monitors::Monitor>, cx: &mut App) {
        self.remote.update(cx, |remote, cx| remote.set_fullscreen(on, cx));
    }

    /// One desktop over several monitors, each with a window.
    pub fn spans(&self, cx: &App) -> bool {
        self.remote.read(cx).spans()
    }

    /// The monitor it fills alone.
    pub fn only_monitor(&self, cx: &App) -> Option<win::monitors::Monitor> {
        self.remote.read(cx).only_monitor()
    }

    /// While it shares the screen with others.
    pub fn set_part(&self, part: Option<Part>, cx: &mut App) {
        self.remote.update(cx, |remote, cx| remote.set_part(part, cx));
    }

    /// How many tiles the dock has: with several, Alt and a digit are for us, not for the remote computer.
    pub fn set_tiles(&self, tiles: usize, cx: &mut App) {
        self.remote.update(cx, |remote, cx| {
            if std::mem::replace(&mut remote.tiles, tiles) != tiles {
                cx.notify();
            }
        });
    }

    /// The desktop as last drawn, at most this large, in physical pixels.
    pub fn preview(&self, most: (u32, u32), cx: &App) -> Option<Arc<RenderImage>> {
        self.remote.read(cx).picture.reduced(most)
    }
}

/// `pixel` gives the BGRA value of a place of the desktop.
pub fn reduce(desktop: (u32, u32), most: (u32, u32), pixel: impl Fn(u32, u32) -> [u8; 4]) -> Option<Arc<RenderImage>> {
    /// Taken along each side for one pixel: enough for text to look like text.
    const SAMPLES: u32 = 3;
    if desktop.0 == 0 || desktop.1 == 0 {
        return None;
    }
    let ratio = (desktop.0 as f32 / most.0 as f32)
        .max(desktop.1 as f32 / most.1 as f32)
        .max(1.);
    let side = |length: u32| ((length as f32 / ratio) as u32).max(1);
    let (width, height) = (side(desktop.0), side(desktop.1));
    let at = |index: u32, sample: u32, length: u32| {
        let place = (index as f32 + (sample as f32 + 0.5) / SAMPLES as f32) * ratio;
        (place as u32).min(length - 1)
    };
    let small = RgbaImage::from_fn(width, height, |x, y| {
        let mut sum = [0_u32; 3];
        for sample in 0..SAMPLES * SAMPLES {
            let color = pixel(at(x, sample % SAMPLES, desktop.0), at(y, sample / SAMPLES, desktop.1));
            for (sum, part) in sum.iter_mut().zip(color) {
                *sum += u32::from(part);
            }
        }
        let [blue, green, red] = sum.map(|sum| (sum / (SAMPLES * SAMPLES)) as u8);
        image::Rgba([blue, green, red, 255])
    });
    Some(Arc::new(RenderImage::new(smallvec::smallvec![Frame::new(small)])))
}

impl Remote {
    /// The tiles of the main window, where they are.
    fn tiles_on_screen(&self) -> Vec<(Bounds<Pixels>, Tile)> {
        let Some(monitor) = self.only_monitor() else {
            return Vec::new();
        };
        let client = (monitor.width, monitor.height);
        self.picture
            .visible(self.placement(0, client), client, monitor.scale as f32 / 100.)
    }
}

#[cfg(test)]
mod tests {
    use super::{offsets, reduce};

    #[test]
    fn one_picture_pushes_the_other() {
        for from_below in [true, false] {
            let direction = if from_below { 1. } else { -1. };
            assert_eq!(offsets(0., from_below), (-0. * direction, direction));
            assert_eq!(offsets(2., from_below), (-direction, 0.));
            let (leaves, comes) = offsets(0.3, from_below);
            assert!((comes - leaves - direction).abs() < 0.001, "no gap between them");
        }
    }

    #[test]
    fn a_preview_keeps_the_shape_and_the_colours() {
        // Left half blue, right half red.
        let half = |x: u32, _: u32| if x < 960 { [255, 0, 0, 0] } else { [0, 0, 255, 0] };
        let small = reduce((1920, 1080), (224, 126), half).unwrap();
        let (width, height) = (small.size(0).width.0 as u32, small.size(0).height.0 as u32);
        assert!((220..=224).contains(&width) && (124..=126).contains(&height));
        let bytes = small.as_bytes(0).unwrap();
        assert_eq!(bytes[..4], [255, 0, 0, 255]);
        assert_eq!(bytes[bytes.len() - 4..], [0, 0, 255, 255]);
        assert!(reduce((0, 0), (10, 10), |_, _| [0; 4]).is_none());
        // Never larger than the desktop.
        assert_eq!(reduce((4, 2), (10, 10), |_, _| [0; 4]).unwrap().size(0).width.0, 4);
    }
}
