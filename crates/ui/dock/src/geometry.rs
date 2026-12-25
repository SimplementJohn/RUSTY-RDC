//! Where everything is, in logical pixels of the window of the dock. The window is as high as the monitor, or as the
//! session it is in.

/// Room for the dock, and for what opens beside it.
pub const WINDOW: f32 = 324.;
pub const DOCK: f32 = 56.;
/// Between the dock and the edge of the screen, and between the dock and the panel.
const EDGE: f32 = 8.;
pub const PANEL: f32 = 240.;
pub const PAD: f32 = 8.;
pub const GRIP: f32 = 12.;
const GAP: f32 = 8.;
const SEPARATOR: f32 = 9.;
pub const BUTTON: f32 = 28.;
const LARGEST: f32 = 40.;
const SMALLEST: f32 = 20.;
/// At rest: how long the wave is, and how wide the strip that feels the mouse.
pub const WAVE: f32 = 132.;
pub const STRIP: f32 = 14.;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Side {
    #[default]
    Left,
    Right,
}

/// What the user chose. Remembered between two starts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub side: Side,
    /// Its middle, as a part of the height of the screen.
    pub middle: f32,
    /// It stays open.
    pub pinned: bool,
}

impl Default for Place {
    fn default() -> Self {
        Self {
            side: Side::default(),
            middle: 0.5,
            pinned: false,
        }
    }
}

impl Place {
    pub fn to_text(self) -> String {
        let side = match self.side {
            Side::Left => "left",
            Side::Right => "right",
        };
        let pinned = if self.pinned { "pinned" } else { "hidden" };
        format!("{side} {:.3} {pinned}", self.middle)
    }

