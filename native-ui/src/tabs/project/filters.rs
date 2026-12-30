//! Which agents, senders, times and sessions a search of conversations covers.
use super::{Scope, Search, SearchWindow, Section, msg, shortcut, tr};
use crate::{
    button,
    chat_view::Draft,
    context_menu::Actions,
    history::{Agent, Filter, Period, Role as Sender},
    tabs::{search_window::search_field, tip},
    theme::Theme,
};
use gpui::{
    App, ClickEvent, Context, Div, Entity, FocusHandle, KeyDownEvent, Modifiers, MouseButton,
    Pixels, Point, Stateful, Window, div, prelude::*, px, rgb,
};
use serde::{Deserialize, Deserializer, Serialize, de::DeserializeOwned};

/// The default leaves nothing out.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(in crate::tabs) struct Filters {
    #[serde(deserialize_with = "known")]
    pub agent: Option<Agent>,
    #[serde(deserialize_with = "known")]
    pub sender: Option<Sender>,
    #[serde(deserialize_with = "known")]
    pub time: Period,
    /// As typed. The beginning of an ID is enough.
    pub session: String,
}

/// Another version can save other values. They leave nothing out.
fn known<'de, D: Deserializer<'de>, T: DeserializeOwned + Default>(d: D) -> Result<T, D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    Ok(serde_json::from_value(value).unwrap_or_default())
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Choice {
    Agent(Option<Agent>),
    Sender(Option<Sender>),
    Time(Period),
}

impl Choice {
    /// Every choice of the same menu. The first one leaves nothing out.
    fn all(self) -> Vec<Self> {
        match self {
            Self::Agent(_) => std::iter::once(None)
                .chain(Agent::ALL.map(Some))
                .map(Self::Agent)
                .collect(),
            Self::Sender(_) => std::iter::once(None)
                .chain(Sender::ALL.map(Some))
                .map(Self::Sender)
                .collect(),
            Self::Time(_) => Period::ALL.map(Self::Time).into(),
        }
    }

    fn active(self) -> bool {
        self != self.all()[0]
    }

    fn title(self) -> &'static str {
        match self {
            Self::Agent(_) => tr("Agent"),
            Self::Sender(_) => tr("Sender"),
            Self::Time(_) => tr("Time"),
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Agent(None) => tr("All agents"),
            Self::Agent(Some(agent)) => agent.title(),
            Self::Sender(None) => tr("All senders"),
            Self::Sender(Some(sender)) => sender_name(sender),
            Self::Time(period) => match period {
                Period::Any => tr("Any time"),
                Period::Today => tr("Today"),
                Period::Week => tr("Last 7 days"),
                Period::Month => tr("Last 30 days"),
                Period::Year => tr("Last 12 months"),
            },
        }
    }

    fn icon(self) -> Div {
        match self {
            Self::Agent(Some(agent)) => agent.detector().mark(16.),
            Self::Agent(None) => crate::icon!("bot", 16.),
            Self::Sender(_) => crate::icon!("circle-user-round", 16.),
            Self::Time(_) => crate::icon!("clock", 16.),
        }
    }
}

pub(super) fn sender_name(sender: Sender) -> &'static str {
    match sender {
        Sender::User => tr("User"),
        Sender::Assistant => tr("Assistant"),
    }
}

/// The controls in the order of the Tab key.
pub(super) struct Bar {
    pub session: Entity<Draft>,
    buttons: [FocusHandle; 3],
    menu: Option<(usize, Actions<Choice>)>,
}

impl Bar {
    pub fn new(session: &str, cx: &mut Context<SearchWindow>) -> Self {
        Self {
            session: search_field("Session ID", "Session ID", session, cx),
            buttons: std::array::from_fn(|_| cx.focus_handle()),
            menu: None,
        }
    }
}

impl Search {
    pub(super) fn set_filters(&mut self, filters: Filters, cx: &mut Context<SearchWindow>) {
        let session = filters.session.clone();
        self.filters = filters;
        self.bar
            .session
            .update(cx, |field, cx| field.set_text(session, cx));
    }

