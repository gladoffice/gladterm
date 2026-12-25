//! Find names in the file tree. Typing jumps to a name, and a filter hides the
//! names that do not contain its text.
use super::{Kind, UiColors, Views, tr};
use crate::{
    chat_view::{Draft, TextEdit},
    context_menu::matches_shortcut,
};
use gpui::{
    App, Bounds, Context, Div, ElementInputHandler, Entity, EntityInputHandler, FocusHandle,
    KeyDownEvent, Modifiers, Pixels, Point, ScrollStrategy, Subscription, UTF16Selection, Window,
    div, prelude::*, px, rgb,
};
use std::{
    ops::Range,
    path::PathBuf,
    time::{Duration, Instant},
};

pub(super) struct Filter {
    field: Entity<Draft>,
    /// In lower case, as the names are compared.
    text: String,
    /// The selected entry while the filter hides it, so that no command
    /// reaches it.
    pub(super) hidden: Option<PathBuf>,
    _typing: Subscription,
}

impl Filter {
    pub fn text(&self) -> &str {
        &self.text
    }
}

/// The start of a name, typed while the tree has the keyboard.
#[derive(Default)]
pub(super) struct Typed {
    text: String,
    last: Option<Instant>,
    /// An input method is composing. Its keys are not names yet.
    composing: bool,
}

impl Views {
    pub(super) fn filter_text(&self) -> &str {
        self.filter.as_ref().map_or("", Filter::text)
    }

    pub(super) fn matches_filter(&self, item: &super::Entry) -> bool {
        super::filename(&item.path)
            .to_lowercase()
            .contains(self.filter_text())
    }

    fn filter_field(&mut self, cx: &mut Context<Self>) -> Entity<Draft> {
        let filter = self.filter.get_or_insert_with(|| {
            let field = cx.new(|cx| Draft::pane_field(tr("Filter names"), cx));
            let typing = cx.observe(&field, |v, field, cx| {
                let field = field.read(cx);
                if field.composing() {
                    return;
                }
                let text = field.text().to_lowercase();
                if let Some(filter) = &mut v.filter
                    && filter.text != text
                {
                    filter.text = text;
                    v.rebuild_tree();
                    cx.notify();
                }
            });
            Filter {
                field,
                text: String::new(),
                hidden: None,
                _typing: typing,
            }
        });
        filter.field.clone()
    }

    pub(super) fn open_filter(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let field = self.filter_field(cx);
        w.focus(&field.read(cx).focus.clone(), cx);
        field.update(cx, |field, cx| field.edit(TextEdit::SelectAll, w, cx));
        cx.notify();
    }

    /// Filter without moving the focus. Empty text shows all names.
    pub(super) fn set_filter(&mut self, text: &str, w: &Window, cx: &mut Context<Self>) {
        if text.is_empty() && !self.filter_focused(w, cx) {
            self.remove_filter();
        } else {
            let field = self.filter_field(cx);
            field.update(cx, |field, cx| field.set_text(text.into(), cx));
            self.filter.as_mut().unwrap().text = text.to_lowercase();
            self.rebuild_tree();
        }
        cx.notify();
    }

    /// Also forget the entry that would return without the filter.
    pub(super) fn select_nothing(&mut self) {
        self.selection = None;
        self.multi.clear();
        if let Some(filter) = &mut self.filter {
            filter.hidden = None;
        }
    }

    /// Show all names before the filter goes, so that a hidden selection returns.
    fn remove_filter(&mut self) {
        if let Some(filter) = &mut self.filter {
            filter.text.clear();
        }
        self.rebuild_tree();
        self.filter = None;
    }

    fn close_filter(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.focus_tree(w, cx);
        self.remove_filter();
        self.show_selection();
        cx.notify();
    }

    fn focus_tree(&self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(focus) = &self.pane_focus {
            w.focus(focus, cx);
        }
    }

    pub(super) fn show_selection(&self) {
        if let Some(i) = self
            .tree
            .iter()
            .position(|(_, item)| Some(&item.path) == self.selection.as_ref())
        {
            self.scroll_to(i, ScrollStrategy::Center);
        }
    }

    /// Whether keys belong to a text field of Files or Git.
    pub(crate) fn writing(&self, w: &Window, cx: &App) -> bool {
        self.address_focused(w, cx) || self.filter_focused(w, cx) || self.message_focused(w, cx)
    }

    fn filter_focused(&self, w: &Window, cx: &App) -> bool {
        let filter = self.filter.as_ref();
        filter.is_some_and(|filter| filter.field.read(cx).focus.is_focused(w))
    }

    pub(super) fn filter_composing(&self, cx: &App) -> bool {
        let filter = self.filter.as_ref();
        filter.is_some_and(|filter| filter.field.read(cx).canceling_composition())
    }

