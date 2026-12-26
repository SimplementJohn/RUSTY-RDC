//! Which session is where: two columns, each with one or two sessions. Everything here is in parts of the whole, from
//! 0 to 1, but for [`Layout::places`].

/// Over each session: its name, and what moves it.
pub const HEADER: f32 = 28.;
/// Between two sessions, where the mouse takes hold to change their sizes.
pub const GAP: f32 = 6.;
/// Around each session: it is lit for the one that has the keyboard.
pub const FRAME: f32 = 2.;
/// A column or a row is never smaller.
const LEAST: f32 = 0.2;
pub const MOST: usize = 4;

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
}

#[derive(Clone, Debug, PartialEq)]
struct Column {
    /// From top to bottom, one or two.
    ids: Vec<u64>,
    middle: f32,
}

impl Column {
    fn of(id: u64) -> Self {
        Self {
            ids: vec![id],
            middle: 0.5,
        }
    }
}

/// Where a session is dropped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zone {
    /// A whole column, 0 or 1.
    Half(usize),
    /// Column and row.
    Corner(usize, usize),
    /// In the place of this one.
    Over(u64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Divider {
    Columns,
    /// Of this column.
    Rows(usize),
}

/// Where a session is in the window, in its pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    pub id: u64,
    pub whole: Area,
    pub header: Area,
    pub body: Area,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    columns: [Column; 2],
    middle: f32,
}

impl Layout {
    pub fn pair(left: u64, right: u64) -> Self {
        Self {
            columns: [Column::of(left), Column::of(right)],
            middle: 0.5,
        }
    }

    /// `dropped` beside the only one that is there.
    pub fn beside(there: u64, dropped: u64, column: usize) -> Self {
        if column == 0 {
            Self::pair(dropped, there)
        } else {
            Self::pair(there, dropped)
        }
    }

    pub fn ids(&self) -> Vec<u64> {
        self.columns.iter().flat_map(|column| column.ids.clone()).collect()
    }

    pub fn contains(&self, id: u64) -> bool {
        self.columns.iter().any(|column| column.ids.contains(&id))
    }

    pub fn is_full(&self) -> bool {
        self.ids().len() == MOST
    }

    /// Where there is room. A full one stays as it is.
    pub fn with(&self, id: u64) -> Self {
        let column = usize::from(self.columns[1].ids.len() <= self.columns[0].ids.len());
        if self.is_full() || self.contains(id) {
            return self.clone();
        }
        self.dropped(id, Zone::Corner(column, 1))
    }

    /// `None`: a single one is left.
    pub fn without(&self, id: u64) -> Option<Self> {
        let mut layout = self.clone();
        for column in &mut layout.columns {
            column.ids.retain(|other| *other != id);
        }
        layout.fill_columns().then_some(layout)
    }

    /// An empty column takes one of the other. `false`: there are not two.
    fn fill_columns(&mut self) -> bool {
        let [left, right] = &mut self.columns;
        if left.ids.is_empty() && right.ids.len() == 2 {
            left.ids.push(right.ids.remove(0));
            self.middle = 0.5;
        } else if right.ids.is_empty() && left.ids.len() == 2 {
            right.ids.extend(left.ids.pop());
            self.middle = 0.5;
        }
        self.columns.iter().all(|column| !column.ids.is_empty())
    }

    /// With this session there. It may come from another place of the layout, or push one out of a full one.
    pub fn dropped(&self, id: u64, zone: Zone) -> Self {
        let mut layout = self.clone();
        if let Zone::Over(other) = zone {
            // They change places, when both are there.
            for place in layout.columns.iter_mut().flat_map(|column| &mut column.ids) {
                if *place == other {
                    *place = id;
                } else if *place == id {
                    *place = other;
                }
            }
            return layout;
        }
        for column in &mut layout.columns {
            column.ids.retain(|other| *other != id);
        }
        // Its own column would be left empty, and the other one is full.
        let zone = match zone {
            Zone::Corner(column, _) if layout.columns[1 - column].ids.is_empty() => {
                let other = &mut layout.columns[column];
                if other.ids.len() == 2 {
                    let row = usize::from(matches!(zone, Zone::Corner(_, 1)));
                    let moved = std::mem::replace(&mut other.ids[row], id);
                    layout.columns[1 - column].ids.push(moved);
                    return layout;
                }
                zone
            }
            zone => zone,
        };
        match zone {
            Zone::Half(column) => {
                let pushed = std::mem::replace(&mut layout.columns[column], Column::of(id)).ids;
                let other = &mut layout.columns[1 - column].ids;
                other.extend(pushed);
                other.truncate(2);
            }
            Zone::Corner(column, row) => {
                let ids = &mut layout.columns[column].ids;
                if ids.len() == 2 {
                    ids[row] = id;
                } else {
                    ids.insert(row.min(ids.len()), id);
                }
            }
            Zone::Over(_) => {}
        }
        if layout.fill_columns() { layout } else { self.clone() }
    }