    /// The names of what can hide results. A regex is part of the query.
    pub(super) fn active_filters(&self, cx: &App) -> Vec<&'static str> {
        if self.related.is_some() {
            return Vec::new();
        }
        let mut names = Vec::new();
        if self.scope == Scope::History {
            let first = usize::from(self.current.is_some());
            let choices = self.choices().into_iter().skip(first);
            names.extend(choices.filter(|c| c.active()).map(Choice::label));
            if first == 0 && !self.filters.session.trim().is_empty() {
                names.push(tr("Session ID"));
            }
        } else {
            if self.scope == Scope::Names {
                names.push(tr("Search filenames only"));
            }
            if !self.glob.read(cx).text().trim().is_empty() {
                names.push(tr("File pattern"));
            }
        }
        names.extend(self.flags.case.then(|| tr("Match case")));
        names.extend(self.flags.word.then(|| tr("Whole word")));
        names
    }

    /// The caller searches again.
    /// Show the whole conversation, like `Saved::unfiltered`.
    pub(in crate::tabs) fn start_over(&mut self, cx: &mut Context<SearchWindow>) {
        self.clear_filters(cx);
        self.flags.regex = false;
        self.input
            .update(cx, |field, cx| field.set_text(String::new(), cx));
    }

    pub(in crate::tabs) fn clear_filters(&mut self, cx: &mut Context<SearchWindow>) {
        self.flags.case = false;
        self.flags.word = false;
        if self.scope == Scope::History {
            self.set_filters(Filters::default(), cx);
        } else {
            self.scope = Scope::Contents;
            self.glob
                .update(cx, |field, cx| field.set_text(String::new(), cx));
        }
    }

    /// Remembered filters are easy to forget when nothing is found.
    pub(super) fn filter_hint(&self, cx: &Context<SearchWindow>) -> Option<Div> {
        if !self.complete || !self.rows.is_empty() {
            return None;
        }
        let names = self.active_filters(cx);
        if names.is_empty() {
            return None;
        }
        let ui = Theme::get(cx).ui();
        let text = msg("Filters in use: {}", &[&names.join(" · ")]);
        let clear = crate::tabs::picker::button(ui, "Clear filters")
            .flex_none()
            .tooltip(tip(format!(
                "{}    {}",
                tr("Clear filters"),
                shortcut("Alt+F")
            )))
            .on_click(cx.listener(|search, _, w, cx| {
                search.project_option("f", w, cx);
            }));
        Some(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .min_w_0()
                        .whitespace_normal()
                        .child(crate::speech::text(text)),
                )
                .child(clear),
        )
    }

    fn has_filters(&self) -> bool {
        self.scope == Scope::History && self.related.is_none()
    }

    /// The current conversation is one session of one agent.
    pub(super) fn filter(&self) -> Filter {
        if !self.has_filters() {
            return Filter::default();
        }
        let filters = &self.filters;
        let all = self.current.is_none();
        Filter {
            agent: filters.agent.filter(|_| all),
            role: filters.sender,
            since: filters.time.start(&jiff::Zoned::now()),
            session: if all {
                filters.session.clone()
            } else {
                String::new()
            },
        }
    }

    fn choices(&self) -> [Choice; 3] {
        let filters = &self.filters;
        [
            Choice::Agent(filters.agent),
            Choice::Sender(filters.sender),
            Choice::Time(filters.time),
        ]
    }

    pub(super) fn filter_row(&self, cx: &Context<SearchWindow>) -> Div {
        let all = self.current.is_none();
        let first = usize::from(!all);
        let buttons = (first..3).map(|place| self.filter_button(place, cx));
        div()
            .flex()
            .flex_none()
            .flex_wrap()
            .gap_1()
            .items_center()
            .children(buttons.collect::<Vec<_>>())
            .when(all, |row| {
                let field = div().flex_1().min_w(px(150.)).max_w(px(350.));
                row.child(field.child(self.bar.session.clone()))
            })
            .when_some(self.bar.menu.as_ref(), |row, (place, menu)| {
                let focus = &self.bar.buttons[*place];
                row.child(menu.render_focused(Some(focus), cx, SearchWindow::choose_filter))
            })
    }

    fn filter_button(&self, place: usize, cx: &Context<SearchWindow>) -> Stateful<Div> {
        let ui = Theme::get(cx).ui();
        let choice = self.choices()[place];
        let (active, label) = (choice.active(), choice.label());
        let open = self.bar.menu.as_ref().is_some_and(|(at, _)| *at == place);
        let name = format!("{}: {label}", choice.title());
        button::button(("conversation-filter", place), name.clone())
            .aria_expanded(open)
            .flex()
            .flex_none()
            .items_center()
            .gap_1()
            .min_h(px(26.))
            .max_w(px(240.))
            .px_2()
            .rounded_md()
            .bg(rgb(if active { ui.selected } else { ui.control }))
            .text_color(rgb(if active { ui.link } else { ui.muted }))
            .hover(|s| s.bg(rgb(ui.hover)).text_color(rgb(ui.text)))
            // The open menu has the focus of its button.
            .map(|s| {
                if open {
                    s
                } else {
                    button::first_stop(s, &self.bar.buttons[place], cx).tooltip(tip(name))
                }
            })
            .child(choice.icon())
            .child(div().min_w_0().truncate().child(label))
            .child(crate::icon!("chevron-down", 14.))
            .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
            .on_click(cx.listener(move |search, e: &ClickEvent, _, cx| {
                if let Section::Project(p) = &mut search.section
                    && !p.composing(cx)
                {
                    p.open_filter(place, e.position());
                    cx.notify();
                }
            }))
    }

    fn open_filter(&mut self, place: usize, at: Point<Pixels>) {
        let current = self.choices()[place];
        let mut actions = Actions::new(at, vec![]);
        for choice in current.all() {
            actions.push(choice.label(), "", Some(choice)).checked = choice == current;
        }
        self.bar.menu = Some((place, actions));
    }
}

