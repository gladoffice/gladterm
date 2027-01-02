//! Clipboard commands use the same editor and PTY paths as keyboard shortcuts.
//! Keep the selected text at right click, since output can stream under the menu.
use crate::speech::Spoken;
use crate::{
    Client, Mode,
    i18n::{shortcut, tr},
    platform::{
        input::types_with_alt_gr,
        shortcuts::{key_name, matches},
    },
    tabs::{PictureSource, PictureUse},
    theme::{Color, Theme},
};
use gpui::{
    Anchor, AnyElement, App, Bounds, ClipboardItem, Context, Div, ElementId, EntityInputHandler,
    FocusHandle, Global, KeyDownEvent, MouseButton, MouseDownEvent, Pixels, Point, RenderImage,
    Role, ScrollHandle, SharedString, Stateful, Toggled, WeakEntity, Window, WindowId, anchored,
    deferred, div, point, prelude::*, px, rgb,
};
use std::{cell::Cell, collections::HashMap, ops::Range, path::PathBuf, rc::Rc, sync::Arc};

pub fn popup(cx: &App) -> Div {
    let ui = Theme::get(cx).ui();
    div()
        .flex()
        .flex_col()
        .p_1()
        .rounded_lg()
        .shadow_lg()
        .border_1()
        .border_color(rgb(ui.border))
        .bg(rgb(ui.popup))
        .font(crate::fonts::Face::Interface.current(cx))
        .text_size(crate::theme::ui_text(cx))
        .text_color(rgb(Color(ui.popup).ink(0xe5edfa)))
}

pub fn row(
    label: &'static str,
    key: impl Into<gpui::SharedString>,
    selected: bool,
    enabled: bool,
    harness: Option<crate::chat::Harness>,
    cx: &App,
) -> Stateful<Div> {
    let mark = harness.map(|h| h.mark(17.));
    menu_row(tr(label), key.into(), selected, enabled, false, mark, cx).id(label)
}

pub(crate) fn menu_row(
    label: impl IntoElement,
    key: SharedString,
    selected: bool,
    enabled: bool,
    wrap: bool,
    mark: Option<Div>,
    cx: &App,
) -> Div {
    let ui = Theme::get(cx).ui();
    div()
        .flex()
        .items_center()
        .justify_between()
        .min_h(px(32.))
        .when(wrap, |s| s.py_1())
        .px_3()
        .rounded_md()
        .when(selected, |s| {
            s.bg(rgb(ui.selected)).text_color(rgb(ui.text))
        })
        .when(enabled, |s| {
            s.cursor_pointer()
                .hover(move |s| s.bg(rgb(ui.hover)).text_color(rgb(ui.text)))
        })
        .when(!enabled, |s| s.opacity(0.52))
        .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
        .children(mark.map(|mark| mark.mr_2()))
        .child(
            div()
                .min_w_0()
                .flex_1()
                .when(!wrap, |s| s.truncate())
                .child(label),
        )
        .child(
            div()
                .text_size(crate::theme::ui_text(cx))
                .opacity(0.78)
                .flex_none()
                .ml_2()
                .child(key),
        )
}

#[derive(Clone, Copy)]
enum Command {
    Copy,
    Quote,
    Paste,
    Link,
    Picture(PictureUse),
}

type Entry<C> = (&'static str, &'static str, Option<C>);

