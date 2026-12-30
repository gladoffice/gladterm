//! Exact sizes in cells or percent, for visible and hidden tabs.
use crate::{
    BAR,
    grid::Metrics,
    packages,
    tabs::{
        Tabs,
        layout::{Axis, Divider, GAP, Rect, STRIP, Tile},
    },
    theme::Preferences,
};
use anyhow::{Result, anyhow, bail, ensure};
use gladterm_control::commands::pane::Size;
use gpui::{App, Entity, px, size};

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

impl Tabs {
    fn metrics(&self, pane: u64, cx: &App) -> Metrics {
        self.terminal_in(pane).map_or_else(
            || Metrics::configured(cx, None),
            |client| client.read(cx).grid.metrics,
        )
    }

    /// The pane of the same stack that is visible, and its area.
    pub(super) fn shown(&self, tree: &Tile, pane: u64) -> Option<(u64, Rect, bool)> {
        let (panes, _) = self.divide(tree);
        let members = tree.members(pane);
        let (key, area) = *panes.iter().find(|(key, _)| members.contains(key))?;
        Some((key, area, self.strip_in(tree, &panes, key)))
    }

    /// What the plugin strip takes from a pane of this height, as when drawing.
    fn plugin_height(&self, pane: u64, height: f32, cx: &App) -> f32 {
        let page = self.terminal_in(pane);
        if page.is_some_and(|page| !page.read(cx).offers_strip()) {
            return 0.;
        }
        packages::strip_height(page.map(Entity::entity_id), height, cx)
    }

    /// Columns and lines of a pane in a division.
    pub(super) fn cells(&self, tree: &Tile, pane: u64, cx: &App) -> Option<(usize, usize)> {
        let (_, area, strip) = self.shown(tree, pane)?;
        let height = (area.h - if strip { STRIP } else { 0. }).max(0.);
        let height = height - self.plugin_height(pane, height, cx);
        let area = size(px(area.w), px(height + BAR));
        Some(self.metrics(pane, cx).dimensions(area, cx))
    }

    /// Give a pane a size along one axis by moving its nearest divider. Percent
    /// refer to `whole`.
    pub(super) fn fit(
        &self,
        tree: &mut Tile,
        pane: u64,
        axis: Axis,
        size: Size,
        whole: f32,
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
            bail!(
                "The pane already fills the {} of its tab.",
                if axis == Axis::Across {
                    "width"
                } else {
                    "height"
                }
            );
        };
        let cells = |tree: &Tile| self.cells(tree, pane, cx).map_or(0, along);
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
                let (width, height) = self.metrics(pane, cx).room(n, n, cx);
                if axis == Axis::Across {
                    width
                } else {
                    let plugins = cx.global::<Preferences>().plugin_strip_height;
                    let plugins = self.plugin_height(pane, height + f32::from(plugins), cx);
                    height + plugins + if strip { STRIP } else { 0. }
                }
            }
        };
        let span = bar.parent.length(axis) - GAP;
        let (low, high) = axis.limits(span);
        let second = start(area, axis) > start(bar.bar, axis);
        let set = |tree: &mut Tile, length: f32| {
            let first = if second { span - length } else { length };
            tree.drag(bar.second, first / span.max(1.));
        };
        let mut next = tree.clone();
        set(&mut next, length.clamp(low, high));
        let fits = match wanted {
            Some(n) => cells(&next) == n,
            None => (low - 1. ..=high + 1.).contains(&length),
        };
        if !fits {
            if wanted.is_none() {
                bail!(
                    "This pane can have {:.0}% to {:.0}% here.",
                    (low / whole * 100.).ceil(),
                    (high / whole * 100.).floor()
                );
            }
            let limit = |length| {
                let mut tree = tree.clone();
                set(&mut tree, length);
                cells(&tree)
            };
            bail!(
                "This pane can have {} to {} {name} here.",
                limit(low),
                limit(high)
            );
        }
        *tree = next;
        Ok(())
    }

    /// The size of a pane that was just split off from `beside`. Percent refer
    /// to the pane that was divided.
    pub(super) fn fit_new(
        &self,
        tree: &mut Tile,
        pane: u64,
        beside: u64,
        axis: Axis,
        size: Size,
        cx: &App,
    ) -> Result<()> {
        ensure!(pane != beside, "Choose another pane.");
        let (shown, ..) = self.shown(tree, pane).ok_or_else(super::closed)?;
        let whole = divider(self.divide(tree), shown, Some(axis))
            .ok_or_else(super::closed)?
            .parent
            .length(axis);
        self.fit(tree, pane, axis, size, whole, cx)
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
}
