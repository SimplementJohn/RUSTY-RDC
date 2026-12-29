//! Where the remote desktop is in a window, in physical pixels.

use engine::{Desktop, DesktopMonitor, Rect};
use win::monitors::Monitor;

/// One desktop over these monitors. The protocol wants a primary one, at 0, 0: the first when there is none.
pub fn desktop_over(monitors: &[Monitor]) -> Desktop {
    let primary = monitors.iter().position(|monitor| monitor.primary).unwrap_or(0);
    let origin = monitors
        .get(primary)
        .map_or((0, 0), |monitor| (monitor.left, monitor.top));
    let relative = monitors.iter().enumerate().map(|(index, monitor)| DesktopMonitor {
        left: monitor.left - origin.0,
        top: monitor.top - origin.1,
        width: monitor.width,
        height: monitor.height,
        primary: index == primary,
        scale: monitor.scale,
    });
    Desktop::Monitors(relative.collect())
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Placement {
    /// The desktop's top-left corner in the window. Negative on monitors that show a middle part.
    pub origin: (f32, f32),
    /// Window pixels for one remote pixel.
    pub scale: f32,
    pub desktop: (u32, u32),
}

/// The size of the desktop that covers them all.
pub fn extent(monitors: &[Monitor]) -> (u32, u32) {
    let span = |start: fn(&Monitor) -> i32, length: fn(&Monitor) -> u32| {
        let end = monitors
            .iter()
            .map(|monitor| start(monitor) + length(monitor) as i32)
            .max();
        let start = monitors.iter().map(start).min();
        end.zip(start).map_or(0, |(end, start)| (end - start) as u32)
    };
    (
        span(|monitor| monitor.left, |monitor| monitor.width),
        span(|monitor| monitor.top, |monitor| monitor.height),
    )
}

impl Placement {
    pub fn unscaled(desktop: (u32, u32), origin: (i32, i32)) -> Self {
        Self {
            origin: (origin.0 as f32, origin.1 as f32),
            scale: 1.,
            desktop,
        }
    }

    /// As large as the window allows, centred, proportions kept.
    pub fn fitted(desktop: (u32, u32), client: (u32, u32)) -> Self {
        let (width, height) = (desktop.0.max(1) as f32, desktop.1.max(1) as f32);
        let scale = (client.0 as f32 / width).min(client.1 as f32 / height);
        Self {
            origin: (
                ((client.0 as f32 - width * scale) / 2.).floor(),
                ((client.1 as f32 - height * scale) / 2.).floor(),
            ),
            scale,
            desktop,
        }
    }

    /// The part one of the monitors shows, unscaled.
    pub fn on_monitor(desktop: (u32, u32), monitors: &[Monitor], index: usize) -> Self {
        let left = monitors.iter().map(|monitor| monitor.left).min().unwrap_or(0);
        let top = monitors.iter().map(|monitor| monitor.top).min().unwrap_or(0);
        let monitor = monitors[index];
        if extent(monitors) == desktop {
            Self::unscaled(desktop, (left - monitor.left, top - monitor.top))
        } else if index == 0 {
            // The server made a desktop for one monitor only.
            Self::unscaled(desktop, (0, 0))
        } else {
            Self::unscaled(desktop, (monitor.width as i32, 0))
        }
    }

    /// The desktop still covers these monitors, and the window only shows the first: all of the window, so that nothing
    /// of the others is in view.
    pub fn of_first(monitors: &[Monitor], client: (u32, u32)) -> Self {
        let desktop = extent(monitors);
        let whole = Self::on_monitor(desktop, monitors, 0);
        let monitor = monitors[0];
        let scale = |client: u32, length: u32| client as f32 / length.max(1) as f32;
        let scale = scale(client.0, monitor.width).max(scale(client.1, monitor.height));
        Self {
            origin: (whole.origin.0 * scale, whole.origin.1 * scale),
            scale,
            desktop,
        }
    }

    /// The remote pixel under a point of the window, or the nearest one.
    pub fn to_remote(self, x: f32, y: f32) -> (u16, u16) {
        let axis = |value: f32, origin: f32, length: u32| {
            let last = length.clamp(1, 1 << 16) - 1;
            // A window without area has no scale; the cast turns what comes out into a valid number.
            (((value - origin) / self.scale).floor() as i64).clamp(0, last.into()) as u16
        };
        (
            axis(x, self.origin.0, self.desktop.0),
            axis(y, self.origin.1, self.desktop.1),
        )
    }

    pub fn contains(self, x: f32, y: f32) -> bool {
        let inside =
            |value: f32, origin: f32, length: u32| value >= origin && value < origin + length as f32 * self.scale;
        inside(x, self.origin.0, self.desktop.0) && inside(y, self.origin.1, self.desktop.1)
    }

    /// Left, top, right, bottom of a part of the desktop. On whole pixels, so that neighbours touch.
    pub fn edges(self, rect: Rect) -> [f32; 4] {
        let x = |value: u32| (self.origin.0 + value as f32 * self.scale).round();
        let y = |value: u32| (self.origin.1 + value as f32 * self.scale).round();
        [x(rect.x), y(rect.y), x(rect.x + rect.width), y(rect.y + rect.height)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unscaled_points_are_exact_and_clamped_to_the_desktop() {
        let placement = Placement::unscaled((800, 600), (0, 0));
        assert_eq!(placement.to_remote(0., 0.), (0, 0));
        assert_eq!(placement.to_remote(799., 599.), (799, 599));
        // A drag that left the window.
        assert_eq!(placement.to_remote(-40., 9000.), (0, 599));
        assert!(placement.contains(799., 0.));
        assert!(!placement.contains(800., 0.));
    }

    fn monitor(left: i32, top: i32, primary: bool) -> Monitor {
        Monitor {
            left,
            top,
            width: 1920,
            height: 1080,
            primary,
            scale: 100,
        }
    }

    #[test]
    fn each_monitor_shows_its_part() {
        // The second is left of the primary, and a little lower.
        let monitors = [monitor(0, 0, true), monitor(-1920, 200, false)];
        let [primary, second] = [0, 1].map(|index| Placement::on_monitor((3840, 1280), &monitors, index));
        assert_eq!(primary.to_remote(0., 10.), (1920, 10));
        assert_eq!(second.to_remote(0., 10.), (0, 210));
        // A drag towards the other monitor goes on there.
        assert_eq!(primary.to_remote(-100., 10.), (1820, 10));
    }

    #[test]
    fn a_desktop_for_one_monitor_is_on_the_primary() {
        let monitors = [monitor(0, 0, true), monitor(-1920, 0, false)];
        let [primary, second] = [0, 1].map(|index| Placement::on_monitor((1920, 1080), &monitors, index));
        assert!(primary.contains(0., 0.));
        assert!(!second.contains(1919., 0.));
    }

    #[test]
    fn the_first_monitor_alone_fills_a_window() {
        let monitors = [monitor(0, 0, true), monitor(-1920, 200, false)];
        let full = Placement::of_first(&monitors, (1920, 1080));
        assert_eq!(full, Placement::on_monitor((3840, 1280), &monitors, 0));
        // Of another shape: a part is cut off, and the other monitor stays out of view.
        let window = Placement::of_first(&monitors, (960, 270));
        assert_eq!(window.to_remote(0., 0.), (1920, 0));
        assert_eq!(window.to_remote(959., 0.), (3838, 0));
    }

    #[test]
    fn a_fitted_desktop_is_centred() {
        let placement = Placement::fitted((1600, 900), (800, 600));
        assert_eq!(placement.scale, 0.5);
        assert_eq!(placement.origin, (0., 75.));
        assert_eq!(placement.to_remote(400., 300.), (800, 450));
        assert!(!placement.contains(400., 74.));
        assert_eq!(placement.to_remote(400., 10.), (800, 0));
    }

    #[test]
    fn neighbour_tiles_touch_at_any_scale() {
        let placement = Placement::fitted((1000, 700), (733, 519));
        let tile = |x| Rect {
            x,
            y: 0,
            width: 256,
            height: 256,
        };
        assert_eq!(placement.edges(tile(0))[2], placement.edges(tile(256))[0]);
    }

    #[test]
    fn nothing_breaks_without_area() {
        assert_eq!(Placement::default().to_remote(5., 5.), (0, 0));
        assert_eq!(Placement::fitted((0, 0), (0, 0)).to_remote(5., 5.), (0, 0));
        assert_eq!(Placement::fitted((800, 600), (0, 0)).to_remote(5., 5.), (799, 599));
    }
}
