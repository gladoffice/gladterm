//! Search control labels in both languages without examining terminal contents.
use super::{CATALOG, Page, Section, SettingsWindow, Widget, page_of};
use crate::{
    agents::Kind,
    chat_view::{Draft, TextEdit},
    i18n::{shortcut, tr},
    platform::shortcuts::searchable,
    tabs::{preferences::Control, toolbar},
    theme::Theme,
};
use gladterm_control::Action as Cmd;
use gpui::{
    App, Context, Div, Entity, KeyDownEvent, Modifiers, MouseButton, Subscription, Window, div,
    prelude::*, px, rgb,
};

pub(super) struct Search {
    pub(super) input: Entity<Draft>,
    _subscription: Subscription,
}

enum Target {
    Section,
    Preference(Control, usize),
    AgentField(usize),
    Agent(Kind, usize),
    /// Its name, because opening the page can change the list.
    Host(String),
    Socket,
    Plugin(usize),
    Shortcut(Cmd),
}

pub(super) struct Hit {
    pub page: Page,
    control: Control,
    pub detail: String,
    score: u8,
    target: Target,
}

fn rank(query: &str, name: &str, context: &str) -> u8 {
    let name = name.to_lowercase();
    if name == query {
        return 6;
    }
    if name.starts_with(query) {
        return 5;
    }
    if name.contains(query) {
        return 4;
    }
    let words = context.to_lowercase();
    if words.split_whitespace().any(|w| w == query) {
        return 3;
    }
    if query
        .split_whitespace()
        .all(|q| words.contains(q) || name.contains(q))
    {
        // A field name plus an option outranks a matching installed font name.
        return if query
            .split_whitespace()
            .any(|q| name.split_whitespace().any(|word| word == q))
        {
            3
        } else {
            2
        };
    }
    0
}

impl Search {
    pub(super) fn new(cx: &mut Context<SettingsWindow>) -> Self {
        let input = cx.new(|cx| Draft::field("", "Search settings", cx).localized());
        let sub = cx.observe(&input, |s, _, cx| {
            s.editor.scroll_top();
            if s.filtering(cx) {
                s.hosts.stop_pairing(cx);
            }
            cx.notify();
        });
        Self {
            input,
            _subscription: sub,
        }
    }
    pub(super) fn reset(&self, cx: &mut Context<SettingsWindow>) {
        if !self.input.read(cx).text().is_empty() {
            self.input
                .update(cx, |field, cx| field.set_text(String::new(), cx));
        }
    }
    fn clear(&self, w: &mut Window, cx: &mut Context<SettingsWindow>) {
        self.input
            .update(cx, |field, cx| field.set_text(String::new(), cx));
        w.focus(&self.input.read(cx).focus.clone(), cx);
    }
}

impl SettingsWindow {
    pub(in crate::tabs) fn filtering(&self, cx: &App) -> bool {
        !self.search.input.read(cx).text().trim().is_empty()
    }