    /// The default for anything that is not such a text.
    pub fn from_text(text: &str) -> Self {
        let parts: Vec<&str> = text.split_whitespace().collect();
        let [side, middle, pinned] = parts[..] else {
            return Self::default();
        };
        let Some(middle) = middle.parse::<f32>().ok().filter(|middle| middle.is_finite()) else {
            return Self::default();
        };
        Self {
            side: if side == "right" { Side::Right } else { Side::Left },
            middle: middle.clamp(0., 1.),
            pinned: pinned == "pinned",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
}

impl Area {
    pub fn contains(&self, (x, y): (f32, f32)) -> bool {
        (self.left..self.left + self.width).contains(&x) && (self.top..self.top + self.height).contains(&y)
    }

    pub fn grown(self, by: f32) -> Self {
        Self {
            left: self.left - by,
            top: self.top - by,
            width: self.width + 2. * by,
            height: self.height + 2. * by,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Geometry {
    /// Of the window.
    pub height: f32,
    pub place: Place,
    pub sessions: usize,
    /// Under the sessions.
    pub buttons: usize,
}

impl Geometry {
    fn fixed(&self) -> f32 {
        2. * PAD + GRIP + SEPARATOR + self.buttons as f32 * (BUTTON + 4.)
    }

    /// The window is at least this high, even over a lower one.
    pub fn least(&self) -> f32 {
        2. * EDGE + self.fixed() + self.sessions as f32 * (SMALLEST + GAP)
    }

    /// Many sessions make smaller tiles.
    pub fn tile(&self) -> f32 {
        let room = self.height * 0.9 - self.fixed();
        (room / self.sessions.max(1) as f32 - GAP).clamp(SMALLEST, LARGEST)
    }

    pub fn dock(&self) -> Area {
        let height = self.fixed() + self.sessions as f32 * (self.tile() + GAP);
        let lowest = (self.height - height - EDGE).max(EDGE);
        Area {
            left: match self.place.side {
                Side::Left => EDGE,
                Side::Right => WINDOW - EDGE - DOCK,
            },
            top: (self.place.middle * self.height - height / 2.).clamp(EDGE, lowest),
            width: DOCK,
            height,
        }
    }

    /// Inside the dock.
    pub fn session_top(&self, index: usize) -> f32 {
        PAD + GRIP + index as f32 * (self.tile() + GAP)
    }

    /// Of the session a tile dragged there takes the place of. `top`: of the tile, inside the dock.
    pub fn index_at(&self, top: f32) -> usize {
        let index = ((top - PAD - GRIP) / (self.tile() + GAP)).round().max(0.) as usize;
        index.min(self.sessions.saturating_sub(1))
    }

    pub fn separator_top(&self) -> f32 {
        self.session_top(self.sessions)
    }

    pub fn button_top(&self, index: usize) -> f32 {
        self.separator_top() + SEPARATOR + index as f32 * (BUTTON + 4.)
    }

    /// Beside the dock, its middle at `middle` when there is room. `middle`: inside the dock.
    pub fn panel(&self, middle: f32, height: f32) -> Area {
        let dock = self.dock();
        let lowest = (self.height - height - EDGE).max(EDGE);
        Area {
            left: match self.place.side {
                Side::Left => dock.left + DOCK + EDGE,
                Side::Right => dock.left - EDGE - PANEL,
            },
            top: (dock.top + middle - height / 2.).clamp(EDGE, lowest),
            width: PANEL,
            height,
        }
    }

    /// The strip at rest.
    pub fn strip(&self) -> Area {
        let lowest = (self.height - WAVE).max(0.);
        Area {
            left: match self.place.side {
                Side::Left => 0.,
                Side::Right => WINDOW - STRIP,
            },
            top: (self.place.middle * self.height - WAVE / 2.).clamp(0., lowest),
            width: STRIP,
            height: WAVE,
        }
    }
}

/// How far the wave comes out of the edge. `along`: 0 to 1 over its length. `seconds` since the ripple began, `ripple`
/// its strength from 0 to 1.
pub fn wave(along: f32, seconds: f32, ripple: f32) -> f32 {
    use std::f32::consts::PI;
    // Nothing at both ends, so that it grows out of the edge.
    let hill = (PI * along.clamp(0., 1.)).sin();
    let ripples = (2. * PI * (2. * along - 0.9 * seconds)).sin();
    hill * hill * (5. + ripple * (2. + 3. * ripples))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn geometry(side: Side, sessions: usize) -> Geometry {
        Geometry {
            height: 1080.,
            place: Place {
                side,
                ..Place::default()
            },
            sessions,
            buttons: 2,
        }
    }

    #[test]
    fn the_place_is_remembered() {
        let place = Place {
            side: Side::Right,
            middle: 0.25,
            pinned: true,
        };
        assert_eq!(Place::from_text(&place.to_text()), place);
        for text in ["", "left", "left x pinned", "left NaN pinned", "a b c d"] {
            assert_eq!(Place::from_text(text), Place::default(), "{text}");
        }
        assert_eq!(Place::from_text("right 9 hidden").middle, 1.);
    }

    #[test]
    fn everything_stays_in_the_window() {
        for side in [Side::Left, Side::Right] {
            for sessions in [1, 3, 12, 30] {
                for middle in [0., 0.5, 1.] {
                    let mut geometry = geometry(side, sessions);
                    geometry.place.middle = middle;
                    let dock = geometry.dock();
                    let panel = geometry.panel(geometry.session_top(0), 200.);
                    for area in [dock, panel, geometry.strip()] {
                        assert!(area.left >= 0. && area.left + area.width <= WINDOW, "{area:?}");
                        assert!(area.top >= 0. && area.top + area.height <= 1080., "{area:?}");
                    }
                    let apart = panel.left >= dock.left + dock.width || panel.left + panel.width <= dock.left;
                    assert!(apart, "{panel:?} is over {dock:?}");
                    assert!(geometry.button_top(1) + BUTTON <= dock.height);
                }
            }
        }
    }

    #[test]
    fn a_dragged_tile_finds_its_place() {
        let geometry = geometry(Side::Left, 4);
        for index in 0..4 {
            assert_eq!(geometry.index_at(geometry.session_top(index) + 6.), index);
        }
        assert_eq!((geometry.index_at(-500.), geometry.index_at(5000.)), (0, 3));
    }

    #[test]
    fn the_wave_comes_out_of_the_edge_and_stays_in_its_strip() {
        for step in 0..200 {
            let seconds = step as f32 / 50.;
            assert!(wave(0., seconds, 1.).abs() < 0.01 && wave(1., seconds, 1.).abs() < 0.01);
            for along in 0..=20 {
                let out = wave(along as f32 / 20., seconds, 1.);
                assert!((0. ..=STRIP).contains(&out), "{out}");
            }
        }
        assert_eq!(wave(0.5, 0., 0.), wave(0.5, 3., 0.), "still between two ripples");
    }
}
