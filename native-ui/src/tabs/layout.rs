//! Window coordinates in logical pixels. Leaves store stable window keys for
//! sessions and tools so removing a tab cannot retarget a split or a drag.
use gladterm_control::commands::tab::TabColor;
use gpui::{Pixels, Point, Size, div, prelude::*, px};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

pub const GAP: f32 = 6.;
pub const STRIP: f32 = 34.;
/// A tool that does not exist yet, to try a division. It has a header.
pub const NEW_TOOL: u64 = u64::MAX - 1;
/// No side of a divider gets a smaller share.
pub const LEAST: f32 = 0.05;

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub enum Axis {
    Across,
    Down,
}

impl Axis {
    /// How long either side of a divider can be if both share `span`.
    pub fn limits(self, span: f32) -> (f32, f32) {
        // Nested divisions can leave less than the width of a divider.
        let span = span.max(0.);
        let low = self.minimum().min(span / 2.).max(span * LEAST);
        (low, span - low)
    }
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
    #[serde(
        default,
        deserialize_with = "known_color",
        skip_serializing_if = "TabColor::is_none"
    )]
    pub color: TabColor,
    pub selected: u64,
    pub tree: Tile,
}

/// A color of a later version must not cost the whole layout.
fn known_color<'de, D: serde::Deserializer<'de>>(input: D) -> Result<TabColor, D::Error> {
    let name = serde_json::Value::deserialize(input)?;
    Ok(TabColor::deserialize(name).unwrap_or_default())
}

impl Group {
    pub fn new(id: u64) -> Self {
        Self {
            selected: id,
            name: None,
            color: TabColor::None,
            tree: Tile::Pane(id),
        }
    }
    pub fn retain(self, ids: &mut HashSet<u64>) -> Option<Self> {
        // Keep focus in the same pane when its active tab disappears.
        let sibling = self
            .tree
            .members(self.selected)
            .iter()
            .copied()
            .find(|id| ids.contains(id));
        let mut tree = self.tree.retain(ids)?;
        let selected = if tree.contains(self.selected) {
            self.selected
        } else {
            sibling.unwrap_or_else(|| tree.first())
        };
        tree.activate(selected);
        Some(Self {
            name: self.name,
            color: self.color,
            selected,
            tree,
        })
    }

    pub fn remap(&mut self, ids: &HashMap<u64, u64>) {
        self.selected = ids[&self.selected];
        self.tree.remap(ids);
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Tile {
    Pane(u64),
    Stack {
        tabs: Vec<u64>,
        selected: u64,
    },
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
            Self::Stack { tabs, .. } => tabs.iter().copied().for_each(visit),
            Self::Split { panes, .. } => {
                for child in panes.iter() {
                    child.for_each_pane(visit);
                }
            }
        }
    }