    pub(super) fn hits(&self, cx: &App) -> Vec<Hit> {
        let q = self.search.input.read(cx).text().trim().to_lowercase();
        let mut hits = Vec::new();
        if q.is_empty() {
            return hits;
        }
        for section in &CATALOG.pages {
            let page = section.id;
            let heading = &section.title;
            for (control, i) in section.fields().filter(|(id, _)| id.available()) {
                let spec = control.spec();
                let mut context = format!(
                    "{} {} {} {} {} {} {} {}",
                    heading,
                    tr(heading),
                    spec.keywords,
                    spec.value,
                    spec.description,
                    tr(&spec.description),
                    section.heading(i),
                    tr(section.heading(i))
                );
                let role = control
                    .font_role()
                    .map(|role| &Control::Font.spec().options[role as usize]);
                if let Some(role) = role {
                    context.push_str(&format!(" {role} {}", tr(role)));
                }
                let context = searchable(context);
                let mut add = |name: &str, extra: &str, target: Target| {
                    let local = tr(name);
                    let score = rank(&q, name, extra).max(rank(&q, local, extra));
                    if score != 0 {
                        hits.push(Hit {
                            page,
                            score,
                            control,
                            detail: match role {
                                Some(role) => {
                                    format!("{} · {local}", tr(role))
                                }
                                _ => local.to_owned(),
                            },
                            target,
                        });
                    }
                };
                let focus = Target::Preference(control, i);
                match spec.widget {
                    Widget::About => {
                        let text = format!(
                            "{context} {} {} {}",
                            tr("Homepage"),
                            tr("Documentation"),
                            env!("CARGO_PKG_VERSION")
                        );
                        add(&spec.title, &text, Target::Section);
                    }
                    Widget::Acp
                    | Widget::Hosts
                    | Widget::Plugins
                    | Widget::Shortcuts
                    | Widget::Indexes => {
                        add(&spec.title, &context, Target::Section);
                        for (index, part) in spec.parts.iter().enumerate() {
                            let (alt, target) = match (spec.widget, index) {
                                (Widget::Acp, 0..=4) => (
                                    [
                                        "identifier",
                                        "display name",
                                        "command program path executable 命令 可执行文件",
                                        "arguments 参数",
                                        "logo icon 图标",
                                    ][index],
                                    Target::AgentField(index),
                                ),
                                (Widget::Hosts, 5) => ("socket 套接字", Target::Socket),
                                _ => ("", Target::Section),
                            };
                            add(part, alt, target);
                        }
                        match spec.widget {
                            Widget::Indexes => {}
                            Widget::Acp => {
                                for kind in Kind::ALL {
                                    for (i, agent) in kind.entries().iter().enumerate() {
                                        let name = kind.label(&agent.name);
                                        add(&name, &agent.program, Target::Agent(kind, i));
                                    }
                                }
                            }
                            Widget::Hosts => {
                                for host in &self.hosts.profiles {
                                    add(
                                        &host.target,
                                        &host.socket,
                                        Target::Host(host.target.clone()),
                                    );
                                }
                            }
                            Widget::Plugins => {
                                if let Some(p) = &self.plugins {
                                    for (i, (_, file)) in p.files.iter().enumerate() {
                                        add(
                                            file.rsplit('/').next().unwrap(),
                                            file,
                                            Target::Plugin(i),
                                        );
                                    }
                                }
                            }
                            Widget::Shortcuts => {
                                for spec in Cmd::ALL
                                    .iter()
                                    .filter(|s| crate::platform::unsupported(s.action).is_none())
                                {
                                    add(
                                        spec.title,
                                        &format!(
                                            "{} {} {} {} {} {}",
                                            spec.action.id(),
                                            self.keys.search_text(spec.action, 1),
                                            spec.group,
                                            tr(spec.group),
                                            spec.detail,
                                            tr(spec.detail)
                                        ),
                                        Target::Shortcut(spec.action),
                                    );
                                }
                            }
                            _ => unreachable!(),
                        }
                    }
                    _ => {
                        let mut text = context;
                        for option in spec.parts.iter().chain(&spec.options) {
                            text.push_str(&format!(" {option} {}", tr(option)));
                        }
                        if self.editor.theme_match(control, &q)
                            || (control == Control::Font && self.editor.font_match(&q))
                            || (control == Control::Language
                                && !crate::i18n::Language::search(&q).is_empty())
                        {
                            text.push_str(&format!(" {q}"));
                        }
                        add(&spec.title, &text, focus);
                    }
                }
            }
        }
        hits.sort_by_key(|h| std::cmp::Reverse(h.score));
        hits
    }

    pub(super) fn results(&self, card: Div, hits: Vec<Hit>, cx: &Context<Self>) -> Div {
        let ui = Theme::get(cx).ui();
        let mut body = self.editor.scroll_page();
        if hits.is_empty() {
            return card.child(
                div()
                    .text_color(rgb(ui.muted))
                    .child(crate::speech::news(tr("No matches. Try a shorter search."))),
            );
        }
        let editable = hits
            .iter()
            .any(|h| matches!(h.target, Target::Preference(..)));
        for (i, hit) in hits.into_iter().enumerate() {
            let control = hit.control;
            let preference = matches!(hit.target, Target::Preference(..));
            let spec = control.spec();
            let title = format!("{}  /  {}", tr(&Section::of(hit.page).title), hit.detail);
            let jump = crate::button::button(("match", i), title.clone())
                .flex()
                .items_center()
                .gap_1()
                .text_color(rgb(ui.link))
                .text_size(crate::theme::ui_text(cx))
                .hover(|s| s.underline())
                .child(div().min_w_0().truncate().child(title))
                .child(crate::icon!("chevron-right", 15.))
                .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                .on_click(cx.listener(move |s, _, w, cx| s.reveal(&hit, w, cx)));
            let mut line = div()
                .id(("found", i))
                .flex()
                .flex_col()
                .gap_1()
                .child(jump)
                .child(
                    div()
                        .text_size(crate::theme::ui_text(cx))
                        .text_color(rgb(ui.muted))
                        .child(crate::speech::text(tr(&spec.description))),
                );
            if preference {
                let editor = self.editor.widget(control, true, cx);
                line = line.child(div().flex().mt_1().child(editor));
            }
            body = body.child(line.py_3().border_b_1().border_color(rgb(ui.border)));
        }
        if editable {
            self.editor.frame(card, body, None, cx)
        } else {
            card.child(body.flex_1())
                .children(crate::scrollbar::vertical(self.editor.scroll_handle(), cx))
        }
    }

