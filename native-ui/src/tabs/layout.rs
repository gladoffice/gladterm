//! Window coordinates in logical pixels. A leaf is a session, never a vector
//! index: detaching a different tab must not retarget a split or a drag.
use gpui::{Pixels, Point, Size, div, prelude::*, px};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

pub const GAP: f32 = 6.;
pub const STRIP: f32 = 34.;

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub enum Axis {
    Across,
    Down,
}

impl Axis {
    pub fn minimum(self) -> f32 {
        match self {
            Self::Across => 170.,
            Self::Down => 106.,
        }
    }
}

#[derive(Default, Debug, PartialEq, Clone, Copy)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn from_window(s: Size<Pixels>) -> Self {
        Self {
            x: 0.,
            y: crate::BAR,
            w: s.width.into(),
            h: (f32::from(s.height) - crate::BAR).max(0.),
        }
    }
    pub fn element(self) -> gpui::Div {
        div()
            .absolute()
            .left(px(self.x))
            .top(px(self.y))
            .w(px(self.w))
            .h(px(self.h))
            .overflow_hidden()
    }
    pub fn contains(self, p: Point<Pixels>) -> bool {
        let (x, y) = (f32::from(p.x), f32::from(p.y));
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
    pub fn length(self, axis: Axis) -> f32 {
        if axis == Axis::Across { self.w } else { self.h }
    }
    pub fn cut(self, axis: Axis, length: f32) -> [Self; 3] {
        let gap = GAP.min(self.length(axis));
        let space = self.length(axis) - gap;
        let a = length.clamp(0., space);
        let b = space - a;
        match axis {
            Axis::Across => [
                Self { w: a, ..self },
                Self {
                    x: self.x + a,
                    w: gap,
                    ..self
                },
                Self {
                    x: self.x + a + gap,
                    w: b,
                    ..self
                },
            ],
            Axis::Down => [
                Self { h: a, ..self },
                Self {
                    y: self.y + a,
                    h: gap,
                    ..self
                },
                Self {
                    y: self.y + a + gap,
                    h: b,
                    ..self
                },
            ],
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Group {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub selected: u64,
    pub tree: Tile,
}

impl Group {
    pub fn new(id: u64) -> Self {
        Self {
            selected: id,
            name: None,
            tree: Tile::Pane(id),
        }
    }
    pub fn retain(self, ids: &mut HashSet<u64>) -> Option<Self> {
        let tree = self.tree.retain(ids)?;
        let selected = if tree.contains(self.selected) {
            self.selected
        } else {
            tree.first()
        };
        Some(Self {
            name: self.name,
            selected,
            tree,
        })
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Tile {
    Pane(u64),
    Split {
        axis: Axis,
        fraction: f32,
        panes: Box<[Tile; 2]>,
    },
}

#[derive(Clone, Copy, Debug)]
pub struct Divider {
    pub axis: Axis,
    pub second: u64,
    pub parent: Rect,
    pub bar: Rect,
}

impl Tile {
    pub fn for_each_pane(&self, visit: &mut impl FnMut(u64)) {
        match self {
            Self::Pane(id) => visit(*id),
            Self::Split { panes, .. } => {
                for child in panes.iter() {
                    child.for_each_pane(visit);
                }
            }
        }
    }

    pub fn first(&self) -> u64 {
        match self {
            Self::Pane(id) => *id,
            Self::Split { panes, .. } => panes[0].first(),
        }
    }
    pub fn contains(&self, id: u64) -> bool {
        match self {
            Self::Pane(i) => *i == id,
            Self::Split { panes, .. } => panes.iter().any(|t| t.contains(id)),
        }
    }
    pub fn split(&mut self, old: u64, new: u64, axis: Axis, before: bool) {
        match self {
            Self::Pane(id) if *id == old => {
                *self = Self::Split {
                    axis,
                    fraction: 0.5,
                    panes: Box::new(if before { [new, old] } else { [old, new] }.map(Self::Pane)),
                }
            }
            Self::Split { panes, .. } => {
                for pane in panes.iter_mut() {
                    pane.split(old, new, axis, before)
                }
            }
            _ => {}
        }
    }
    // A missing session collapses just its branch, including during restore.
    pub fn retain(self, ids: &mut HashSet<u64>) -> Option<Self> {
        match self {
            Self::Pane(id) => ids.remove(&id).then_some(Self::Pane(id)),
            Self::Split {
                axis,
                fraction,
                panes,
            } => {
                let [a, b] = *panes;
                match (a.retain(ids), b.retain(ids)) {
                    (Some(a), Some(b)) => Some(Self::Split {
                        axis,
                        fraction: fraction.clamp(0.05, 0.95),
                        panes: Box::new([a, b]),
                    }),
                    (a, b) => a.or(b),
                }
            }
        }
    }
    pub fn drag(&mut self, second: u64, frac: f32) {
        if let Self::Split {
            fraction, panes, ..
        } = self
        {
            if panes[1].first() == second {
                *fraction = frac.clamp(0.05, 0.95)
            } else {
                for p in panes.iter_mut() {
                    p.drag(second, frac)
                }
            }
        }
    }
    pub fn arrange(&self, r: Rect, leaves: &mut Vec<(u64, Rect)>, bars: &mut Vec<Divider>) {
        match self {
            Self::Pane(id) => leaves.push((*id, r)),
            Self::Split {
                axis,
                fraction,
                panes,
            } => {
                let span = (r.length(*axis) - GAP).max(0.);
                let min = axis.minimum().min(span / 2.);
                let [a, bar, b] = r.cut(*axis, (span * fraction).round().clamp(min, span - min));
                bars.push(Divider {
                    axis: *axis,
                    second: panes[1].first(),
                    parent: r,
                    bar,
                });
                panes[0].arrange(a, leaves, bars);
                panes[1].arrange(b, leaves, bars);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nested_resize_and_lost_session_preserve_the_other_branch() {
        let mut g = Group::new(1);
        g.tree.split(1, 2, Axis::Across, false);
        g.tree.split(1, 3, Axis::Down, false);
        g.tree.drag(2, 0.6);
        let r = Rect {
            x: 0.,
            y: 52.,
            w: 1006.,
            h: 606.,
        };
        let (mut leaves, mut bars) = (vec![], vec![]);
        g.tree.arrange(r, &mut leaves, &mut bars);
        assert_eq!(
            leaves[1],
            (
                3,
                Rect {
                    x: 0.,
                    y: 358.,
                    w: 600.,
                    h: 300.
                }
            )
        );
        assert_eq!(leaves[2].1.x, 606.);
        let g = g.retain(&mut HashSet::from([3, 2])).unwrap();
        assert_eq!(g.selected, 3);
        assert!(g.tree.contains(2));
        let g = g.retain(&mut HashSet::from([2])).unwrap();
        assert!(matches!(g.tree, Tile::Pane(2)));
    }
}