    fn filter_key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        // On the bars only the keys that press a button come here.
        if self.filter_composing(cx)
            || e.prefer_character_input
            || crate::button::walking(w, cx)
        {
            return;
        }
        let plain = e.keystroke.modifiers == Modifiers::default();
        match e.keystroke.key.as_str() {
            _ if matches_shortcut(e, "Ctrl+F") => self.open_filter(w, cx),
            "escape" if plain => self.close_filter(w, cx),
            "enter" | "down" if plain => {
                self.focus_tree(w, cx);
                if !self
                    .tree
                    .iter()
                    .any(|(_, item)| Some(&item.path) == self.selection.as_ref())
                {
                    // Prefer a match over the folders that lead to it.
                    let found = self.tree.iter().find(|(_, item)| self.matches_filter(item));
                    self.selection = found.map(|(_, item)| item.path.clone());
                }
                self.show_selection();
                cx.notify();
            }
            _ => return,
        }
        cx.stop_propagation();
    }

    pub(super) fn filter_bar(&self, ui: UiColors, cx: &Context<Self>) -> Option<Div> {
        let filter = self.filter.as_ref()?;
        Some(
            div()
                .flex_none()
                .flex()
                .items_center()
                .gap_1()
                .px_2()
                .py_1()
                .border_b_1()
                .border_color(rgb(ui.border))
                .capture_key_down(cx.listener(Self::filter_key))
                .child(crate::icon!("funnel", 14.).text_color(rgb(ui.muted)))
                .child(div().flex_1().min_w_0().child(filter.field.clone()))
                .child(
                    super::browser::tool("Clear filter", crate::icon!("x", 14.), ui)
                        .on_click(cx.listener(|v, _, w, cx| v.close_filter(w, cx))),
                ),
        )
    }

    /// Letters reach the tree as text, so that input methods can write names.
    pub(super) fn name_input(&self, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        let focus: FocusHandle = self.pane_focus.clone()?;
        let entity = cx.entity();
        (self.kind == Kind::Files).then(|| {
            gpui::canvas(
                |_, _, _| (),
                move |bounds, _, w, cx| {
                    w.handle_input(&focus, ElementInputHandler::new(bounds, entity), cx);
                },
            )
            .absolute()
            .left_0()
            .bottom_0()
            .size(px(1.))
        })
    }

    fn jump(&mut self, text: &str, cx: &mut Context<Self>) {
        let now = Instant::now();
        let typed = &mut self.typed;
        if typed
            .last
            .is_none_or(|last| now - last > Duration::from_secs(1))
        {
            typed.text.clear();
        }
        if typed.text.is_empty() && text.trim().is_empty() {
            return;
        }
        typed.last = Some(now);
        typed.text.push_str(&text.to_lowercase());
        let selected = self
            .tree
            .iter()
            .position(|(_, item)| Some(&item.path) == self.selection.as_ref());
        let count = self.tree.len();
        let find = |prefix: &str, first: usize| {
            (0..count).map(|i| (first + i) % count).find(|&i| {
                let name = super::filename(&self.tree[i].1.path);
                name.to_lowercase().starts_with(prefix)
            })
        };
        let next = selected.map_or(0, |i| i + 1);
        // More letters refine the current name. The same letter again goes on
        // to the next name with it.
        let first = self.typed.text.chars().next().unwrap();
        let repeated = self.typed.text.chars().all(|c| c == first);
        let start = if self.typed.text == text.to_lowercase() {
            next
        } else {
            selected.unwrap_or(0)
        };
        let found = find(&self.typed.text, start)
            .or_else(|| repeated.then(|| find(first.encode_utf8(&mut [0; 4]), next))?);
        if let Some(i) = found {
            self.multi.clear();
            self.selection = Some(self.tree[i].1.path.clone());
            self.scroll_to(i, ScrollStrategy::Nearest);
            cx.notify();
        }
    }
}

/// The tree holds no text. It only takes what is typed.
impl EntityInputHandler for Views {
    fn text_for_range(
        &mut self,
        _: Range<usize>,
        _: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        None
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: 0..0,
            reversed: false,
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.typed.composing.then_some(0..0)
    }

    fn unmark_text(&mut self, _: &mut Window, _: &mut Context<Self>) {
        self.typed.composing = false;
    }

    /// Ctrl+V pastes files, never a name.
    fn paste(&mut self, _: gpui::ClipboardItem, _: &mut Window, _: &mut Context<Self>) {}

    fn replace_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.typed.composing = false;
        if !text.is_empty() && self.menu.is_none() {
            self.jump(text, cx);
        }
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        text: &str,
        _: Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) {
        self.typed.composing = !text.is_empty();
    }

    fn bounds_for_range(
        &mut self,
        _: Range<usize>,
        bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        Some(bounds)
    }

    fn character_index_for_point(
        &mut self,
        _: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        None
    }
}