    fn reveal(&mut self, hit: &Hit, w: &mut Window, cx: &mut Context<Self>) {
        self.select(hit.page, w, cx);
        if self.page != hit.page
            || self.editor.composing(cx)
            || self.hosts.composing(cx)
            || !self.shortcuts.can_navigate(cx)
        {
            return;
        }
        match hit.target {
            Target::Section => {}
            Target::Preference(c, i) => self.focus_preference((c, i), w, cx),
            Target::AgentField(i) => self.focus_agent_field(i, w, cx),
            Target::Agent(kind, i) => self.reveal_agent(kind, i, w, cx),
            Target::Socket => self.hosts.focus_socket(w, cx),
            Target::Host(ref target) => self.hosts.reveal(target),
            Target::Plugin(i) => {
                if let Some(p) = self.plugins.as_mut() {
                    p.select(i);
                }
            }
            Target::Shortcut(cmd) => self.search_shortcut(cmd, cx),
        }
        cx.notify();
    }

    fn submit_search(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if !self.search.input.read(cx).composing()
            && let Some(hit) = self.hits(cx).first()
        {
            self.reveal(hit, w, cx);
        }
    }

    pub(super) fn filter_key(
        &mut self,
        e: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let input = self.search.input.read(cx);
        let k = &e.keystroke;
        if k.modifiers == Modifiers::secondary_key(cx) && k.key == "f" {
            if !self.editor.composing(cx) && !self.hosts.composing(cx) {
                w.focus(&input.focus.clone(), cx);
                self.search
                    .input
                    .update(cx, |d, cx| d.edit(TextEdit::SelectAll, w, cx));
            }
            cx.stop_propagation();
            return true;
        }
        if input.composing() {
            return true;
        }
        if k.modifiers == Modifiers::secondary_key(cx) && k.key == "s" {
            if !self.filtering(cx) {
                return false;
            }
            self.finish_preferences(true, w, cx);
            cx.stop_propagation();
            return true;
        }
        // Keep page navigation available while the search field has focus.
        if !input.focus.is_focused(w)
            || (k.modifiers.control && k.key == "tab")
            || (k.modifiers == Modifiers::secondary_key(cx)
                && matches!(k.key.as_bytes(), [b'0'..=b'9']))
            || (self.keys.pressed(e).and_then(page_of).is_some()
                && !crate::platform::input::types_character(e, cx))
        {
            return false;
        }
        if !e.prefer_character_input && k.modifiers == Modifiers::default() {
            match k.key.as_str() {
                "enter" | "tab" if !e.is_held => self.submit_search(w, cx),
                "enter" | "tab" => {}
                "escape" if !input.text().is_empty() => self.search.clear(w, cx),
                "escape" => self.close(w, cx),
                _ => return true,
            }
            cx.stop_propagation();
        }
        true
    }

    pub(super) fn search_box(&self, cx: &Context<Self>) -> Div {
        let ui = Theme::get(cx).ui();
        let button = |name: &'static str| {
            crate::button::button(name, tr(name))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .size(px(26.))
                .rounded_md()
                .hover(|s| s.bg(rgb(ui.hover)))
                .text_color(rgb(ui.link))
                .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
        };
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap_1()
            .mb_2()
            .child(div().flex_1().min_w_0().child(self.search.input.clone()))
            .when(!self.search.input.read(cx).text().is_empty(), |r| {
                r.child(
                    button("Clear")
                        .child(crate::icon!("x", 15.))
                        .on_click(cx.listener(|s, _, w, cx| s.search.clear(w, cx))),
                )
            })
            .child(
                button("Search settings")
                    .tooltip(toolbar::tip(format!(
                        "{}    {}",
                        tr("Search settings"),
                        shortcut("Ctrl+F")
                    )))
                    .child(crate::icons::search().text_color(rgb(ui.link)))
                    .on_click(cx.listener(|s, _, w, cx| s.submit_search(w, cx))),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_label_beats_partial_and_keyword_matches() {
        assert!(rank("font", "Font", "") > rank("font", "Fonts & layout", ""));
        assert!(rank("font", "Font name", "") > rank("font", "Ligatures", "font"));
        assert!(rank("chat width", "Width", "Chat") > 0);
        assert!(rank("cjk kr", "CJK form", "KR") > rank("cjk kr", "Font name", "Noto Sans CJK KR"));
        assert!(rank("字体", "字体与布局", "") > 0);
        assert_eq!(rank("chat width", "Width", "Terminal"), 0);
    }
}