    pub fn first(&self) -> u64 {
        match self {
            Self::Pane(id) | Self::Stack { selected: id, .. } => *id,
            Self::Split { panes, .. } => panes[0].first(),
        }
    }
    pub fn visible(&self, id: u64) -> bool {
        match self {
            Self::Pane(key) | Self::Stack { selected: key, .. } => *key == id,
            Self::Split { panes, .. } => panes.iter().any(|p| p.visible(id)),
        }
    }
    pub fn contains(&self, id: u64) -> bool {
        !self.members(id).is_empty()
    }
    pub fn members(&self, id: u64) -> &[u64] {
        match self {
            Self::Pane(key) if *key == id => std::slice::from_ref(key),
            Self::Stack { tabs, .. } if tabs.contains(&id) => tabs,
            Self::Split { panes, .. } => panes
                .iter()
                .map(|p| p.members(id))
                .find(|tabs| !tabs.is_empty())
                .unwrap_or_default(),
            _ => &[],
        }
    }
    fn leaf_mut(&mut self, id: u64) -> Option<&mut Self> {
        match self {
            Self::Split { panes, .. } => panes.iter_mut().find_map(|p| p.leaf_mut(id)),
            _ => self.contains(id).then_some(self),
        }
    }
    pub fn activate(&mut self, id: u64) {
        if let Some(Self::Stack { selected, .. }) = self.leaf_mut(id) {
            *selected = id;
        }
    }
    pub fn stack(&mut self, target: u64, new: u64) {
        match self.leaf_mut(target) {
            Some(leaf @ Self::Pane(_)) => {
                *leaf = Self::Stack {
                    tabs: vec![target, new],
                    selected: new,
                }
            }
            Some(Self::Stack { tabs, selected }) => {
                tabs.push(new);
                *selected = new;
            }
            _ => {}
        }
    }
    pub fn split(&mut self, old: u64, new: u64, axis: Axis, before: bool) {
        self.split_with(old, Self::Pane(new), axis, before);
    }
    pub fn split_with(&mut self, old: u64, new: Tile, axis: Axis, before: bool) {
        if let Some(leaf) = self.leaf_mut(old) {
            let old = std::mem::replace(leaf, Self::Pane(0));
            *leaf = old.beside(new, axis, before);
        }
    }
    /// Put a pane beside everything else.
    pub fn split_root(&mut self, new: u64, axis: Axis, before: bool) {
        let old = std::mem::replace(self, Self::Pane(0));
        *self = old.beside(Self::Pane(new), axis, before);
    }
    /// Move the first divider.
    pub fn divide(&mut self, share: f32) {
        if let Self::Split { fraction, .. } = self {
            *fraction = share;
        }
    }
    fn beside(self, new: Tile, axis: Axis, before: bool) -> Self {
        Self::Split {
            axis,
            fraction: 0.5,
            panes: Box::new(if before { [new, self] } else { [self, new] }),
        }
    }
    /// Move a tab within its stack. A position after the end means the end.
    pub fn reorder(&mut self, id: u64, position: usize) {
        if let Some(Self::Stack { tabs, .. }) = self.leaf_mut(id) {
            tabs.retain(|tab| *tab != id);
            tabs.insert(position.min(tabs.len()), id);
        }
    }
    /// Put `id` where it was in `old`, next to the panes that are still here.
    /// Returns false if there are none.
    pub fn put_back(&mut self, id: u64, old: &Self) -> bool {
        match old {
            Self::Pane(_) => false,
            Self::Stack { tabs, .. } => {
                let mut left = tabs.split(|tab| *tab == id);
                let (before, after) = (left.next().unwrap(), left.next().unwrap_or_default());
                let mut near = before.iter().rev().chain(after).copied();
                let Some(near) = near.find(|tab| self.contains(*tab)) else {
                    return false;
                };
                let at = self.members(near).iter().position(|tab| *tab == near);
                let at = at.unwrap() + usize::from(before.contains(&near));
                self.stack(near, id);
                self.reorder(id, at);
                true
            }
            Self::Split {
                axis,
                fraction,
                panes,
            } => {
                let second = usize::from(panes[1].contains(id));
                if self.put_back(id, &panes[second]) {
                    return true;
                }
                let mut near = Vec::new();
                panes[1 - second].for_each_pane(&mut |key| near.push(key));
                near.retain(|key| self.contains(*key));
                if near.is_empty() {
                    return false;
                }
                let part = self.part_with(&near);
                part.split_root(id, *axis, second == 0);
                part.divide(*fraction);
                true
            }
        }
    }
    /// The smallest part that holds all these panes.
    fn part_with(&mut self, ids: &[u64]) -> &mut Self {
        let inner = match self {
            Self::Split { panes, .. } => panes
                .iter()
                .position(|part| ids.iter().all(|id| part.contains(*id))),
            _ => None,
        };
        match (self, inner) {
            (Self::Split { panes, .. }, Some(i)) => panes[i].part_with(ids),
            (part, _) => part,
        }
    }
    /// Give the stack of `id` a share of the closest split. Returns false
    /// without a split.
    pub fn share(&mut self, id: u64, share: f32) -> bool {
        let Self::Split {
            fraction, panes, ..
        } = self
        else {
            return false;
        };
        let second = panes[1].contains(id);
        if !panes[usize::from(second)].share(id, share) {
            let first = if second { 1. - share } else { share };
            *fraction = first.clamp(LEAST, 1. - LEAST);
        }
        true
    }
    /// Exchange two panes. Either can be missing here.
    pub fn swap(&mut self, a: u64, b: u64) {
        let change = |id: &mut u64| {
            if *id == a {
                *id = b
            } else if *id == b {
                *id = a
            }
        };
        match self {
            Self::Pane(id) => change(id),
            Self::Stack { tabs, selected } => {
                tabs.iter_mut().for_each(change);
                change(selected);
            }
            Self::Split { panes, .. } => panes.iter_mut().for_each(|p| p.swap(a, b)),
        }
    }
    /// Returns false when removing the last tab. Discard the empty tree.
    #[must_use]
    pub fn remove(&mut self, id: u64) -> bool {
        let tree = std::mem::replace(self, Self::Pane(id));
        let Some(tree) = tree.prune(&mut |key| key != id) else {
            return false;
        };
        *self = tree;
        true
    }
    pub fn remap(&mut self, ids: &HashMap<u64, u64>) {
        match self {
            Self::Pane(id) => *id = ids[id],
            Self::Stack { tabs, selected } => {
                for id in tabs {
                    *id = ids[id];
                }
                *selected = ids[selected];
            }
            Self::Split { panes, .. } => panes.iter_mut().for_each(|child| child.remap(ids)),
        }
    }

