//! Tab names, renaming and the shared search header.
use super::{
    Client, Group, Panel, Tabs,
    docks::Item,
    find::Scope,
    layout::{Axis, Tile},
};
use crate::{
    chat_view::{Draft, TextEdit},
    i18n::tr,
    theme::{Theme, ui_text},
};
use gpui::{
    App, Context, Div, Entity, FontWeight, KeyDownEvent, Modifiers, MouseButton, Role, Window, div,
    prelude::*, px, rgb,
};

use gladterm_control::Action as Cmd;

pub(super) const SEARCH: [(Cmd, &str); 5] = [
    (Cmd::Search, "Terminal"),
    (Cmd::FileSearch, "File"),
    (Cmd::HistorySearch, "AI conversations"),
    (Cmd::Palette, "Commands"),
    (Cmd::Help, "Help"),
];

pub(super) struct Titles {
    pub(super) input: Entity<Draft>,
    rename: usize,
    _subscription: gpui::Subscription,
}

impl Titles {
    fn valid(&self, cx: &App) -> bool {
        let name = self.input.read(cx).text().trim();
        name.is_empty() || crate::worker::caption(name, 80)
    }
}

pub(super) enum Header<'a> {
    Terminal(&'a Client),
    Tool(&'a Item, &'a App),
}

impl Header<'_> {
    pub(super) fn base_title(&self) -> String {
        match self {
            Self::Tool(item, cx) => item.caption(cx),
            Self::Terminal(page) => {
                let name = page
                    .chat
                    .as_ref()
                    .map_or("PTY", |chat| chat.harness.title.as_str());
                format!("{name} {}", page.view.id)
            }
        }
    }

    fn with_host(&self, title: String) -> String {
        if let Self::Terminal(page) = self
            && let Some(host) = page.route.host()
        {
            return format!("{title} · {}", host.target);
        }
        title
    }

    pub(super) fn default_title(&self) -> String {
        self.with_host(self.base_title())
    }

    pub(super) fn tab_title(&self, group: &Group) -> String {
        self.with_host(group.name.clone().unwrap_or_else(|| self.base_title()))
    }

    pub(super) fn pane_mark(&self) -> Div {
        let mark = div().flex_none();
        match self {
            Self::Tool(item, _) => mark.child(item.icon(18.)),
            Self::Terminal(page) => match &page.chat {
                Some(chat) => mark.child(chat.harness.mark(19.)),
                None => mark.child(crate::icon!("terminal", 18.)),
            },
        }
    }

    pub(super) fn tab_mark(&self, group: &Group) -> Div {
        if let Self::Terminal(page) = self
            && page.chat.is_none()
            && let Tile::Split { axis, .. } = group.tree
        {
            return div().flex_none().child(match axis {
                Axis::Across => crate::icon!("columns-2", 18.),
                Axis::Down => crate::icon!("rows-2", 18.),
            });
        }
        self.pane_mark()
    }
}

impl Tabs {
    pub(super) fn view_header<'a>(&'a self, key: u64, cx: &'a App) -> Header<'a> {
        match self.tools.get(&key) {
            Some(item) => Header::Tool(item, cx),
            None => Header::Terminal(self.pages[self.index(key)].1.read(cx)),
        }
    }

    fn search_input(&self) -> Option<(Cmd, &Entity<Draft>)> {
        match self.panel.as_ref()? {
            Panel::Find(f) if !f.chat => Some((Cmd::Search, &f.input)),
            Panel::Project(p) if p.can_switch() => Some((p.action(), &p.input)),
            Panel::Commands(p) => Some((p.mode, &p.input)),
            _ => None,
        }
    }

    pub(super) fn open_search(&mut self, mode: Cmd, w: &mut Window, cx: &mut Context<Self>) {
        if let Some((current, input)) = self.search_input()
            && (current == mode || input.read(cx).composing())
        {
            return;
        }
        match mode {
            Cmd::FileSearch | Cmd::HistorySearch => self.open_project(mode, None, w, cx),
            Cmd::Search => self.open_find(false, None, Scope::All, w, cx),
            Cmd::Palette | Cmd::Help => self.open_palette(mode, w, cx),
            _ => unreachable!(),
        }
    }

    pub(super) fn search_tab_key(
        &mut self,
        event: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some((current, input)) = self.search_input() else {
            return false;
        };
        if !w.is_window_active() || event.prefer_character_input || input.read(cx).composing() {
            return false;
        }
        let k = &event.keystroke;
        let reverse = k.modifiers == (Modifiers::control() | Modifiers::shift());
        if k.key != "tab" || !(k.modifiers == Modifiers::control() || reverse) {
            return false;
        }
        if !event.is_held {
            let i = SEARCH
                .iter()
                .position(|&(mode, _)| mode == current)
                .unwrap();
            let step = if reverse { SEARCH.len() - 1 } else { 1 };
            self.open_search(SEARCH[(i + step) % SEARCH.len()].0, w, cx);
        }
        cx.stop_propagation();
        true
    }