impl SearchWindow {
    fn choose_filter(&mut self, choice: Option<Choice>, _: &mut Window, cx: &mut Context<Self>) {
        let Section::Project(p) = &mut self.section else {
            return;
        };
        p.bar.menu = None;
        cx.notify();
        match choice {
            Some(Choice::Agent(agent)) => p.filters.agent = agent,
            Some(Choice::Sender(sender)) => p.filters.sender = sender,
            Some(Choice::Time(period)) => p.filters.time = period,
            None => return,
        }
        p.refresh(true, cx);
    }

    /// An open menu takes every key.
    pub(super) fn filter_menu_key(
        &mut self,
        e: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Section::Project(p) = &mut self.section else {
            return false;
        };
        let Some((_, menu)) = &mut p.bar.menu else {
            return false;
        };
        if let Some(choice) = menu.key(e) {
            self.choose_filter(choice, w, cx);
        } else {
            cx.notify();
        }
        true
    }

    /// Tab goes through the fields and filters, and through the folder button.
    pub(super) fn next_stop(
        &self,
        e: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Section::Project(p) = &self.section else {
            return false;
        };
        let modifiers = e.keystroke.modifiers;
        let back = modifiers == Modifiers::shift();
        if e.keystroke.key != "tab"
            || !(back || modifiers == Modifiers::default())
            || p.anchored()
            || p.detail.is_some()
            || p.review.is_some()
            || p.confirm_index
            || p.composing(cx)
        {
            return false;
        }
        let field = |field: &Entity<Draft>| field.read(cx).focus.clone();
        let all = p.current.is_none();
        let history = p.scope == Scope::History;
        let mut stops = vec![field(&p.input)];
        if !history {
            stops.extend((p.scope == Scope::Contents && p.replace).then(|| field(&p.replacement)));
            stops.push(field(&p.glob));
        }
        stops.extend(p.can_choose_place().then(|| p.source.clone()));
        stops.extend(p.in_folder().then(|| field(&p.folder)));
        if history {
            stops.extend(p.bar.buttons.iter().skip(usize::from(!all)).cloned());
            stops.extend(all.then(|| field(&p.bar.session)));
        }
        let next = match stops.iter().position(|stop| stop.is_focused(w)) {
            Some(at) if back => (at + stops.len() - 1) % stops.len(),
            Some(at) => (at + 1) % stops.len(),
            None => 0,
        };
        w.focus(&stops[next], cx);
        cx.notify();
        true
    }

    /// Enter and Space press the button that has the keyboard.
    pub(super) fn on_filter(&self, e: &KeyDownEvent, w: &Window) -> bool {
        matches!(&self.section, Section::Project(p)
            if p.bar.buttons.iter().chain([&p.source]).any(|button| button.is_focused(w)))
            && e.keystroke.modifiers == Modifiers::default()
            && matches!(e.keystroke.key.as_str(), "enter" | "space")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_filters_return_and_unknown_ones_leave_nothing_out() {
        let filters = Filters {
            agent: Some(Agent::Codex),
            sender: Some(Sender::User),
            time: Period::Week,
            session: "2fe4e906".into(),
        };
        let text = serde_json::to_string(&filters).unwrap();
        assert_eq!(serde_json::from_str::<Filters>(&text).unwrap(), filters);
        for other in ["{}", r#"{"agent":"future","sender":7,"time":"decade"}"#] {
            let read = serde_json::from_str::<Filters>(other).unwrap();
            assert_eq!(read, Filters::default());
        }
    }

    #[test]
    fn a_menu_offers_every_choice_and_only_the_first_is_inactive() {
        for choice in [
            Choice::Agent(None),
            Choice::Sender(None),
            Choice::Time(Period::Any),
        ] {
            let all = choice.all();
            assert_eq!(all[0], choice);
            assert!(all[1..].iter().all(|choice| choice.active()));
        }
        assert_eq!(Choice::Agent(None).all().len(), Agent::ALL.len() + 1);
    }
}
