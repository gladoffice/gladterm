//! The entries of a folder as a tree, a table or a grid of icons. All three
//! draw the same rows and share their behavior.
use super::{
    directory::fact_time,
    dropdown::Place,
    facts::Facts,
    loader::State,
    look::{Column, Look, Mode, Source},
    thumbnails::Thumbnails,
    *,
};
use crate::{
    context_menu::Actions,
    i18n::shortcut,
    platform::shortcuts::{HIDDEN, IGNORED, VIEW, words},
    theme::pane_text,
};
use gpui::{DragMoveEvent, ObjectFit, Point, ScrollStrategy, Window, img};
use std::{
    ops::Range,
    time::{Duration, Instant},
};

/// The dragged edge of a column title.
struct Resize(gpui::EntityId, Column);
/// A column title on its way to another place.
struct Moved(Column);

pub(super) struct Space {
    root: PathBuf,
    free: Option<u64>,
    at: Instant,
    task: Option<Task<()>>,
}

pub(super) const TILE_GAP: f32 = 4.;

/// The width of an icon with its name, in a list of this width.
fn tile_width(list: Pixels, lanes: usize) -> Pixels {
    (list - px(2. * TILE_GAP)) / lanes as f32
}

/// The column at this distance from the left edge of the list. The margins
/// belong to the columns beside them.
pub(super) fn lane_at(x: Pixels, list: Pixels, lanes: usize) -> usize {
    let lane = (x - px(TILE_GAP)) / tile_width(list, lanes);
    (lane.max(0.) as usize).min(lanes - 1)
}

pub(super) fn row_height(cx: &gpui::App) -> Pixels {
    pane_text(cx).max(px(17.)) + px(4.)
}

/// The frame around the column titles.
pub(super) fn title_bar(ui: UiColors, cx: &gpui::App) -> Div {
    div()
        .relative()
        .flex_none()
        .overflow_hidden()
        .h(row_height(cx) + px(4.))
        .bg(rgb(ui.panel))
        .border_b_1()
        .border_color(rgb(ui.border))
}

pub(super) fn title(column: Column, ui: UiColors) -> Stateful<Div> {
    let label = tr(column.title());
    div()
        .id(("column", column as usize))
        .role(gpui::Role::ColumnHeader)
        .aria_label(label)
        .relative()
        .h_full()
        .flex()
        .items_center()
        .gap_1()
        .px_2()
        .when(column.right(), |d| d.justify_end())
        .border_r_1()
        .border_color(rgb(ui.border))
        .child(div().min_w_0().truncate().child(label))
}

/// What a row has in a column after the name.
pub(super) fn value(column: Column, width: u16, text: String) -> Div {
    div()
        .w(px(width.into()))
        .flex_none()
        .px_2()
        .truncate()
        .when(column.right(), |d| d.text_right())
        .child(text)
}

fn text_width(text: &str, w: &Window) -> Pixels {
    let style = w.text_style();
    let size = style.font_size.to_pixels(w.rem_size());
    let run = style.to_run(text.len());
    w.text_system().layout_line(text, size, &[run], None).width
}

/// The lines that a page key moves by in a list of `lines`.
pub(super) fn page_lines(scroll: &UniformListScrollHandle, lines: usize) -> usize {
    let scroll = scroll.0.borrow();
    let height = scroll
        .last_item_size
        .map_or(px(0.), |size| size.contents.height);
    let line = height / lines.max(1) as f32;
    let visible = scroll.base_handle.bounds().size.height / line.max(px(1.));
    (visible as usize).saturating_sub(1).max(1)
}

/// Marks the selected row at its left edge.
pub(super) fn selection_bar(ui: UiColors) -> Div {
    div()
        .absolute()
        .left_0()
        .top_0()
        .w(px(2.))
        .h_full()
        .bg(rgb(ui.accent))
}

impl Views {
    /// Icons in one line. A tree or a table has one entry in each row.
    pub(super) fn lanes(&self) -> usize {
        if self.look.mode != Mode::Icons {
            return 1;
        }
        let tile = f32::from(self.look.icon_size) + 32.;
        ((f32::from(self.width.get()) - 2. * TILE_GAP) / tile).max(1.) as usize
    }

    pub(super) fn scroll_to(&self, index: usize, strategy: ScrollStrategy) {
        self.tree_scroll
            .scroll_to_item(index / self.lanes(), strategy);
    }