/// What was clicked. It can scroll away or change under the menu.
pub(crate) enum Target {
    Text,
    Picture(PictureSource, &'static [PictureUse]),
    Link(String),
}

pub(crate) struct Menu {
    selection: String,
    target: Target,
    actions: Actions<Command>,
}

pub(crate) struct Actions<C> {
    position: Point<Pixels>,
    items: Vec<Item<C>>,
    cursor: Rc<Cell<Option<usize>>>,
    scroll: ScrollHandle,
    pub width: f32,
    /// The row with an open submenu, and the last position of the pointer.
    open: Rc<Cell<Option<usize>>>,
    pointer: Rc<Cell<Point<Pixels>>>,
}

pub(crate) struct Item<C> {
    label: SharedString,
    /// Stands at the right end and loses its beginning if it is too long.
    pub path: Option<SharedString>,
    /// The tooltip and the spoken name of a row that does not show all of it.
    pub full: Option<SharedString>,
    shortcut: SharedString,
    command: Option<C>,
    /// A row with a command of its own runs it. The right button, Right and the
    /// Menu key then open these rows.
    pub submenu: Option<Box<Actions<C>>>,
    pub divider: bool,
    pub checked: bool,
    pub danger: bool,
    /// The path that the row stands for. Its texts can change or be those of
    /// another one.
    pub target: Option<PathBuf>,
    /// What the row names is not there now.
    pub gone: bool,
    /// The color of a dot before the label.
    pub dot: Option<gpui::Rgba>,
    /// The agent whose logo stands before the label.
    pub logo: Option<SharedString>,
}

/// Compare with a shortcut written in the code.
pub(crate) fn matches_shortcut(e: &KeyDownEvent, keys: &'static str) -> bool {
    matches(&e.keystroke, shortcut(keys))
}

pub(crate) const MENU_MARGIN: Pixels = px(6.);
/// Between the label of a row and its path.
const PATH_GAP: Pixels = px(12.);

#[derive(IntoElement)]
pub(crate) struct Panel {
    pub panel: Stateful<Div>,
    pub scroll: ScrollHandle,
    pub width: Pixels,
}

/// Exists while its menu is drawn.
struct Drawn;

/// The menus in all windows.
#[derive(Default)]
struct Menus(Vec<(WindowId, WeakEntity<Drawn>)>);
impl Global for Menus {}

/// GPUI draws tooltips above menus, and shows one that was already on its way
/// when a menu opens under a resting pointer.
pub(crate) fn covers_tooltips(w: &Window, cx: &App) -> bool {
    let window = w.window_handle().window_id();
    cx.try_global::<Menus>().is_some_and(|menus| {
        let mut menus = menus.0.iter();
        menus.any(|(id, menu)| *id == window && menu.upgrade().is_some())
    })
}

/// Belongs into every menu, so that tooltips know of it.
#[derive(IntoElement)]
pub(crate) struct Mark;

impl RenderOnce for Mark {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        w.use_state(cx, |w, cx| {
            let menu = (w.window_handle().window_id(), cx.weak_entity());
            let menus = &mut cx.default_global::<Menus>().0;
            menus.retain(|(_, menu)| menu.upgrade().is_some());
            menus.push(menu);
            Drawn
        });
        div().absolute()
    }
}

impl RenderOnce for Panel {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let size = w.viewport_size();
        let margin = MENU_MARGIN * 2.;
        self.panel
            .w(self.width.min(size.width - margin))
            .max_h(size.height - margin)
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .children(crate::scrollbar::vertical(&self.scroll, cx))
            .child(Mark)
    }
}

/// Place a submenu beside its row. Without room on either side it goes below,
/// so the row and its chevron stay visible.
#[derive(IntoElement)]
pub(crate) struct Flyout {
    pub panel: Panel,
    pub parent: ScrollHandle,
    pub row: usize,
}

impl RenderOnce for Flyout {
    fn render(self, w: &mut Window, _: &mut App) -> impl IntoElement {
        let menu = self.parent.bounds();
        let row = self.parent.bounds_for_item(self.row).unwrap_or(menu);
        let row = row + point(px(0.), self.parent.offset().y);
        let width = self.panel.width;
        let right = menu.right() + MENU_MARGIN;
        let left = menu.left() - MENU_MARGIN - width;
        let at = if right + width + MENU_MARGIN <= w.viewport_size().width {
            point(right, row.top() - px(4.))
        } else if left >= MENU_MARGIN {
            point(left, row.top() - px(4.))
        } else {
            point(menu.left() + px(24.), row.bottom() + px(2.))
        };
        anchored()
            .position(at)
            .snap_to_window_with_margin(MENU_MARGIN)
            .child(self.panel)
    }
}

/// Place a menu below its control, or above it where more room is. It never
/// covers the control, which stays in use.
#[derive(IntoElement)]
struct Beside {
    height: Option<Pixels>,
    panel: Panel,
    control: Bounds<Pixels>,
}

impl RenderOnce for Beside {
    fn render(self, w: &mut Window, _: &mut App) -> impl IntoElement {
        let gap = px(4.);
        let below = w.viewport_size().height - self.control.bottom();
        let room = below.max(self.control.top()) - gap - MENU_MARGIN;
        let room = self.height.map_or(room, |height| height.min(room));
        anchored()
            .attach(self.control, Anchor::BottomLeft)
            .anchor(Anchor::TopLeft)
            .offset(point(px(0.), gap))
            .snap_to_window_with_margin(MENU_MARGIN)
            .child(div().flex().flex_col().max_h(room).child(self.panel))
    }
}