    /// The parts of the window, without what is between them.
    fn cells(&self) -> Vec<(u64, Area)> {
        let mut cells = Vec::with_capacity(MOST);
        for (index, column) in self.columns.iter().enumerate() {
            let (left, width) = [(0., self.middle), (self.middle, 1. - self.middle)][index];
            for (row, id) in column.ids.iter().enumerate() {
                let (top, height) = match (column.ids.len(), row) {
                    (1, _) => (0., 1.),
                    (_, 0) => (0., column.middle),
                    _ => (column.middle, 1. - column.middle),
                };
                cells.push((
                    *id,
                    Area {
                        left,
                        top,
                        width,
                        height,
                    },
                ));
            }
        }
        cells
    }

    /// A corner of the window, an edge, or else the session there.
    pub fn zone_at(&self, at: (f32, f32)) -> Zone {
        const CORNER: f32 = 0.25;
        const SIDE: f32 = 0.12;
        let near = |along: f32, room: f32| match along {
            along if along < room => Some(0),
            along if along > 1. - room => Some(1),
            _ => None,
        };
        if let (Some(column), Some(row)) = (near(at.0, CORNER), near(at.1, CORNER)) {
            return Zone::Corner(column, row);
        }
        if let Some(column) = near(at.0, SIDE) {
            return Zone::Half(column);
        }
        let cells = self.cells();
        let under = cells.iter().find(|(_, area)| area.contains(at));
        Zone::Over(under.unwrap_or(&cells[0]).0)
    }

    /// What a session dropped there would fill.
    pub fn target(&self, id: u64, zone: Zone) -> Area {
        let cells = self.dropped(id, zone).cells();
        let there = cells.iter().find(|(other, _)| *other == id);
        there.unwrap_or(&cells[0]).1
    }

    /// In a window of this size. `scale`: 1 at 100 %.
    pub fn places(&self, (width, height): (f32, f32), scale: f32) -> Vec<Placed> {
        let (gap, frame) = ((GAP * scale).round(), (FRAME * scale).round());
        let header = (HEADER * scale).round();
        // From one side to the other: half a gap inside.
        let along = |start: f32, length: f32, whole: f32| {
            let first = if start <= 0. { 0. } else { start * whole + gap / 2. };
            let end = start + length;
            let last = if end >= 0.9999 { whole } else { end * whole - gap / 2. };
            (first.round(), (last.round() - first.round()).max(1.))
        };
        let cells = self.cells().into_iter();
        cells
            .map(|(id, cell)| {
                let (left, width) = along(cell.left, cell.width, width);
                let (top, height) = along(cell.top, cell.height, height);
                let whole = Area {
                    left,
                    top,
                    width,
                    height,
                };
                Placed {
                    id,
                    whole,
                    header: Area {
                        height: header,
                        ..whole
                    },
                    body: Area {
                        left: left + frame,
                        top: top + header,
                        width: (width - 2. * frame).max(1.),
                        height: (height - header - frame).max(1.),
                    },
                }
            })
            .collect()
    }

    /// In parts of the window: where each is, a line without a width.
    pub fn dividers(&self) -> Vec<(Divider, Area)> {
        let mut dividers = vec![(
            Divider::Columns,
            Area {
                left: self.middle,
                top: 0.,
                width: 0.,
                height: 1.,
            },
        )];
        for (index, column) in self.columns.iter().enumerate() {
            if column.ids.len() == 2 {
                let (left, width) = [(0., self.middle), (self.middle, 1. - self.middle)][index];
                dividers.push((
                    Divider::Rows(index),
                    Area {
                        left,
                        top: column.middle,
                        width,
                        height: 0.,
                    },
                ));
            }
        }
        dividers
    }