    /// The entry that a movement key leads to.
    pub(super) fn step_to(&self, key: &str, selected: Option<usize>) -> Option<usize> {
        let last = self.tree.len() - 1;
        let lanes = self.lanes();
        let page = || page_lines(&self.tree_scroll, self.lines) * lanes;
        let back = |n: usize| selected.map_or(last, |i| i.saturating_sub(n));
        let ahead = |n: usize| selected.map_or(0, |i| (i + n).min(last));
        Some(match key {
            // Stay in the column of icons.
            "up" => match selected {
                Some(i) if i < lanes => i,
                _ => back(lanes),
            },
            "down" => match selected {
                Some(i) if i / lanes == last / lanes => i,
                _ => ahead(lanes),
            },
            "left" if lanes > 1 => back(1),
            "right" if lanes > 1 => ahead(1),
            "pageup" => back(page()),
            "pagedown" => ahead(page()),
            "home" => 0,
            "end" => last,
            _ => return None,
        })
    }

    /// Right opens a folder in the tree. Left closes it or selects its parent.
    pub(super) fn fold(&mut self, index: usize, open: bool, cx: &mut Context<Self>) {
        if self.look.mode == Mode::Icons {
            return;
        }
        let (depth, entry) = self.tree[index].clone();
        if entry.is_dir && self.dirs.contains_key(&entry.path) != open {
            self.choose(entry.as_ref().clone(), cx);
        } else if !open
            && let Some(parent) = self.tree[..index].iter().rposition(|(d, _)| *d < depth)
        {
            self.multi.clear();
            self.selection = Some(self.tree[parent].1.path.clone());
            self.scroll_to(parent, ScrollStrategy::Nearest);
            cx.notify();
        }
    }