/// Is the pointer on its way to a submenu? It may cross other rows diagonally.
pub(crate) fn heading_to(menu: Bounds<Pixels>, from: Point<Pixels>, to: Point<Pixels>) -> bool {
    let edge = if from.x < menu.left() {
        menu.left()
    } else if from.x > menu.right() {
        menu.right()
    } else {
        return false;
    };
    let progress = (to.x - from.x) / (edge - from.x);
    if progress < 0.02 {
        return false;
    }
    let arrival = from.y + (to.y - from.y) / progress;
    arrival >= menu.top() - px(24.) && arrival <= menu.bottom() + px(24.)
}

impl Client {
    fn open_menu(
        &mut self,
        selection: String,
        target: Target,
        items: Vec<Entry<Command>>,
        at: Point<Pixels>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        w.prevent_default();
        cx.stop_propagation();
        if self.composing(cx) {
            return self.status(crate::COMPOSING, cx);
        }
        let mut actions = Actions::new(at, vec![]);
        match &target {
            Target::Text => {}
            Target::Picture(_, uses) => {
                let entry = |how: &PictureUse| (how.label(), "", Some(Command::Picture(*how)));
                actions.group(uses.iter().map(entry));
            }
            Target::Link(link) => {
                let address = link.contains("://");
                let label = if address { "Copy link" } else { "Copy path" };
                actions.group([(label, "", Some(Command::Link))]);
            }
        }
        actions.group(items);
        self.menu = Some(Box::new(Menu {
            selection,
            target,
            actions,
        }));
        cx.notify();
    }

    pub(crate) fn grid_menu(
        &mut self,
        selected: Option<String>,
        picture: Option<Arc<RenderImage>>,
        e: &MouseDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut items = vec![(
            "Copy",
            "Ctrl+Shift+C",
            selected.is_some().then_some(Command::Copy),
        )];
        if !self.view.watching() && (matches!(self.mode, Mode::Terminal) || self.original_active())
        {
            items.push(("Paste", "Ctrl+Shift+V", Some(Command::Paste)));
        }
        let selected = selected.unwrap_or_default();
        let target = picture.map_or(Target::Text, |image| {
            Target::Picture(PictureSource::Shown(image), PictureUse::ALL)
        });
        self.open_menu(selected, target, items, e.position, w, cx);
    }

    pub(crate) fn document_menu(
        &mut self,
        e: &MouseDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.selection_menu(Target::Text, e.position, w, cx);
    }

    /// The menu of a picture or a link and of the text that is selected in Chat.
    pub(crate) fn selection_menu(
        &mut self,
        target: Target,
        at: Point<Pixels>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let text = self.selected_chat_text();
        let mut items = vec![];
        if !text.is_empty() {
            items.push(("Copy", "Ctrl+C", Some(Command::Copy)));
            if self.conversation.editable_text(cx).is_ok() {
                items.push(("Quote", "", Some(Command::Quote)));
            }
        }
        if !matches!(target, Target::Text) || !items.is_empty() {
            self.open_menu(text, target, items, at, w, cx);
        }
    }

    /// Menu navigation, especially Return, must never reach the shell or submit a draft.
    pub(crate) fn menu_key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let menu = self.menu.as_mut().unwrap();
        cx.stop_propagation();
        w.prevent_default();
        if let Some(action) = menu.actions.key(e) {
            // Holding the key must not type into the terminal behind the menu.
            self.swallow_held = true;
            self.menu_command(action, w, cx);
        }
        cx.notify();
    }

    fn menu_command(
        &mut self,
        action: Option<Command>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(menu) = self.menu.take() else { return };
        cx.notify();
        match action {
            Some(Command::Copy) => {
                cx.write_to_clipboard(ClipboardItem::new_string(menu.selection));
                self.status("Copied selected text.", cx);
            }
            Some(Command::Link) => {
                if let Target::Link(link) = menu.target {
                    cx.write_to_clipboard(ClipboardItem::new_string(link));
                    self.status("Copied visible text to clipboard.", cx);
                }
            }
            Some(Command::Quote) => {
                if let Err(e) = self.conversation.insert_quote(&menu.selection, window, cx) {
                    self.status(e, cx);
                }
            }
            Some(Command::Paste) => {
                if let Some(item) = cx.read_from_clipboard() {
                    self.paste(item, window, cx);
                }
            }
            Some(Command::Picture(how)) => match (menu.target, how) {
                // The same as a click, except that a video does not play.
                (Target::Picture(PictureSource::Chat(picture), _), PictureUse::Open) => {
                    self.open_picture(picture, false, cx);
                }
                (Target::Picture(picture, _), how) => {
                    cx.emit(crate::tabs::Action::UsePicture(picture, how));
                }
                _ => {}
            },
            _ => {}
        }
    }
}