    /// The mouse holds it there. `None`: back to the middle.
    pub fn move_divider(&mut self, divider: Divider, to: Option<(f32, f32)>) {
        let part = |to: f32| to.clamp(LEAST, 1. - LEAST);
        match divider {
            Divider::Columns => self.middle = to.map_or(0.5, |(x, _)| part(x)),
            Divider::Rows(column) => self.columns[column].middle = to.map_or(0.5, |(_, y)| part(y)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn columns(layout: &Layout) -> [Vec<u64>; 2] {
        layout.columns.clone().map(|column| column.ids)
    }

    #[test]
    fn a_corner_makes_room_and_a_side_takes_a_column() {
        let pair = Layout::pair(1, 2);
        assert_eq!(columns(&pair.dropped(3, Zone::Corner(1, 1))), [vec![1], vec![2, 3]]);
        assert_eq!(columns(&pair.dropped(3, Zone::Corner(0, 0))), [vec![3, 1], vec![2]]);
        assert_eq!(columns(&pair.dropped(3, Zone::Half(0))), [vec![3], vec![2, 1]]);
        assert_eq!(columns(&pair.dropped(3, Zone::Over(1))), [vec![3], vec![2]]);
        let four = pair.with(3).with(4);
        assert_eq!(columns(&four), [vec![1, 4], vec![2, 3]]);
        assert!(four.is_full());
        assert_eq!(four.with(5), four);
        // One goes back to the dock.
        assert_eq!(columns(&four.dropped(5, Zone::Corner(1, 0))), [vec![1, 4], vec![5, 3]]);
        assert_eq!(columns(&four.dropped(5, Zone::Half(1))), [vec![1, 4], vec![5]]);
    }

    #[test]
    fn one_that_is_there_moves_and_nothing_is_lost() {
        let three = Layout::pair(1, 2).with(3);
        assert_eq!(columns(&three.dropped(1, Zone::Over(3))), [vec![3], vec![2, 1]]);
        assert_eq!(columns(&three.dropped(3, Zone::Half(0))), [vec![3], vec![2, 1]]);
        // The column it leaves is not left empty.
        assert_eq!(columns(&three.dropped(1, Zone::Corner(1, 0))).concat().len(), 3);
        let pair = Layout::pair(1, 2);
        assert_eq!(columns(&pair.dropped(1, Zone::Corner(1, 1))), [vec![2], vec![1]]);
        assert_eq!(columns(&pair.dropped(1, Zone::Half(0))), [vec![1], vec![2]]);
        for id in 1..=3 {
            for zone in [
                Zone::Half(0),
                Zone::Half(1),
                Zone::Corner(0, 1),
                Zone::Corner(1, 0),
                Zone::Over(2),
            ] {
                let mut ids = three.dropped(id, zone).ids();
                ids.sort_unstable();
                assert_eq!(ids, [1, 2, 3], "{id} {zone:?}");
            }
        }
    }

    #[test]
    fn without_one_the_others_take_its_place() {
        let three = Layout::pair(1, 2).with(3);
        assert_eq!(columns(&three.without(1).unwrap()), [vec![2], vec![3]]);
        assert_eq!(columns(&three.without(2).unwrap()), [vec![1], vec![3]]);
        assert_eq!(Layout::pair(1, 2).without(2), None);
    }

    #[test]
    fn corners_sides_and_the_middle_are_told_apart() {
        let pair = Layout::pair(1, 2);
        assert_eq!(pair.zone_at((0.05, 0.05)), Zone::Corner(0, 0));
        assert_eq!(pair.zone_at((0.95, 0.9)), Zone::Corner(1, 1));
        assert_eq!(pair.zone_at((0.05, 0.5)), Zone::Half(0));
        assert_eq!(pair.zone_at((0.3, 0.5)), Zone::Over(1));
        assert_eq!(pair.zone_at((0.7, 0.1)), Zone::Over(2));
        let corner = pair.target(3, Zone::Corner(1, 1));
        assert_eq!((corner.left, corner.top, corner.height), (0.5, 0.5, 0.5));
    }

    #[test]
    fn they_fill_the_window_and_never_overlap() {
        let mut four = Layout::pair(1, 2).with(3).with(4);
        four.move_divider(Divider::Columns, Some((0.01, 0.)));
        four.move_divider(Divider::Rows(1), Some((0., 0.7)));
        for scale in [1., 1.5] {
            let places = four.places((1601., 903.), scale);
            assert_eq!(places.len(), 4);
            for (index, one) in places.iter().enumerate() {
                assert!(one.body.width >= 100. && one.body.height >= 100.);
                assert!(one.body.left + one.body.width <= 1601. && one.body.top + one.body.height <= 903.);
                for other in &places[index + 1..] {
                    let (a, b) = (one.body, other.header);
                    let apart = a.left + a.width <= b.left
                        || b.left + b.width <= a.left
                        || a.top + a.height <= b.top
                        || b.top + b.height + other.body.height <= a.top;
                    assert!(apart, "{one:?} {other:?}");
                }
            }
        }
        assert_eq!(four.middle, LEAST);
        four.move_divider(Divider::Columns, None);
        assert_eq!(four.middle, 0.5);
        assert_eq!(four.dividers().len(), 3);
    }
}