    /// Everything a click, a drag or a drop does with one entry.
    fn entry(&self, index: usize, ui: UiColors, cx: &Context<Self>) -> Stateful<Div> {
        let entry = &self.tree[index].1;
        let current = self.selection.as_ref() == Some(&entry.path);
        let selected = current || self.multi.contains(entry);
        let item = entry.clone();
        div()
            .id(("entry", index))
            .role(gpui::Role::TreeItem)
            .aria_label(filename(&entry.path))
            .aria_level(self.tree[index].0)
            .aria_position_in_set(index)
            .aria_selected(selected)
            .when(current, |r| r.aria_active_descendant())
            .when(entry.is_dir, |r| {
                r.aria_expanded(self.dirs.contains_key(&entry.path))
            })
            .map(|r| {
                let items = self.multi.batch(entry);
                let label = if items.len() > 1 {
                    msg("{} selected", &[&items.len()])
                } else {
                    filename(&entry.path)
                };
                crate::tabs::draggable(r, items, label)
            })
            .when(entry.is_dir, |r| {
                Self::drop_folder(r, entry.path.clone(), ui, cx)
            })
            .when(
                transfer::Clip::get(cx).is_some_and(|clip| clip.is_cut(entry)),
                |r| r.opacity(0.55),
            )
            .cursor_pointer()
            .hover(move |s| s.bg(rgb(ui.hover)))
            .when(selected, |s| {
                s.bg(rgb(ui.selected)).text_color(rgb(ui.link))
            })
            .when(self.in_drop_folder(&entry.path), |s| s.bg(rgb(ui.selected)))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener({
                    let item = item.clone();
                    move |v, e: &gpui::MouseDownEvent, w, cx| {
                        w.prevent_default();
                        cx.stop_propagation();
                        v.entry_menu(Some(item.as_ref().clone()), e.position, cx);
                    }
                }),
            )
            .on_mouse_down(MouseButton::Left, |e, w, cx| {
                w.prevent_default();
                cx.set_global(super::drop::Press(e.position));
            })
            .on_click(cx.listener(move |views, event, _, cx| views.click_entry(&item, event, cx)))
    }

    /// A row of the tree up to the name. `room` is the width for its text.
    fn tree_row(
        &self,
        index: usize,
        room: Option<f32>,
        ui: UiColors,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let (depth, entry) = &self.tree[index];
        let selected = self.selection.as_ref() == Some(&entry.path) || self.multi.contains(entry);
        let expanded = self.dirs.contains_key(&entry.path);
        let mut label = filename(&entry.path);
        if let Some(dir) = self.dirs.get(&entry.path)
            && dir.complete
            && dir.message.is_none()
            && dir.contents.entries.is_empty()
        {
            label.push_str(tr("  (empty)"));
        }
        let relative = entry.path.strip_prefix(&self.root).unwrap_or(&entry.path);
        let name = div()
            .map(|d| match room {
                Some(width) => d.w(px(width)).flex_none(),
                None => d.w_full(),
            })
            .h_full()
            .flex()
            .items_center()
            .pl(px(10. + *depth as f32 * 14.))
            .pr_2()
            .child(
                div()
                    .w(px(16.))
                    .flex_none()
                    .when(entry.is_dir, |d| d.child(chevron(expanded, ui.muted))),
            )
            .child(div().mr(px(6.)).flex_none().child(icons::entry(
                &entry.path,
                entry.is_dir,
                expanded,
                Color(ui.panel).is_light(),
                cx,
            )))
            .child(
                div()
                    .min_w_0()
                    .when(!entry.link, |d| d.flex_1())
                    .truncate()
                    .child(label.clone()),
            )
            .when(entry.link, |d| {
                let mark = crate::icon!("link", 12.).text_color(rgb(ui.muted));
                d.child(mark.ml_1()).child(div().flex_1())
            })
            .children(self.file_status.badge(&entry.path, ui));
        self.entry(index, ui, cx)
            .when(label.width() + depth * 2 > 18, |row| {
                row.tooltip(tip(display_path(relative)))
            })
            .h(row_height(cx))
            .w_full()
            .flex()
            .items_center()
            .when(selected, |s| s.child(selection_bar(ui)))
            .child(name)
    }

    fn cell(&mut self, entry: &Entry, column: Column, cx: &mut Context<Self>) -> String {
        if let Source::Facts(groups) = column.source() {
            let Some(stat) = self.known(entry).row().cloned() else {
                return String::new();
            };
            if entry.is_dir || entry.link {
                return String::new();
            }
            return groups
                .iter()
                .find_map(|&group| {
                    match Facts::get(&entry.path, fact_time(&stat, group), group, cx) {
                        State::Ready(facts) => columns::fact_text(column, &facts),
                        State::Loading | State::None => None,
                    }
                })
                .unwrap_or_default();
        }
        if column == Column::Size && entry.is_dir {
            self.want_count(&entry.path);
        }
        self.known(entry).text(column).unwrap_or_default()
    }

    /// The name takes the room that the other columns leave.
    fn name_width(&self) -> f32 {
        let others: u32 = self.look.columns.iter().map(|(_, w)| u32::from(*w)).sum();
        f32::from(self.look.name_width).max(f32::from(self.width.get()) - others as f32)
    }

    fn details_row(
        &mut self,
        index: usize,
        ui: UiColors,
        w: &Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let entry = self.tree[index].1.clone();
        let mut row = self.tree_row(index, Some(self.name_width()), ui, cx);
        for (column, width) in self.look.columns.clone() {
            let mut text = self.cell(&entry, column, cx);
            // The title names the column, so the number says enough in a narrow one.
            if column == Column::Size
                && entry.is_dir
                && let Some(items) = self.known(&entry).items
                && text_width(&text, w) > px(f32::from(width) - 16.)
            {
                text = items.to_string();
            }
            row = row.child(value(column, width, text));
        }
        // The list is wider than its columns while it is scrolled sideways.
        row.w(self.table_width())
    }

    fn table_width(&self) -> Pixels {
        let others: u32 = self.look.columns.iter().map(|(_, w)| u32::from(*w)).sum();
        px(self.name_width() + others as f32)
    }

    fn tile(
        &mut self,
        index: usize,
        width: Pixels,
        scale: f32,
        ui: UiColors,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let entry = self.tree[index].1.clone();
        let size = self.look.icon_size;
        let side = px(size.into());
        let modified = self.known(&entry).row().map(|stat| stat.modified);
        let preview = match modified.filter(|_| !entry.is_dir && !entry.link) {
            Some(modified) => {
                let pixels = (f32::from(size) * scale) as u32;
                Thumbnails::get(&entry.path, modified, pixels, cx)
            }
            None => State::None,
        };
        let picture = match preview {
            // Without a ratio of its own, a tall picture makes the square taller.
            State::Ready(image) => img(image)
                .size(side)
                .aspect_square()
                .object_fit(ObjectFit::ScaleDown)
                .into_any_element(),
            State::Loading | State::None => icons::large(
                &entry.path,
                entry.is_dir,
                Color(ui.panel).is_light(),
                size,
                cx,
            ),
        };
        let name = filename(&entry.path);
        let text = pane_text(cx) + px(4.);
        self.entry(index, ui, cx)
            .w(width)
            .flex_none()
            .h(side + text * 2. + px(16.))
            .p(px(6.))
            .rounded_md()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(4.))
            .tooltip(tip(name.clone()))
            .child(
                div()
                    .relative()
                    .flex_none()
                    .size(side)
                    .child(picture)
                    .when(entry.link, |d| {
                        d.child(
                            div()
                                .absolute()
                                .left_0()
                                .bottom_0()
                                .p(px(2.))
                                .rounded_sm()
                                .bg(rgb(ui.panel))
                                .child(crate::icon!("link", 12.).text_color(rgb(ui.muted))),
                        )
                    }),
            )
            .child(
                div()
                    .w_full()
                    .text_center()
                    .text_ellipsis()
                    .line_clamp(2)
                    .child(name),
            )
            .children(
                self.file_status
                    .badge(&entry.path, ui)
                    .map(|badge| badge.absolute().top(px(4.)).right(px(6.))),
            )
    }

    fn draw_lines(
        &mut self,
        range: Range<usize>,
        ui: UiColors,
        w: &Window,
        cx: &mut Context<Self>,
    ) -> Vec<Stateful<Div>> {
        match self.look.mode {
            Mode::List => range
                .map(|index| self.tree_row(index, None, ui, cx))
                .collect(),
            Mode::Details => {
                let rows = range
                    .map(|index| self.details_row(index, ui, w, cx))
                    .collect();
                self.load_counts(cx);
                rows
            }
            Mode::Icons => {
                let lanes = self.lanes();
                let width = tile_width(self.width.get(), lanes);
                range
                    .map(|line| {
                        let start = line * lanes;
                        let end = (start + lanes).min(self.tree.len());
                        let tiles: Vec<_> = (start..end)
                            .map(|index| self.tile(index, width, w.scale_factor(), ui, cx))
                            .collect();
                        div()
                            .id(("line", line))
                            .flex()
                            .px(px(TILE_GAP))
                            .children(tiles)
                    })
                    .collect()
            }
        }
    }

    pub(super) fn files(&mut self, ui: UiColors, cx: &mut Context<Self>) -> Div {
        if !cx.has_active_drag() {
            self.drag = None;
        }
        let mut pane = div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .on_mouse_down(MouseButton::Right, cx.listener(Self::root_menu));
        if let Some(text) = &self.notice {
            pane = pane.child(notice(ui, text));
        }
        pane = pane
            .children(self.transfer_status(ui, cx))
            .children(self.archive_status(ui, cx))
            .children(self.filter_bar(ui, cx))
            .children(self.name_input(cx));
        if self.look.mode == Mode::Details {
            pane = pane.child(self.header(ui, cx));
        }
        if self.tree.is_empty() {
            let text = match self.dirs.get(&self.root) {
                // The notice above tells about the missing folder.
                Some(dir) if dir.message.is_some() && self.notice.is_some() => "",
                Some(dir) if dir.complete => dir.message.as_deref().unwrap_or_else(|| {
                    if !self.filter_text().is_empty() {
                        tr("No matching names.")
                    } else if self.notice.is_some() {
                        // An error above can be about another folder.
                        ""
                    } else if !dir.contents.entries.is_empty() {
                        tr("Everything in this folder is hidden.")
                    } else {
                        tr("This folder is empty.")
                    }
                }),
                _ => tr("Opening folder…"),
            };
            let empty = note(ui, text).flex_1().id("empty");
            pane = pane.child(Self::drop_folder(empty, self.root.clone(), ui, cx));
            return pane
                .children(self.last_move(ui, cx))
                .child(self.details_bar(ui, cx));
        }
        self.lines = self.tree.len().div_ceil(self.lanes());
        let mut list = uniform_list(
            "tree",
            self.lines,
            cx.processor(move |views, range, w, cx| views.draw_lines(range, ui, w, cx)),
        );
        if self.look.mode == Mode::Details {
            list =
                list.with_horizontal_sizing_behavior(ListHorizontalSizingBehavior::Unconstrained);
        }
        let width = self.width.clone();
        let list_view = self.look.mode == Mode::List;
        pane = pane.child(
            Self::drop_list(div(), cx)
                .relative()
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .on_mouse_down(MouseButton::Left, cx.listener(Self::press_blank))
                .child(list.track_scroll(&self.tree_scroll).flex_1().min_h_0())
                .children(self.draw_band(ui))
                .children(self.root_frame(ui))
                // The room for columns and icons is only known after a layout. A
                // list measures it too, for the first look at another view.
                .on_children_prepainted(move |children, w, _| {
                    if let Some(list) = children.first()
                        && width.replace(list.size.width) != list.size.width
                        && !list_view
                    {
                        w.request_animation_frame();
                    }
                })
                .id("entries")
                .role(gpui::Role::Tree)
                .aria_label(tr("Files"))
                .aria_size_of_set(self.tree.len()),
        );
        if self.look.mode == Mode::Icons {
            pane = pane.child(self.pointer(cx));
        }
        pane = pane.children(crate::scrollbar::vertical(&self.tree_scroll, cx));
        // Always the same one if several folders in view have an error.
        let nested = self.look.mode != Mode::Icons;
        let failed = self.dirs.iter().filter(|(path, dir)| {
            dir.message.is_some() && (nested || **path == self.root) && !self.hides(path)
        });
        let first = failed.min_by_key(|(path, _)| *path);
        if let Some(error) = first.and_then(|(_, dir)| dir.message.as_deref()) {
            pane = pane.child(notice(ui, error));
        }
        pane = pane.children(self.root_strip(ui, cx));
        // Above the footer, so that the tree does not jump after a drop.
        pane = pane.children(self.last_move(ui, cx));
        if self.multi.active() {
            return pane.child(self.multi.footer(ui, cx));
        }
        pane.child(self.details_bar(ui, cx))
    }

    fn details_bar(&mut self, ui: UiColors, cx: &mut Context<Self>) -> Stateful<Div> {
        // Keep the bar without details too. Showing it later would cover the row
        // that a click or a reveal has just brought to the end of the list.
        let mut bar = status_bar(ui, cx).id("file-details").justify_between();
        // What Git reports for the whole tree.
        let marks = self.file_status.badge(&self.root, ui);
        if self.selection.is_none() {
            let free = self.free_space(cx).map(data::byte_size);
            bar = bar.children(free.map(|size| {
                div()
                    .truncate()
                    .child(crate::speech::text(msg("{} free", &[&size])))
            }));
            bar = bar.children(marks);
        } else if let Some(info) = self.file_details(cx)
            && let Some(path) = &self.selection
        {
            // Windows has rules for accounts instead.
            let mode = cfg!(unix).then(|| info.permissions());
            let mut label = filename(path);
            if let Some(mode) = &mode {
                label.push_str(&format!("   {mode}"));
            }
            if let Some(bytes) = info.bytes {
                label.push_str(&format!("   {bytes} B"));
            }
            bar = bar
                .tooltip(tip(label))
                .child(div().min_w_0().truncate().children(mode))
                .children(marks)
                .children(info.size().map(|size| div().flex_none().child(size)));
        }
        bar
    }

    /// The free space beside the listed folder. It loads again after a while,
    /// but only when the pane is drawn anyway.
    fn free_space(&mut self, cx: &mut Context<Self>) -> Option<u64> {
        let old = |space: &Space| space.root != self.root;
        // A lost server can block a request for minutes. Never add another one.
        let late =
            |space: &Space| space.task.is_none() && space.at.elapsed() > Duration::from_secs(5);
        if self.space.as_ref().is_none_or(|s| old(s) || late(s)) {
            let free = self.space.take().filter(|s| !old(s)).and_then(|s| s.free);
            let root = self.root.clone();
            let job =
                cx.background_spawn(async move { crate::platform::files::free_space(&root).ok() });
            self.space = Some(Space {
                root: self.root.clone(),
                free,
                at: Instant::now(),
                task: Some(cx.spawn(async move |this, cx| {
                    let free = job.await;
                    let _ = this.update(cx, |v, cx| {
                        if let Some(space) = &mut v.space {
                            space.free = free;
                            space.at = Instant::now();
                            space.task = None;
                            cx.notify();
                        }
                    });
                })),
            });
        }
        self.space.as_ref()?.free
    }

    /// Ctrl, or Command on macOS, and the wheel change the size of the icons instead of scrolling. A
    /// drag from an empty place selects.
    fn pointer(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let views = cx.weak_entity();
        let scroll = self.tree_scroll.0.borrow().base_handle.clone();
        gpui::canvas(
            |_, _, _| (),
            move |_, _, w, _| {
                // Always listen. The pointer can move before the next frame.
                let moved = views.clone();
                w.on_mouse_event(move |e: &gpui::MouseMoveEvent, phase, _, cx| {
                    if phase == gpui::DispatchPhase::Capture {
                        let _ = moved.update(cx, |v, cx| {
                            if e.pressed_button == Some(MouseButton::Left) {
                                v.drag_band(e.position, cx);
                            } else if v.band.take().is_some() {
                                // The button was released while no icons were drawn.
                                cx.notify();
                            }
                        });
                    }
                });
                let released = views.clone();
                w.on_mouse_event(move |_: &gpui::MouseUpEvent, phase, _, cx| {
                    if phase == gpui::DispatchPhase::Capture {
                        let _ = released.update(cx, |v, cx| {
                            if v.band.take().is_some() {
                                cx.notify();
                            }
                        });
                    }
                });
                w.on_mouse_event(move |e: &gpui::ScrollEvent, phase, _, cx| {
                    if phase != gpui::DispatchPhase::Capture
                        || !e.modifiers.secondary(cx)
                        || !scroll.bounds().contains(&e.position)
                    {
                        return;
                    }
                    cx.stop_propagation();
                    let _ = views.update(cx, |v, cx| {
                        let steps = crate::scrollbar::wheel_steps(&mut v.viewport.wheel, e.delta);
                        for _ in 0..steps.abs() {
                            v.change_look(|look| look.zoom(steps > 0), cx);
                        }
                    });
                });
            },
        )
        .absolute()
        .size_0()
    }

    /// The column titles follow the rows when those scroll sideways.
    fn header(&self, ui: UiColors, cx: &Context<Self>) -> Div {
        let room = self.width.get() - self.table_width();
        let offset = self.tree_scroll.0.borrow().base_handle.offset().x;
        let offset = offset.max(room).min(px(0.));
        let mut titles = div()
            .absolute()
            .top_0()
            .left(offset)
            .h_full()
            .w(self.table_width())
            .flex();
        titles = titles.child(self.title(Column::Name, self.name_width(), ui, cx));
        for &(column, width) in &self.look.columns {
            titles = titles.child(self.title(column, width.into(), ui, cx));
        }
        title_bar(ui, cx)
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|v, e: &gpui::MouseDownEvent, w, cx| {
                    w.prevent_default();
                    cx.stop_propagation();
                    v.column_menu(e.position, cx);
                }),
            )
            .on_drag_move(cx.listener(move |v, e: &DragMoveEvent<Resize>, _, cx| {
                // Every table in the window hears of this drag.
                let &Resize(view, column) = e.drag(cx);
                if view != cx.entity_id() {
                    return;
                }
                let mut left = f32::from(e.bounds.left() + offset);
                if column != Column::Name {
                    let before = v.look.columns.iter().take_while(|(c, _)| *c != column);
                    left += v.name_width() + before.map(|(_, w)| f32::from(*w)).sum::<f32>();
                }
                let width = (f32::from(e.event.position.x) - left).max(0.) as u16;
                v.change_look(|look| look.resize(column, width), cx);
            }))
            .child(titles)
    }

    fn title(&self, column: Column, width: f32, ui: UiColors, cx: &Context<Self>) -> Stateful<Div> {
        let label = tr(column.title());
        let sorted = self.look.sort == column;
        let arrow = if self.look.descending {
            crate::icon!(own "sort-down", 9.)
        } else {
            crate::icon!(own "sort-up", 9.)
        };
        let direction = if self.look.descending {
            gpui::accesskit::SortDirection::Descending
        } else {
            gpui::accesskit::SortDirection::Ascending
        };
        title(column, ui)
            .when(sorted, |d| {
                d.a11y_synthetic_children(move |node| {
                    node.parent_node().set_sort_direction(direction);
                })
            })
            .w(px(width))
            .flex_none()
            .cursor_pointer()
            .hover(move |s| s.bg(rgb(ui.hover)))
            .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
            .on_click(cx.listener(move |v, _, _, cx| {
                v.change_look(|look| look.sort_by(column), cx);
            }))
            .when(column != Column::Name, |d| {
                crate::tabs::draggable(d, Moved(column), label.into())
            })
            .drag_over::<Moved>(move |s, _, _, _| s.bg(rgb(ui.selected)))
            .on_drop(cx.listener(move |v, moved: &Moved, _, cx| {
                v.change_look(|look| look.move_before(moved.0, column), cx);
            }))
            .when(sorted, |d| d.child(arrow))
            .child(
                div()
                    .id("edge")
                    .absolute()
                    .right_0()
                    .top_0()
                    .w(px(7.))
                    .h_full()
                    .cursor_col_resize()
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .on_drag(Resize(cx.entity_id(), column), |_, _, _, cx| {
                        cx.stop_propagation();
                        cx.new(|_| gpui::Empty)
                    }),
            )
    }

    fn column_menu(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        let mut actions = Actions::new(position, vec![]);
        for (group, columns) in Column::GROUPS {
            let mut rows = Actions::new(position, vec![]);
            for &column in columns.iter().filter(|c| **c != Column::Name) {
                rows.push(
                    tr(column.title()),
                    "",
                    Some(browser::Action::Column(column)),
                )
                .checked = self.look.shows(column);
            }
            actions.submenu(tr(group), rows);
        }
        let usual = self.look.columns == Look::columns();
        actions
            .push(
                tr("Default columns"),
                "",
                (!usual).then_some(browser::Action::DefaultColumns),
            )
            .divider = true;
        self.show_menu(actions, cx);
    }

    fn show_menu(&mut self, actions: Actions<browser::Action>, cx: &mut Context<Self>) {
        self.menu = Some(browser::Menu {
            entries: Default::default(),
            actions,
            place: Place::Pointer,
        });
        cx.notify();
    }

    pub(super) fn look_menu(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        use browser::Action;
        let mut actions = Actions::new(position, vec![]);
        for mode in Mode::ALL {
            actions
                .push(tr(mode.label()), "", Some(Action::Mode(mode)))
                .checked = self.look.mode == mode;
        }
        let mut order = Actions::new(Default::default(), vec![]);
        let mut keys = vec![
            Column::Name,
            Column::Size,
            Column::Modified,
            Column::Created,
            Column::Accessed,
            Column::Type,
            Column::Extension,
            Column::Permissions,
            Column::Owner,
            Column::Git,
        ];
        keys.retain(|column| column.exists());
        if !keys.contains(&self.look.sort) {
            keys.push(self.look.sort);
        }
        for column in keys {
            order
                .push(tr(column.title()), "", Some(Action::Sort(column)))
                .checked = self.look.sort == column;
        }
        for (label, descending) in [("Ascending", false), ("Descending", true)] {
            let row = order.push(tr(label), "", Some(Action::Descending(descending)));
            row.checked = self.look.descending == descending;
            row.divider = !descending;
        }
        let row = order.push(tr("Folders first"), "", Some(Action::FoldersFirst));
        row.checked = self.look.folders_first;
        row.divider = true;
        actions.submenu(tr("Sort by"), order).divider = true;
        actions.push(tr("Filter names"), "Ctrl+F", Some(Action::Filter));
        actions
            .push(tr("Show hidden files"), HIDDEN, Some(Action::Hidden))
            .checked = self.look.hidden;
        actions
            .push(tr("Show ignored files"), IGNORED, Some(Action::Ignored))
            .checked = self.look.ignored;
        self.show_menu(actions, cx);
    }

    /// The button of the current view mode.
    pub(super) fn look_button(&self, ui: UiColors, cx: &Context<Self>) -> Stateful<Div> {
        let label = tr("Change the view");
        let hint = format!("{label}   {}", shortcut(VIEW));
        let icon = self.look.mode.icon();
        self.dropdown_button(label, hint, icon, ui, cx, Self::look_menu)
            .aria_keyshortcuts(words(shortcut(VIEW)))
    }

    pub(crate) fn toggle_hidden(&mut self, cx: &mut Context<Self>) {
        self.change_look(|look| look.hidden = !look.hidden, cx);
    }

    pub(crate) fn toggle_ignored(&mut self, cx: &mut Context<Self>) {
        self.change_look(|look| look.ignored = !look.ignored, cx);
    }

    pub(crate) fn set_mode(&mut self, mode: Mode, cx: &mut Context<Self>) {
        self.change_look(|look| look.mode = mode, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_begin_after_the_margin() {
        let lane = |x| lane_at(px(x), px(408.), 4);
        assert_eq!(
            [0., 103., 105., 203., 205., 407.].map(lane),
            [0, 0, 1, 1, 2, 3]
        );
        assert_eq!((lane(-20.), lane(900.)), (0, 3));
    }
}