impl Menu {
    pub(crate) fn render(
        &self,
        focus: Option<&FocusHandle>,
        cx: &Context<Client>,
    ) -> impl IntoElement + use<> {
        self.actions.render_focused(focus, cx, Client::menu_command)
    }
}

impl<C: Clone + 'static> Actions<C> {
    pub(crate) fn new(position: Point<Pixels>, items: Vec<Entry<C>>) -> Self {
        let mut menu = Self {
            position,
            items: Vec::with_capacity(items.len()),
            cursor: Rc::default(),
            scroll: ScrollHandle::new(),
            width: 250.,
            open: Rc::default(),
            pointer: Rc::default(),
        };
        menu.group(items);
        menu
    }

    pub(crate) fn wide(position: Point<Pixels>) -> Self {
        Self {
            width: 350.,
            ..Self::new(position, vec![])
        }
    }

    pub(crate) fn push(
        &mut self,
        label: impl Into<SharedString>,
        shortcut: impl Into<SharedString>,
        command: Option<C>,
    ) -> &mut Item<C> {
        self.items.push(Item::new(label, shortcut, command));
        self.items.last_mut().unwrap()
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub(crate) fn len(&self) -> usize {
        self.items.len()
    }

    /// Put a part of its own in the place of some rows. The cursor goes along with
    /// its row. Nothing is selected if that row is gone or disabled, so that the
    /// same key never runs another command. A submenu stays open if its row does
    /// not move and its selected command remains.
    pub(crate) fn replace(&mut self, old: Range<usize>, mut rows: Self) {
        let end = old.start + rows.len();
        let moved = |i: usize| {
            let after = i.checked_sub(old.end).map(|i| i + end);
            after.or((i < old.start).then_some(i))
        };
        let found = |i: usize| {
            let row = self.items[i].identity();
            let mut rows = rows.items.iter();
            Some(old.start + rows.position(|new| new.identity() == row)?)
        };
        let cursor = self.cursor.get();
        let cursor = cursor.and_then(|i| moved(i).or_else(|| found(i)));
        let open = self.open.get();
        let kept = open.filter(|i| old.contains(i) && found(*i) == Some(*i));
        self.open.set(kept.or_else(|| open.and_then(moved)));
        if let Some(i) = kept
            && let Some(mut menu) = self.items[i].submenu.take()
            && let Some(new) = &mut rows.items[i - old.start].submenu
        {
            std::mem::swap(new, &mut menu);
            let entered = new.entered();
            new.replace(0..new.len(), *menu);
            if entered && !new.entered() {
                self.open.set(None);
            }
        }
        self.items.splice(old.clone(), rows.items);
        for i in [old.start, end] {
            if let Some(row) = self.items.get_mut(i) {
                row.divider = i > 0;
            }
        }
        let cursor = cursor.filter(|i| self.items[*i].enabled());
        if cursor != self.cursor.replace(cursor)
            && let Some(i) = cursor
        {
            self.scroll.scroll_to_item(i);
        }
    }

    pub(crate) fn contains(&self, at: Point<Pixels>) -> bool {
        self.scroll.bounds().contains(&at)
    }

    /// Whether the arrow keys are in the list.
    pub(crate) fn entered(&self) -> bool {
        self.cursor.get().is_some()
    }

    /// Submenus open one level deep.
    pub(crate) fn submenu(
        &mut self,
        label: impl Into<SharedString>,
        rows: Actions<C>,
    ) -> &mut Item<C> {
        let item = self.push(label, "", None);
        item.submenu = Some(Box::new(rows));
        item
    }

    /// Change every command, also those of submenus.
    pub(crate) fn commands_mut(&mut self, change: &mut impl FnMut(&mut C)) {
        for item in &mut self.items {
            if let Some(command) = &mut item.command {
                change(command);
            }
            if let Some(menu) = &mut item.submenu {
                menu.commands_mut(change);
            }
        }
    }

    fn opened(&self) -> Option<(usize, &Self)> {
        let i = self.open.get()?;
        Some((i, self.items.get(i)?.submenu.as_deref()?))
    }

    /// Whether the key opens the submenu of the row with the cursor, or belongs
    /// to one that the keys are in.
    pub(crate) fn submenu_key(&self, e: &KeyDownEvent) -> bool {
        let inner = self.opened();
        inner.is_some_and(|(_, menu)| menu.entered())
            || opens_submenu(e) && self.cursor.get().is_some_and(|i| self.enter(i).is_some())
    }

    /// Select the row and the first one of its submenu, which opens.
    fn enter(&self, i: usize) -> Option<impl Fn() + use<C>> {
        let menu = self.items[i].submenu.as_ref()?;
        let (cursor, open, inner) = (self.cursor.clone(), self.open.clone(), menu.cursor.clone());
        let first = step(&menu.items, None, "home");
        Some(move || {
            cursor.set(Some(i));
            inner.set(first);
            open.set(Some(i));
        })
    }

    /// The same as `in_submenu` for what is drawn now.
    fn submenu_area(&self) -> impl Fn(Point<Pixels>) -> bool + use<C> {
        let menu = self.opened().map(|(_, menu)| menu.scroll.clone());
        move |at| {
            menu.as_ref()
                .is_some_and(|menu| menu.bounds().contains(&at))
        }
    }

    /// The submenu lies outside the panel but belongs to it.
    pub(crate) fn in_submenu(&self, at: Point<Pixels>) -> bool {
        self.opened()
            .is_some_and(|(_, menu)| menu.scroll.bounds().contains(&at))
    }

    pub(crate) fn group(&mut self, items: impl IntoIterator<Item = Entry<C>>) {
        let mut divider = !self.items.is_empty();
        for (label, key, command) in items {
            self.push(tr(label), shortcut(key), command).divider = divider;
            divider = false;
        }
    }

    // Only the outer Some closes the menu. Escape dismisses without a command.
    pub(crate) fn key(&mut self, e: &KeyDownEvent) -> Option<Option<C>> {
        let key = e.keystroke.key.as_str();
        if e.is_held && !matches!(key, "up" | "down") {
            return None;
        }
        let plain = e.keystroke.modifiers == gpui::Modifiers::default();
        if let Some(i) = self.open.get()
            && let Some(menu) = &mut self.items[i].submenu
            && menu.entered()
        {
            if plain && matches!(key, "left" | "escape") {
                self.open.set(None);
                return None;
            }
            return menu.key(e);
        }
        if let Some(i) = self.cursor.get()
            && (opens_submenu(e) || plain && key == "enter" && self.items[i].command.is_none())
            && let Some(enter) = self.enter(i)
        {
            enter();
            return None;
        }
        if plain
            && key == "enter"
            && let Some(i) = self.cursor.get()
        {
            return Some(self.items[i].command.clone());
        }
        // AltGr is Ctrl and Alt on Windows. A letter must not run a command.
        if !types_with_alt_gr(e)
            && let Some(item) = self
                .items
                .iter()
                .find(|item| item.command.is_some() && matches(&e.keystroke, &item.shortcut))
        {
            return item.command.clone().map(Some);
        }
        if !plain {
            return None;
        }
        match key {
            "escape" => return Some(None),
            "up" | "down" | "home" | "end" => {
                self.open.set(None);
                self.cursor.set(step(&self.items, self.cursor.get(), key));
                if let Some(i) = self.cursor.get() {
                    self.scroll.scroll_to_item(i);
                }
            }
            _ => (),
        }
        None
    }

    /// Whether paths leave room for the check of another row, so that all of
    /// them end at the same place.
    fn spares_checks(&self) -> bool {
        let mut paths = self.items.iter().filter(|item| item.path.is_some());
        paths.any(|item| item.checked)
    }

    fn widest(cx: &App) -> Pixels {
        crate::theme::ui_width(cx, 460.)
    }

    /// The usual width, or more for longer labels up to a limit.
    fn fitting_width(&self, cx: &App) -> Pixels {
        let size = crate::theme::ui_text(cx);
        let text = cx.text_system();
        let font = text.resolve_font(&crate::fonts::Face::Interface.current(cx));
        let measure = |label: &str| {
            let advance = |c| text.advance(font, size, c).map_or(size, |a| a.width);
            label.chars().map(advance).fold(px(0.), |sum, w| sum + w)
        };
        let spares_checks = self.spares_checks();
        let widest = self.items.iter().map(|item| {
            let marks = [
                item.dot.is_some() || item.logo.is_some(),
                item.checked || spares_checks && item.path.is_some(),
                item.submenu.is_some(),
            ];
            let marks = marks.into_iter().filter(|shown| *shown).count();
            // The padding of row and panel, the gap before the keys and the icons.
            let path = item.path.as_ref();
            let path = path.map_or(px(0.), |path| measure(path) + PATH_GAP);
            measure(&item.label) + path + measure(&item.keys()) + px(48. + 26. * marks as f32)
        });
        let limit = Self::widest(cx);
        widest
            .fold(px(0.), Pixels::max)
            .min(limit)
            .max(px(self.width))
    }

    /// A menu at the pointer.
    pub(crate) fn render<T: 'static>(
        &self,
        cx: &Context<T>,
        apply: fn(&mut T, Option<C>, &mut Window, &mut Context<T>),
    ) -> impl IntoElement + use<T, C> {
        self.render_focused(None, cx, apply)
    }

    /// A menu that takes over the keys of `focus`, so that assistive
    /// technology follows its cursor.
    pub(crate) fn render_focused<T: 'static>(
        &self,
        focus: Option<&FocusHandle>,
        cx: &Context<T>,
        apply: fn(&mut T, Option<C>, &mut Window, &mut Context<T>),
    ) -> impl IntoElement + use<T, C> {
        let in_submenu = self.submenu_area();
        let panel = self
            .panel("edit-menu", false, focus, cx, apply)
            .on_mouse_down_out(cx.listener(move |v, e: &MouseDownEvent, w, cx| {
                if !in_submenu(e.position) {
                    apply(v, None, w, cx);
                }
            }));
        div().absolute().child(
            deferred(
                anchored()
                    .position(self.position)
                    .snap_to_window_with_margin(MENU_MARGIN)
                    .child(Panel {
                        panel,
                        width: self.fitting_width(cx),
                        scroll: self.scroll.clone(),
                    }),
            )
            .priority(4),
        )
    }

    /// A menu of a control that keeps the keyboard, such as a text field. A
    /// click into the control does not close it. A long list sets its height and
    /// is as wide as possible, since measuring every row takes time.
    pub(crate) fn render_beside<T: 'static>(
        &self,
        control: Bounds<Pixels>,
        height: Option<Pixels>,
        cx: &Context<T>,
        apply: fn(&mut T, Option<C>, &mut Window, &mut Context<T>),
    ) -> impl IntoElement + use<T, C> {
        let in_submenu = self.submenu_area();
        let panel = self
            .panel("edit-menu", false, None, cx, apply)
            .on_mouse_down_out(cx.listener(move |v, e: &MouseDownEvent, w, cx| {
                let in_control = e.button == MouseButton::Left && control.contains(&e.position);
                if !in_control && !in_submenu(e.position) {
                    apply(v, None, w, cx);
                }
            }));
        deferred(Beside {
            height,
            panel: Panel {
                panel,
                width: height.map_or_else(|| self.fitting_width(cx), |_| Self::widest(cx)),
                scroll: self.scroll.clone(),
            },
            control,
        })
        .with_priority(4)
    }

    /// The rows alone, for a menu that belongs to a button. Long labels wrap,
    /// since the pane may be narrower than they are.
    pub(crate) fn rows<T: 'static>(
        &self,
        cx: &Context<T>,
        apply: fn(&mut T, Option<C>, &mut Window, &mut Context<T>),
    ) -> Stateful<Div> {
        self.panel("toolbar-menu", true, None, cx, apply)
            .track_scroll(&self.scroll)
            .child(Mark)
    }

    fn panel<T: 'static>(
        &self,
        id: impl Into<ElementId>,
        wrap: bool,
        focus: Option<&FocusHandle>,
        cx: &Context<T>,
        apply: fn(&mut T, Option<C>, &mut Window, &mut Context<T>),
    ) -> Stateful<Div> {
        let ui = Theme::get(cx).ui();
        let error = Theme::get(cx).ui_on(Color(ui.popup)).error;
        let mut panel = popup(cx)
            .id(id)
            .role(Role::Menu)
            .aria_size_of_set(self.items.len())
            .occlude();
        let opened = self.opened();
        // The row with the cursor lies in the submenu once the keys went there.
        let inner = opened.is_some_and(|(_, menu)| menu.entered());
        if let Some(focus) = focus.filter(|_| !inner) {
            panel = panel.track_focus(focus);
        }
        let bounds = opened.map(|(_, menu)| menu.scroll.clone());
        let spares_checks = self.spares_checks();
        let hovers = |item: &Item<C>| item.submenu.is_some() && item.command.is_none();
        let submenus = self.items.iter().any(hovers);
        // Only rows near the cursor or the visible part need their text.
        let top = (-self.scroll.offset().y / px(32.)) as usize;
        let reach = (self.scroll.bounds().size.height / px(32.)) as usize + 20;
        let near = |i: usize| {
            [Some(top), self.cursor.get()]
                .iter()
                .flatten()
                .any(|at| i.abs_diff(*at) < reach)
        };
        // A press belongs to its row, also if another one is there at the release.
        let mut same = HashMap::<_, usize>::new();
        for (i, item) in self.items.iter().enumerate() {
            let identity = item.identity();
            let nth = same.entry(identity.clone()).or_default();
            *nth += 1;
            if !wrap && !near(i) {
                let height = if item.divider { 41. } else { 32. };
                panel = panel.child(div().flex_none().h(px(height)));
                continue;
            }
            let name = item.full.as_ref().unwrap_or(&item.label).clone();
            let row = menu_row(
                item.text(ui.muted),
                item.keys().into(),
                self.cursor.get() == Some(i) || opened.is_some_and(|(row, _)| row == i),
                item.enabled(),
                wrap,
                item.dot
                    .map(|color| {
                        div()
                            .flex_none()
                            .text_color(color)
                            .child(crate::icon!("circle-fill", 11.))
                    })
                    .or_else(|| {
                        let logo = item.logo.as_ref()?;
                        let mark = crate::icons::agent_mark(logo, 18.);
                        Some(mark.unwrap_or_else(|| crate::icon!("bot", 18.)))
                    }),
                cx,
            )
            .id(ElementId::named_usize(identity.clone(), *nth))
            .role(Role::MenuItem)
            .aria_label(name.clone())
            .aria_position_in_set(i)
            // An item without a command tells why it cannot run or is only text.
            .when(!item.enabled(), |s| {
                s.a11y_synthetic_children(|node| node.parent_node().set_disabled())
            })
            .when_some(item.full.clone(), |s, full| {
                s.tooltip(crate::tabs::menu_tip(full))
            })
            .map(|s| match (self.cursor.get() == Some(i), focus) {
                (true, Some(_)) => s.aria_active_descendant(),
                (current, _) => s.said_when(current, name),
            })
            .when(item.checked, |s| s.aria_toggled(Toggled::True))
            .when(item.submenu.is_some(), |s| {
                s.aria_expanded(opened.is_some_and(|(row, _)| row == i))
            })
            .when(item.danger, |s| s.text_color(rgb(error)))
            .when(item.gone, |s| s.text_color(rgb(ui.muted)))
            .when(item.checked, |s| s.child(crate::icon!("check", 15.).ml_2()))
            .when(spares_checks && item.path.is_some() && !item.checked, |s| {
                s.child(div().flex_none().w(px(15.)).ml_2())
            })
            .when_some(item.command.clone(), |s, action| {
                s.on_click(cx.listener(move |v, _, w, cx| apply(v, Some(action.clone()), w, cx)))
            })
            .when_some(self.enter(i).filter(|_| !hovers(item)), |s, enter| {
                s.on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |_, _, w, cx| {
                        w.prevent_default();
                        cx.stop_propagation();
                        enter();
                        cx.notify();
                    }),
                )
            })
            .when(hovers(item), |s| {
                let open = self.open.clone();
                s.child(crate::icon!("chevron-right", 14.).ml_2())
                    .on_click(cx.listener(move |_, _, _, cx| {
                        open.set(Some(i));
                        cx.notify();
                    }))
            })
            .when(submenus, |s| {
                let next = hovers(item).then_some(i);
                let open = self.open.clone();
                let pointer = self.pointer.clone();
                let bounds = bounds.clone();
                s.on_mouse_move(cx.listener(move |_, e: &gpui::MouseMoveEvent, _, cx| {
                    let last = pointer.replace(e.position);
                    let on_its_way = bounds
                        .as_ref()
                        .is_some_and(|menu| heading_to(menu.bounds(), last, e.position));
                    if open.get() != next && !on_its_way {
                        open.set(next);
                        cx.notify();
                    }
                }))
            });
            let flyout = item
                .submenu
                .as_ref()
                .filter(|_| opened.is_some_and(|(row, _)| row == i));
            // The divider belongs to the following row, so keyboard and scroll
            // indexes always refer to commands, never to the separators.
            panel = panel.child(
                div()
                    .flex_none()
                    .when(item.divider, |s| {
                        s.child(div().h(px(1.)).my(px(4.)).mx_2().bg(rgb(ui.border)))
                    })
                    .child(row)
                    .children(flyout.map(|menu| {
                        deferred(Flyout {
                            panel: Panel {
                                panel: menu.panel(
                                    // Another row has the same commands.
                                    format!("submenu {identity}"),
                                    false,
                                    focus.filter(|_| inner),
                                    cx,
                                    apply,
                                ),
                                width: menu.fitting_width(cx),
                                scroll: menu.scroll.clone(),
                            },
                            parent: self.scroll.clone(),
                            row: i,
                        })
                        .priority(5)
                    })),
            );
        }
        panel
    }
}