    pub(super) fn search_header(&self, current: Cmd, count: String, cx: &Context<Self>) -> Div {
        let ui = Theme::get(cx).ui();
        let tabs = SEARCH.map(|(mode, label)| {
            let active = current == mode;
            div()
                .id(label)
                .role(Role::Tab)
                .aria_label(tr(label))
                .aria_selected(active)
                .min_w_0()
                .px_2()
                .py_1()
                .rounded_md()
                .text_size(ui_text(cx))
                .text_color(rgb(ui.muted))
                .tooltip(super::tip(format!(
                    "{}    {}",
                    tr(label),
                    self.keys.label(mode)
                )))
                .when(active, |s| {
                    s.bg(rgb(ui.selected))
                        .text_color(rgb(ui.link))
                        .font_weight(FontWeight::SEMIBOLD)
                })
                .when(!active, |s| {
                    s.cursor_pointer()
                        .hover(|s| s.bg(rgb(ui.hover)).text_color(rgb(ui.text)))
                        .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                        .on_click(cx.listener(move |t, _, w, cx| t.open_search(mode, w, cx)))
                })
                .child(div().truncate().child(tr(label)))
        });
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap_1()
            .child(
                crate::icons::search()
                    .size(px(17.))
                    .flex_none()
                    .text_color(rgb(ui.muted)),
            )
            .child(
                div()
                    .id("search-sections")
                    .role(Role::TabList)
                    .aria_label(tr("Search"))
                    .min_w_0()
                    .flex()
                    .gap_1()
                    .children(tabs),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_right()
                    .text_size(ui_text(cx))
                    .text_color(rgb(ui.muted))
                    .child(count),
            )
            .child(Self::panel_close(cx))
    }

    pub(super) fn tab_title(&self, index: usize, cx: &App) -> String {
        let group = &self.groups[index];
        self.view_header(group.selected, cx).tab_title(group)
    }

    pub(super) fn open_titles(&mut self, rename: usize, w: &mut Window, cx: &mut Context<Self>) {
        let input = cx.new(|cx| {
            let placeholder = self
                .view_header(self.groups[rename].selected, cx)
                .base_title();
            let mut field = Draft::field(tr("Tab"), placeholder, cx);
            if let Some(name) = &self.groups[rename].name {
                field.set_text(name.clone(), cx);
                field.edit(TextEdit::SelectAll, w, cx);
            }
            field
        });
        let focus = input.read(cx).focus.clone();
        let subscription = cx.observe(&input, |_, _, cx| cx.notify());
        self.present(
            Panel::Titles(Titles {
                input,
                rename,
                _subscription: subscription,
            }),
            w,
            cx,
        );
        w.focus(&focus, cx);
    }

    fn save_name(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(Panel::Titles(panel)) = &self.panel else {
            return;
        };
        let i = panel.rename;
        if panel.input.read(cx).composing() || !panel.valid(cx) {
            return;
        }
        let text = panel.input.read(cx).text().trim();
        self.groups[i].name = (!text.is_empty()).then(|| text.to_owned());
        self.show(w, cx);
    }

    pub(super) fn title_key(
        &mut self,
        event: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(Panel::Titles(panel)) = &mut self.panel else {
            return;
        };
        if !w.is_window_active() || panel.input.read(cx).composing() || event.prefer_character_input
        {
            return;
        }
        let key = &event.keystroke;
        if key.key == "enter" {
            cx.stop_propagation();
            if event.is_held || key.modifiers != Modifiers::default() {
                return;
            }
            self.save_name(w, cx);
        } else if key.key == "escape" && key.modifiers == Modifiers::default() {
            self.show(w, cx);
            cx.stop_propagation();
        }
    }

    pub(super) fn render_titles(&self, panel: &Titles, card: Div, cx: &Context<Self>) -> Div {
        let ui = Theme::get(cx).ui();
        let header = div().flex().gap_3().items_center();
        let title = div()
            .flex_1()
            .font_weight(FontWeight::SEMIBOLD)
            .text_size(ui_text(cx));
        let hint = || div().text_size(ui_text(cx)).text_color(rgb(ui.muted));
        let i = panel.rename;
        let button = |label| {
            super::picker::button(ui, label)
                .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
        };
        let valid = panel.valid(cx);
        card.child(
            header
                .child(title.child(tr("Rename tab")))
                .child(hint().child(self.view_header(self.groups[i].selected, cx).base_title()))
                .child(Self::panel_close(cx)),
        )
        .child(panel.input.clone())
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(
                    hint()
                        .flex_1()
                        .when(!valid, |s| s.text_color(rgb(ui.warning)))
                        .child(tr(if valid {
                            "Leave blank to restore the default name."
                        } else {
                            "Use one line of up to 80 characters."
                        })),
                )
                .child(button("Cancel").on_click(cx.listener(|tabs, _, w, cx| tabs.show(w, cx))))
                .child(
                    button("Save")
                        .when(!valid, |s| s.opacity(0.5).cursor_default())
                        .when(valid, |s| {
                            s.bg(rgb(ui.accent))
                                .text_color(rgb(ui.on_accent))
                                .hover(|s| s.bg(rgb(ui.accent_hover)))
                                .on_click(cx.listener(|tabs, _, w, cx| tabs.save_name(w, cx)))
                        }),
                ),
        )
    }
}
