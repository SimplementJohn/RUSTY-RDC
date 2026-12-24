#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Monitor {
    /// Physical pixels in the virtual screen.
    pub left: i32,
    pub top: i32,
    pub width: u32,
    pub height: u32,
    pub primary: bool,
    /// Percent: 100, 125, 150...
    pub scale: u32,
}

impl Monitor {
    pub fn contains(&self, (x, y): (i32, i32)) -> bool {
        let inside = |value: i32, start: i32, length: u32| value >= start && value < start + length as i32;
        inside(x, self.left, self.width) && inside(y, self.top, self.height)
    }
}

pub(crate) fn sort(monitors: &mut [Monitor]) {
    monitors.sort_by_key(|monitor| (!monitor.primary, monitor.left, monitor.top));
}