    /// Whether some panes stand side by side, or one above the other.
    pub fn splits(&self, along: Axis) -> bool {
        match self {
            Self::Split { axis, panes, .. } => {
                *axis == along || panes.iter().any(|pane| pane.splits(along))
            }
            _ => false,
        }
    }
    pub fn retain(self, ids: &mut HashSet<u64>) -> Option<Self> {
        self.prune(&mut |id| ids.remove(&id))
    }
    fn prune(self, keep: &mut impl FnMut(u64) -> bool) -> Option<Self> {
        match self {
            Self::Pane(id) => keep(id).then_some(Self::Pane(id)),
            Self::Stack { mut tabs, selected } => {
                tabs.retain(|id| keep(*id));
                let first = *tabs.first()?;
                if tabs.len() == 1 {
                    return Some(Self::Pane(first));
                }
                let selected = if tabs.contains(&selected) {
                    selected
                } else {
                    first
                };
                Some(Self::Stack { tabs, selected })
            }
            Self::Split {
                axis,
                fraction,
                panes,
            } => {
                let [a, b] = *panes;
                match (a.prune(keep), b.prune(keep)) {
                    (Some(a), Some(b)) => Some(Self::Split {
                        axis,
                        fraction: fraction.clamp(LEAST, 1. - LEAST),
                        panes: Box::new([a, b]),
                    }),
                    (a, b) => a.or(b),
                }
            }
        }
    }
    pub fn drag(&mut self, second: u64, frac: f32) -> bool {
        let Self::Split {
            fraction, panes, ..
        } = self
        else {
            return false;
        };
        if panes[1].first() == second {
            *fraction = frac.clamp(LEAST, 1. - LEAST);
            return true;
        }
        panes.iter_mut().any(|pane| pane.drag(second, frac))
    }
    pub fn arrange(&self, r: Rect, leaves: &mut Vec<(u64, Rect)>, bars: &mut Vec<Divider>) {
        match self {
            Self::Pane(id) | Self::Stack { selected: id, .. } => leaves.push((*id, r)),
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
    fn a_divider_reaches_exactly_its_limits() {
        for width in [300., 1000., 5000.] {
            let (low, high) = Axis::Across.limits(width - GAP);
            for (wanted, reached) in [(0., low), (low, low), (high, high), (width, high)] {
                let mut tree = Tile::Pane(1);
                tree.split(1, 2, Axis::Across, false);
                tree.drag(2, wanted / (width - GAP));
                let area = Rect {
                    w: width,
                    h: 600.,
                    ..Rect::default()
                };
                let mut panes = Vec::new();
                tree.arrange(area, &mut panes, &mut Vec::new());
                assert!((panes[0].1.w - reached).abs() <= 1., "{width} {wanted}");
            }
        }
    }

    fn visible(tree: &Tile) -> Vec<u64> {
        let mut leaves = Vec::new();
        let area = Rect {
            w: 800.,
            h: 600.,
            ..Rect::default()
        };
        tree.arrange(area, &mut leaves, &mut Vec::new());
        leaves.into_iter().map(|(id, _)| id).collect()
    }

    #[test]
    fn an_unknown_color_keeps_the_tab() {
        let mut saved = serde_json::to_value(Group::new(3)).unwrap();
        for (color, known) in [("blue", TabColor::Blue), ("teal", TabColor::None)] {
            saved["color"] = color.into();
            let group: Group = serde_json::from_value(saved.clone()).unwrap();
            assert_eq!((group.selected, group.color), (3, known));
        }
    }

    #[test]
    fn splitting_a_stack_keeps_hidden_tabs_in_their_pane() {
        let mut tree = Tile::Pane(1);
        tree.stack(1, 2);
        tree.stack(2, 3);
        tree.split(3, 4, Axis::Across, true);
        assert_eq!(visible(&tree), [4, 3]);
        assert!(tree.contains(2));
        assert_eq!(tree.members(1), [1, 2, 3]);
        assert_eq!(tree.members(4), [4]);
        let mut all = Vec::new();
        tree.for_each_pane(&mut |id| all.push(id));
        assert_eq!(all, [4, 1, 2, 3]);
        tree.activate(2);
        assert_eq!(visible(&tree), [4, 2]);
    }

    #[test]
    fn moving_tabs_between_panes_collapses_the_empty_split() {
        let mut tree = Tile::Pane(1);
        tree.stack(1, 2);
        tree.split(2, 3, Axis::Down, false);
        assert!(tree.remove(2));
        tree.stack(3, 2);
        assert_eq!(visible(&tree), [1, 2]);
        assert!(tree.remove(1));
        tree.stack(2, 1);
        assert_eq!(visible(&tree), [1]);
        assert_eq!(tree.members(1), [3, 2, 1]);
        assert!(tree.remove(2));
        assert!(tree.members(2).is_empty());
        assert_eq!(visible(&tree), [1]);
        assert!(tree.remove(1));
        assert!(matches!(tree, Tile::Pane(3)));
        assert!(!tree.remove(3));
    }

    #[test]
    fn a_tab_moves_in_its_stack_and_a_stack_gets_a_share_of_its_split() {
        let mut tree = Tile::Pane(1);
        assert!(!tree.share(1, 0.3));
        tree.stack(1, 2);
        tree.stack(2, 3);
        tree.split(3, 4, Axis::Across, false);
        tree.split(4, 5, Axis::Down, false);
        tree.reorder(3, 0);
        assert_eq!(tree.members(1), [3, 1, 2]);
        tree.reorder(3, 9);
        assert_eq!(tree.members(1), [1, 2, 3]);
        assert_eq!(visible(&tree), [3, 4, 5]);
        assert!(tree.share(5, 0.3) && tree.share(2, 0.2));
        let Tile::Split {
            fraction, panes, ..
        } = &tree
        else {
            panic!()
        };
        assert_eq!(*fraction, 0.2);
        assert!(matches!(panes[1], Tile::Split { fraction, .. } if fraction == 0.7));
    }

    #[test]
    fn restoring_stacks_remaps_hidden_tabs_and_preserves_focus_after_close() {
        let mut g = Group::new(1);
        g.tree.stack(1, 2);
        g.tree.split(2, 3, Axis::Across, false);
        g.tree.stack(3, 4);
        g.tree.stack(4, 5);
        g.selected = 5;
        g.color = TabColor::Green;

        let file = tempfile::NamedTempFile::new().unwrap();
        serde_json::to_writer(file.as_file(), &g).unwrap();
        let mut g: Group = serde_json::from_reader(file.reopen().unwrap()).unwrap();
        g.remap(&HashMap::from([
            (1, 11),
            (2, 12),
            (3, 13),
            (4, 14),
            (5, 15),
        ]));
        assert_eq!(g.selected, 15);
        assert_eq!(visible(&g.tree), [12, 15]);
        assert_eq!(g.tree.members(11), [11, 12]);
        let g = g.retain(&mut HashSet::from([11, 12, 13, 14])).unwrap();
        assert_eq!((g.selected, g.color), (13, TabColor::Green));
        assert_eq!(visible(&g.tree), [12, 13]);
        assert_eq!(g.tree.members(13), [13, 14]);
        let g = g.retain(&mut HashSet::from([11])).unwrap();
        assert_eq!(g.selected, 11);
        assert!(matches!(g.tree, Tile::Pane(11)));
    }

    #[test]
    fn a_split_of_the_root_spans_the_whole_tab() {
        let r = Rect {
            w: 606.,
            h: 606.,
            ..Rect::default()
        };
        for (axis, before) in [
            (Axis::Down, false),
            (Axis::Down, true),
            (Axis::Across, false),
            (Axis::Across, true),
        ] {
            let mut tree = Tile::Pane(1);
            tree.split(1, 2, Axis::Across, false);
            tree.split(2, 3, Axis::Down, false);
            let old = serde_json::to_value(&tree).unwrap();
            tree.split_root(4, axis, before);
            // The saved form and the divider belong to the new pane.
            let saved = serde_json::to_value(&tree).unwrap();
            let mut tree: Tile = serde_json::from_value(saved).unwrap();
            let (mut leaves, mut bars) = (vec![], vec![]);
            tree.arrange(r, &mut leaves, &mut bars);
            let area = leaves.iter().find(|(id, _)| *id == 4).unwrap().1;
            let other = if axis == Axis::Down {
                Axis::Across
            } else {
                Axis::Down
            };
            assert_eq!(
                (area.length(axis), area.length(other)),
                (300., r.length(other))
            );
            tree.drag(bars[0].second, 0.25);
            assert!(tree.remove(4));
            assert_eq!(serde_json::to_value(&tree).unwrap(), old);
        }
    }

    #[test]
    fn a_closed_pane_returns_to_its_stack_or_split() {
        let shape = |tree: &Tile| serde_json::to_value(tree).unwrap();
        let mut old = Tile::Pane(1);
        old.stack(1, 2);
        old.stack(2, 3);
        old.split(3, 4, Axis::Across, false);
        old.split(4, 5, Axis::Down, true);
        old.divide(0.3);
        for id in 1..=5 {
            let mut now = old.clone();
            assert!(now.remove(id));
            assert!(now.put_back(id, &old));
            now.activate(3);
            assert_eq!(shape(&now), shape(&old), "{id}");
        }
        // Both panes of a side closed. The first returns beside the rest.
        let mut now = old.clone();
        assert!(now.remove(4) && now.remove(5));
        assert!(now.put_back(5, &old) && now.put_back(4, &old));
        assert_eq!(shape(&now), shape(&old));
        // Others came since. The place next to the old neighbors still exists.
        let mut now = old.clone();
        assert!(now.remove(2));
        now.reorder(3, 0);
        now.split(5, 6, Axis::Across, false);
        assert!(now.put_back(2, &old));
        assert_eq!(now.members(2), [3, 1, 2]);
        assert!(!Tile::Pane(9).put_back(2, &old));
    }

    #[test]
    fn closing_a_split_ends_its_divider_drag() {
        let mut tree = Tile::Pane(0);
        tree.split(0, 1, Axis::Across, false);
        assert!(tree.drag(1, 0.6));
        assert!(tree.remove(0));
        assert!(!tree.drag(1, 0.4));
        assert_eq!(visible(&tree), [1]);
    }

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
