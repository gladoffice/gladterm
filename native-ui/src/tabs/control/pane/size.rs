//! Exact sizes in cells or percent, for visible and hidden tabs.
use crate::{
    BAR,
    grid::Metrics,
    tabs::{
        Tabs,
        layout::{Axis, Divider, GAP, Rect, STRIP, Tile},
    },
};
use anyhow::{Result, anyhow, bail, ensure};
use gladterm_control::commands::pane::Size;
use gpui::{App, px, size};

/// A pane that does not exist yet, to try a division.
pub(in crate::tabs::control) const NEW: u64 = u64::MAX;

type Divided = (Vec<(u64, Rect)>, Vec<Divider>);

fn inside(outer: Rect, inner: Rect) -> bool {
    let (x, y) = (inner.x + inner.w / 2., inner.y + inner.h / 2.);
    x >= outer.x && x < outer.x + outer.w && y >= outer.y && y < outer.y + outer.h
}

/// The divider that limits a visible pane, along one axis or any.
pub(super) fn divider((panes, bars): Divided, pane: u64, axis: Option<Axis>) -> Option<Divider> {
    let area = panes.iter().find(|(key, _)| *key == pane)?.1;
    // A division comes before those inside of it.
    bars.into_iter()
        .rev()
        .find(|bar| axis.is_none_or(|axis| bar.axis == axis) && inside(bar.parent, area))
}

fn start(area: Rect, axis: Axis) -> f32 {
    if axis == Axis::Across { area.x } else { area.y }
}

/// The size of the text in a pane and the plugins below it.
#[derive(Clone, Copy)]
pub(super) struct Text {
    metrics: Metrics,
    plugins: Plugins,
}

/// The plugins that a pane shows now.
#[derive(Clone, Copy, Default)]
struct Plugins {
    height: f32,
    /// A smaller pane does not show them.
    room: f32,
}

impl Plugins {
    /// Their height in a pane that is this high without its header.
    fn within(self, pane: f32) -> f32 {
        if pane >= self.room { self.height } else { 0. }
    }
}

/// Where the divider of a pane can stand, as lengths of this pane.
struct Reach {
    divider: u64,
    /// The pane is on the second side.
    second: bool,
    span: f32,
    low: f32,
    high: f32,
}

impl Reach {
    fn new(bar: &Divider, area: Rect) -> Self {
        let span = bar.parent.length(bar.axis) - GAP;
        let (low, high) = bar.axis.limits(span);
        Self {
            divider: bar.second,
            second: start(area, bar.axis) > start(bar.bar, bar.axis),
            span,
            low,
            high,
        }
    }

    fn set(&self, tree: &mut Tile, length: f32) {
        let length = length.clamp(self.low, self.high);
        let first = if self.second {
            self.span - length
        } else {
            length
        };
        tree.drag(self.divider, first / self.span.max(1.));
    }

    /// Refuse a length that the divider cannot give, in percent of `whole`.
    fn check(&self, length: f32, whole: f32) -> Result<()> {
        ensure!(
            (self.low - 1. ..=self.high + 1.).contains(&length),
            "This pane can have {:.0}% to {:.0}% here.",
            (self.low / whole * 100.).ceil(),
            (self.high / whole * 100.).floor()
        );
        Ok(())
    }
}

impl Tabs {
    /// What decides how many cells fit into a pane.
    pub(super) fn text(&self, pane: u64, cx: &App) -> Text {
        self.terminal_in(pane).map_or_else(
            || Text {
                metrics: Metrics::configured(cx, None),
                plugins: Plugins::default(),
            },
            |page| Text {
                metrics: page.read(cx).grid.metrics,
                plugins: Plugins {
                    height: page.read(cx).plugin_strip_height,
                    room: crate::strip_room(cx.global()),
                },
            },
        )
    }

    /// The pane of the same stack that is visible, and its area.
    pub(super) fn shown(&self, tree: &Tile, pane: u64) -> Option<(u64, Rect, bool)> {
        let (panes, _) = self.divide(tree);
        let members = tree.members(pane);
        let (key, area) = *panes.iter().find(|(key, _)| members.contains(key))?;
        Some((key, area, self.strip_in(tree, &panes, key)))
    }

    /// Columns and lines of a pane in a division.
    pub(super) fn cells(&self, tree: &Tile, pane: u64, cx: &App) -> Option<(usize, usize)> {
        self.cells_with(self.text(pane, cx), tree, pane, cx)
    }

    fn cells_with(&self, text: Text, tree: &Tile, pane: u64, cx: &App) -> Option<(usize, usize)> {
        let (_, area, strip) = self.shown(tree, pane)?;
        let height = area.h - if strip { STRIP } else { 0. };
        let height = height - text.plugins.within(height);
        let area = size(px(area.w), px(height.max(0.) + BAR));
        Some(text.metrics.dimensions(area, cx))
    }

