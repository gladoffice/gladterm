//! Select icons with a rectangle, drawn from an empty place.
use super::{Mode, UiColors, Views, explorer::lane_at};
use gpui::{Bounds, Context, Div, MouseDownEvent, Pixels, Point, Window, div, prelude::*, px, rgb};
use std::{collections::HashSet, path::PathBuf};

pub(super) struct Band {
    /// Both corners move with the contents of the list.
    start: Point<Pixels>,
    end: Point<Pixels>,
    /// With Ctrl, the rectangle adds to this selection.
    kept: HashSet<PathBuf>,
    chosen: Vec<usize>,
}

impl Band {
    /// A hand that shakes during a click draws nothing and selects nothing.
    fn area(&self) -> Option<Bounds<Pixels>> {
        let (start, end) = (&self.start, &self.end);
        let area = Bounds::from_corners(start.min(end), start.max(end));
        (area.size.width + area.size.height > px(4.)).then_some(area)
    }
}

impl Views {
    /// The place of the list's contents in the window.
    pub(super) fn list_origin(&self) -> Point<Pixels> {
        let scroll = self.tree_scroll.0.borrow();
        scroll.base_handle.bounds().origin + scroll.base_handle.offset()
    }

    /// A click beside the entries clears the selection.
    pub(super) fn press_blank(
        &mut self,
        e: &MouseDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // An entry or the scrollbar has already taken this click.
        if w.default_prevented() {
            return;
        }
        let kept = if e.modifiers.secondary(cx) {
            let picked = self.tree.iter().map(|(_, item)| item);
            picked
                .filter(|item| {
                    self.multi.contains(item) || self.selection.as_ref() == Some(&item.path)
                })
                .map(|item| item.path.clone())
                .collect()
        } else {
            self.select_nothing();
            HashSet::new()
        };
        if self.look.mode == Mode::Icons {
            let start = e.position - self.list_origin();
            self.band = Some(Band {
                start,
                end: start,
                kept,
                chosen: Vec::new(),
            });
        }
        cx.notify();
    }

    pub(super) fn drag_band(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        if self.band.is_none() {
            return;
        }
        let lanes = self.lanes();
        let lines = self.lines;
        let line = {
            let scroll = self.tree_scroll.0.borrow();
            let handle = &scroll.base_handle;
            let view = handle.bounds();
            // Follow the pointer beyond the edges.
            let mut offset = handle.offset();
            let over =
                (view.top() - position.y).max(px(0.)) - (position.y - view.bottom()).max(px(0.));
            if over != px(0.) {
                offset.y = (offset.y + over.clamp(px(-24.), px(24.)))
                    .clamp(-handle.max_offset().y, px(0.));
                handle.set_offset(offset);
            }
            let Some(size) = scroll.last_item_size else {
                return;
            };
            size.contents.height / lines.max(1) as f32
        };
        let end = position - self.list_origin();
        let Some(band) = &mut self.band else { return };
        band.end = end;
        let lane = |x| lane_at(x, self.width.get(), lanes);
        let chosen = band.area().map_or_else(Vec::new, |area| {
            let columns = lane(area.left())..lane(area.right()) + 1;
            let first = (area.top() / line).max(0.) as usize;
            let last = (area.bottom() / line).max(0.) as usize;
            (first..(last + 1).min(lines))
                .flat_map(|line| columns.clone().map(move |lane| line * lanes + lane))
                .filter(|&i| i < self.tree.len())
                .collect()
        });
        cx.notify();
        if chosen == band.chosen {
            return;
        }
        band.chosen.clone_from(&chosen);
        let kept = &band.kept;
        let rows: Vec<_> = self
            .tree
            .iter()
            .enumerate()
            .filter(|(i, (_, item))| chosen.binary_search(i).is_ok() || kept.contains(&item.path))
            .map(|(_, (_, item))| item.as_ref().clone())
            .collect();
        let focus = rows.last().map(|item| item.path.clone());
        self.set_selection(rows, focus.unwrap_or_default(), None, cx);
    }

    pub(super) fn draw_band(&self, ui: UiColors) -> Option<Div> {
        let area = self.band.as_ref()?.area()?;
        let offset = self.tree_scroll.0.borrow().base_handle.offset();
        Some(
            div()
                .absolute()
                .left(area.left() + offset.x)
                .top(area.top() + offset.y)
                .w(area.size.width)
                .h(area.size.height)
                .border_1()
                .border_color(rgb(ui.accent))
                .bg(gpui::Rgba {
                    a: 0.15,
                    ..rgb(ui.accent)
                }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::point;

    #[test]
    fn a_rectangle_begins_after_a_few_pixels() {
        let band = |x, y| Band {
            start: point(px(10.), px(10.)),
            end: point(px(x), px(y)),
            kept: HashSet::new(),
            chosen: Vec::new(),
        };
        assert!(band(11., 10.).area().is_none() && band(8., 12.).area().is_none());
        assert_eq!(band(4., 12.).area().unwrap().left(), px(4.));
    }
}