impl<C> Item<C> {
    fn new(
        label: impl Into<SharedString>,
        shortcut: impl Into<SharedString>,
        command: Option<C>,
    ) -> Self {
        Self {
            label: label.into(),
            path: None,
            full: None,
            shortcut: shortcut.into(),
            command,
            submenu: None,
            divider: false,
            checked: false,
            danger: false,
            target: None,
            gone: false,
            dot: None,
            logo: None,
        }
    }

    fn identity(&self) -> String {
        match &self.target {
            Some(path) => path.to_string_lossy().into_owned(),
            None => format!("{}\n{}", self.label, self.full.as_deref().unwrap_or("")),
        }
    }

    fn enabled(&self) -> bool {
        self.command.is_some() || self.submenu.is_some()
    }

    fn text(&self, muted: u32) -> AnyElement {
        let Some(path) = &self.path else {
            return self.label.clone().into_any_element();
        };
        div()
            .flex()
            .gap(PATH_GAP)
            .child(
                crate::tabs::path_end(self.label.clone())
                    .flex_none()
                    .max_w_full(),
            )
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .justify_end()
                    .when(!self.label.is_empty(), |s| s.text_color(rgb(muted)))
                    // A shortened path is a little narrower than its place.
                    .child(crate::tabs::path_end(path.clone()).text_right()),
            )
            .into_any_element()
    }

    fn keys(&self) -> String {
        match self.shortcut.as_ref() {
            "Delete" => key_name(tr("DELETE")),
            "Enter" => key_name(tr("ENTER")),
            key => tr(key).to_owned(),
        }
    }
}

fn opens_submenu(e: &KeyDownEvent) -> bool {
    let (key, modifiers) = (e.keystroke.key.as_str(), e.keystroke.modifiers);
    modifiers == gpui::Modifiers::default() && matches!(key, "right" | "menu")
        || modifiers == gpui::Modifiers::shift() && key == "f10"
}

/// Move to the next enabled row and wrap around at either end.
fn step<C>(items: &[Item<C>], cursor: Option<usize>, key: &str) -> Option<usize> {
    let n = items.len();
    let forward = matches!(key, "down" | "home");
    let start = match key {
        "down" => cursor.map_or(0, |i| i + 1),
        "up" => cursor.unwrap_or(0) + n - 1,
        "home" => 0,
        _ => n - 1,
    };
    (0..n)
        .map(|d| (start + if forward { d } else { n - d }) % n)
        .find(|&i| items[i].enabled())
}