    /// Give a pane a size along one axis by moving its nearest divider. Percent
    /// refer to `whole`, or for a new pane to the one that was divided.
    pub(super) fn fit(
        &self,
        tree: &mut Tile,
        pane: u64,
        (axis, size): (Axis, Size),
        whole: Option<f32>,
        text: Text,
        cx: &App,
    ) -> Result<()> {
        let (shown, area, strip) = self.shown(tree, pane).ok_or_else(super::closed)?;
        let along = |(cols, rows): (usize, usize)| if axis == Axis::Across { cols } else { rows };
        let name = if axis == Axis::Across {
            "columns"
        } else {
            "lines"
        };
        let Some(bar) = divider(self.divide(tree), shown, Some(axis)) else {
            ensure!(whole.is_some(), super::closed());
            bail!(
                "The pane already fills the {} of its tab.",
                if axis == Axis::Across {
                    "width"
                } else {
                    "height"
                }
            );
        };
        let whole = whole.unwrap_or(bar.parent.length(axis));
        let cells = |tree: &Tile| {
            let cells = self.cells_with(text, tree, pane, cx);
            cells.map_or(0, along)
        };
        let wanted = match size {
            Size::Cells(n) => Some(n as usize),
            Size::MoreCells(n) => Some(
                cells(tree)
                    .checked_add_signed(n as isize)
                    .filter(|n| *n > 0)
                    .ok_or_else(|| anyhow!("The pane has only {} {name}.", cells(tree)))?,
            ),
            Size::Percent(_) | Size::MorePercent(_) => None,
        };
        let length = match size {
            Size::Percent(n) => whole * n / 100.,
            Size::MorePercent(n) => area.length(axis) + whole * n / 100.,
            _ => {
                let n = wanted.unwrap() as f32;
                let (width, height) = text.metrics.room(n, n, cx);
                if axis == Axis::Across {
                    width
                } else {
                    let plugins = text.plugins.within(height + text.plugins.height);
                    height + plugins + if strip { STRIP } else { 0. }
                }
            }
        };
        let reach = Reach::new(&bar, area);
        let mut next = tree.clone();
        reach.set(&mut next, length);
        let Some(wanted) = wanted else {
            reach.check(length, whole)?;
            *tree = next;
            return Ok(());
        };
        if cells(&next) != wanted {
            let limit = |length| {
                let mut tree = tree.clone();
                reach.set(&mut tree, length);
                cells(&tree)
            };
            bail!(
                "This pane can have {} to {} {name} here.",
                limit(reach.low),
                limit(reach.high)
            );
        }
        *tree = next;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_nearest_divider_along_an_axis_belongs_to_the_pane() {
        let mut tree = Tile::Pane(1);
        tree.split(1, 2, Axis::Across, false);
        tree.split(2, 3, Axis::Down, false);
        tree.split(3, 4, Axis::Across, false);
        let area = Rect {
            w: 1000.,
            h: 800.,
            ..Rect::default()
        };
        let find = |pane, axis| {
            let (mut panes, mut bars) = (vec![], vec![]);
            tree.arrange(area, &mut panes, &mut bars);
            divider((panes, bars), pane, axis).map(|bar| (bar.axis, bar.second))
        };
        assert_eq!(find(1, None), Some((Axis::Across, 2)));
        assert_eq!(find(1, Some(Axis::Down)), None);
        assert_eq!(find(2, Some(Axis::Across)), Some((Axis::Across, 2)));
        assert_eq!(find(2, None), Some((Axis::Down, 3)));
        assert_eq!(find(4, Some(Axis::Across)), Some((Axis::Across, 4)));
        assert_eq!(find(4, Some(Axis::Down)), Some((Axis::Down, 3)));
        assert_eq!(find(5, None), None);
    }
    fn reach(tree: &Tile, width: f32, pane: u64) -> Reach {
        let area = Rect {
            w: width,
            h: 800.,
            ..Rect::default()
        };
        let (mut panes, mut bars) = (vec![], vec![]);
        tree.arrange(area, &mut panes, &mut bars);
        let area = panes.iter().find(|(key, _)| *key == pane).unwrap().1;
        Reach::new(&divider((panes, bars), pane, None).unwrap(), area)
    }

    #[test]
    fn a_share_that_no_divider_can_give_is_refused() {
        let mut tree = Tile::Pane(1);
        tree.split(1, 2, Axis::Across, false);
        for (width, low, high) in [(5000., 5, 94), (1000., 17, 82)] {
            for pane in [1, 2] {
                let reach = reach(&tree, width, pane);
                let check = |percent: i32| reach.check(width * percent as f32 / 100., width);
                assert!(check(low).is_ok() && check(high).is_ok());
                assert!(check(high + 2).is_err());
                let error = check(4).unwrap_err().to_string();
                assert!(error.contains(&format!("{low}% to {high}%")), "{error}");
            }
        }
    }

    #[test]
    fn a_pane_that_gets_too_small_for_its_plugins_counts_without_them() {
        let plugins = Plugins {
            height: 48.,
            room: 228.,
        };
        assert_eq!(plugins.within(228.), 48.);
        assert_eq!(plugins.within(227.), 0.);
        assert_eq!(Plugins::default().within(500.), 0.);
    }

    #[test]
    fn a_pane_without_any_room_has_no_size() {
        // Each of these divides what is left of the first pane.
        let mut tree = Tile::Pane(1);
        for new in 2..9 {
            tree.split(1, new, Axis::Across, false);
        }
        let reach = reach(&tree, 200., 1);
        assert!(reach.span < 0.);
        reach.set(&mut tree, 100.);
        assert!(reach.check(100., 200.).is_err());
    }
}
