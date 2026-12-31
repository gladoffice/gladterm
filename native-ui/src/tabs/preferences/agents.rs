use super::*;
use crate::{
    agents::{self, Agent, Kind},
    button::reach,
};
use anyhow::{Result, bail, ensure};
use gladterm_control::{AgentPath, program_stem};
use gpui::{Image, SharedString, Task, img};
use std::{borrow::Cow, collections::HashSet, sync::Arc};

/// The programs of agents that were found, and the search for them.
#[derive(Default)]
pub(super) struct Installed {
    programs: Option<HashSet<String>>,
    search: Option<Task<()>>,
}

impl Installed {
    /// None until the first search ends.
    fn has(&self, agent: &Agent) -> Option<bool> {
        Some(self.programs.as_ref()?.contains(&agent.program))
    }
}

/// One line of the list.
enum Row {
    /// Whether it is installed.
    Agent(Agent, bool),
    /// Opens and closes the group of the agents that are not installed.
    Missing(usize),
}

impl Row {
    /// The ID of the agent. The group has none.
    fn key(&self) -> &str {
        match self {
            Self::Agent(agent, _) => &agent.id,
            Self::Missing(_) => "",
        }
    }
}

pub(super) struct Form {
    kind: Kind,
    selected: Option<String>,
    pub fields: [Entity<Draft>; 5],
    saved: [String; 5],
    _changes: Vec<Subscription>,
    preview: Option<Arc<Image>>,
    svg: String,
    notice: String,
    error: bool,
    check: Option<Task<()>>,
    /// The row under the arrow keys, by its key.
    highlighted: Option<String>,
    /// Shows the agents that are not installed.
    missing: bool,
    /// The keyboard is on the current row of the list.
    list: gpui::FocusHandle,
    scroll: gpui::ScrollHandle,
}

/// The arguments in a line of text, quoted as in a shell. On Windows a backslash
/// is an ordinary character, except directly before a double quote.
fn split(line: &str, windows: bool) -> Option<Vec<String>> {
    if !windows {
        return shlex::split(line);
    }
    let mut text = String::new();
    let mut quote = None;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        text.push(c);
        if c == '\\' && quote != Some('\'') {
            let mut count = 1;
            while let Some(c) = chars.next_if_eq(&'\\') {
                text.push(c);
                count += 1;
            }
            if chars.peek() != Some(&'"') {
                text.extend(std::iter::repeat_n('\\', count));
            } else if count % 2 == 1 {
                // This quote is escaped, so it opens and closes nothing.
                text.extend(chars.next());
            }
        } else if quote == Some(c) {
            quote = None;
        } else if quote.is_none() && matches!(c, '"' | '\'') {
            quote = Some(c);
        }
    }
    shlex::split(&text)
}

/// The text that `split` reads as these arguments.
fn join(args: &[String], windows: bool) -> String {
    let words = args.iter().map(|arg| {
        if windows && arg.contains('\\') {
            // `shlex` would escape each backslash. Single quotes keep them.
            Ok(format!("'{}'", arg.replace('\'', r#"'"'"'"#)).into())
        } else {
            shlex::try_quote(arg)
        }
    });
    let words: Result<Vec<Cow<str>>, _> = words.collect();
    words.unwrap_or_default().join(" ")
}

/// The texts of the fields for an agent.
fn texts(agent: &Agent) -> [String; 5] {
    let args = join(&agent.args, cfg!(windows));
    let texts = [
        &agent.id,
        &agent.name,
        &agent.program,
        &args,
        agent.svg.as_str(),
    ];
    texts.map(|text| text.trim().to_owned())
}

/// Change an agent unless the file has another one than the form shows.
fn change_shown(
    kind: Kind,
    id: &str,
    shown: Option<&[String; 5]>,
    change: impl FnOnce(Option<Agent>) -> Option<Agent>,
) -> Result<()> {
    let result = kind.update(id, |current| {
        if current.as_ref().map(texts).as_ref() != shown {
            bail!(source::changed(kind.file()));
        }
        Ok(change(current))
    });
    if result.is_err() {
        // The form then shows what the file has now when it opens again.
        let _ = kind.reload();
    }
    result.map(drop)
}

impl Form {
    fn new(kind: Kind, selected: Option<String>, cx: &mut Context<SettingsWindow>) -> Self {
        let item = selected
            .as_deref()
            .and_then(|id| kind.resolve(id))
            .unwrap_or_default();
        let options = match kind {
            Kind::Tui => "--model name",
            Kind::Acp => "--acp",
        };
        let [id, name, program, args, svg] = texts(&item);
        let fields = [
            ("ID", "my-agent", id),
            (tr("Name"), "My Agent", name),
            (tr("File path"), "my-agent", program),
            ("argv", options, args),
            ("SVG", "<svg viewBox=\"0 0 24 24\">…</svg>", svg),
        ]
        .map(|(name, hint, value)| {
            cx.new(|cx| {
                let mut field = Draft::field(name, hint, cx);
                field.focus = field.focus.tab_stop(true);
                field.single_line = name != "SVG";
                if !field.single_line {
                    field.configure(
                        Some(gladterm_plugin::Composer {
                            label: name.into(),
                            placeholder: hint.into(),
                            rows: 4,
                            side: false,
                            monospace: true,
                        }),
                        cx,
                    );
                }
                field.set_text(value, cx);
                field
            })
        });
        let changes = fields
            .iter()
            .map(|f| {
                cx.observe(f, |t, _, cx| {
                    let Some(form) = t.current_agent() else {
                        return;
                    };
                    let text = form.fields[4].read(cx).text();
                    if text != form.svg {
                        form.svg = text.into();
                        match agents::logo(text) {
                            Ok(icon) => {
                                form.preview = icon;
                                form.notice.clear();
                                form.error = false;
                            }
                            Err(e) => {
                                form.preview = None;
                                form.report(Err(e));
                            }
                        }
                    }
                    cx.notify();
                })
            })
            .collect();
        let failed = kind.error();
        let mut form = Self {
            kind,
            fields,
            saved: Default::default(),
            selected,
            _changes: changes,
            preview: item.icon,
            svg: item.svg.into(),
            error: failed.is_some(),
            notice: failed.unwrap_or_default(),
            check: None,
            highlighted: None,
            missing: false,
            list: cx.focus_handle().tab_stop(true),
            scroll: Default::default(),
        };
        form.saved = form.values(cx);
        form
    }

    pub(super) fn can_leave(&mut self, cx: &mut Context<SettingsWindow>) -> bool {
        if !self.edited(cx) {
            return true;
        }
        self.report(Err(anyhow::anyhow!(tr(
            "Save or discard your edits first."
        ))));
        cx.notify();
        false
    }

    pub(super) fn edited(&self, cx: &App) -> bool {
        let mut fields = self.fields.iter().zip(&self.saved);
        fields.any(|(field, saved)| field.read(cx).text().trim() != saved)
    }

    /// The installed agents, then the others as a group. Nothing until the
    /// first search ends.
    fn rows(&self, installed: &Installed) -> Vec<Row> {
        if installed.programs.is_none() {
            return vec![];
        }
        let agents = self.kind.entries().into_iter();
        let (here, missing): (Vec<_>, Vec<_>) =
            agents.partition(|agent| installed.has(agent) == Some(true));
        let mut rows: Vec<_> = here.into_iter().map(|a| Row::Agent(a, true)).collect();
        if !missing.is_empty() {
            rows.push(Row::Missing(missing.len()));
        }
        if self.missing {
            rows.extend(missing.into_iter().map(|a| Row::Agent(a, false)));
        }
        rows
    }

    /// The row that the arrow keys start from.
    fn current(&self, rows: &[Row]) -> usize {
        let key = self.highlighted.as_ref().or(self.selected.as_ref());
        let at = key.and_then(|key| rows.iter().position(|row| row.key() == key));
        at.unwrap_or(0)
    }

    fn highlight(&mut self, key: &str, installed: &Installed) {
        self.highlighted = Some(key.to_owned());
        self.show(key, installed);
    }

    /// Scroll to an agent, and open the group if it is in there.
    fn show(&mut self, key: &str, installed: &Installed) {
        let agent = self.kind.resolve(key);
        self.missing |= agent.is_some_and(|agent| installed.has(&agent) == Some(false));
        let rows = self.rows(installed);
        if let Some(at) = rows.iter().position(|row| row.key() == key) {
            self.scroll.scroll_to_item(at);
        }
    }

    fn values(&self, cx: &App) -> [String; 5] {
        self.fields
            .each_ref()
            .map(|f| f.read(cx).text().trim().to_owned())
    }

    fn agent(&self, cx: &App) -> Result<Agent> {
        let [id, name, program, args, svg] = self.values(cx);
        let id = if id.is_empty() {
            program_stem(&program, cfg!(windows))
        } else {
            id
        };
        ensure!(
            self.selected.as_ref().is_none_or(|key| key == &id),
            "ID · {}",
            self.selected.as_deref().unwrap_or_default()
        );
        ensure!(
            self.selected.is_some() || !self.kind.known(&id),
            "ID · {} · {}",
            id,
            tr("That name is taken. Choose a different name.")
        );
        let args = split(&args, cfg!(windows))
            .ok_or_else(|| anyhow::anyhow!("argv · {}", tr("Invalid pattern")))?;
        let mut agent = Agent {
            id,
            name,
            program,
            args,
            svg: svg.into(),
            icon: None,
            off: false,
        };
        agent.validate(self.kind)?;
        Ok(agent)
    }

    pub(super) fn report(&mut self, result: Result<String>) {
        self.error = result.is_err();
        self.notice = result.unwrap_or_else(|e| e.to_string());
    }

    /// What to know about the command as it is in the form.
    fn notes(&self, cx: &App) -> Vec<(bool, String)> {
        let [id, _, program, args, _] = &self.fields;
        let text = |field: &Entity<Draft>| field.read(cx).text().trim().to_owned();
        let agent = Agent {
            id: text(id),
            program: text(program),
            args: split(&text(args), cfg!(windows)).unwrap_or_default(),
            ..Default::default()
        };
        agent.notes(self.kind)
    }

    /// TUI and ACP have the same form.
    fn tabs(&self, ui: UiColors, cx: &Context<SettingsWindow>) -> Stateful<Div> {
        let tabs = Kind::ALL.into_iter().zip(["Alt+1", "Alt+2"]);
        div()
            .id("agent-kinds")
            .role(Role::TabList)
            .aria_label(tr("Agents"))
            .flex()
            .gap_1()
            .children(tabs.map(|(kind, keys)| {
                let selected = self.kind == kind;
                choice(cx, ui, kind.title(), kind.title(), selected)
                    .role(Role::Tab)
                    .aria_selected(selected)
                    .tooltip(tip(crate::i18n::shortcut(keys)))
                    .on_click(cx.listener(move |t, _, w, cx| t.choose_kind(kind, w, cx)))
            }))
    }

    /// Whether the New menu has this agent. It is a stop beside the current row.
    fn switch(
        &self,
        agent: &Agent,
        current: bool,
        ui: UiColors,
        cx: &Context<SettingsWindow>,
    ) -> Stateful<Div> {
        let (kind, id, off) = (self.kind, agent.id.clone(), agent.off);
        let title = msg("Show {} in the New menu", &[&kind.label(&agent.name)]);
        div()
            .id(SharedString::from(format!("switch-{id}")))
            .role(Role::Switch)
            .aria_label(title.clone())
            .aria_toggled((!off).into())
            .flex()
            .flex_none()
            .items_center()
            .h_full()
            .px_2()
            .rounded_md()
            .cursor_pointer()
            .tooltip(tip(title))
            .child(crate::icons::switch(!off, ui))
            .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
            .on_click(cx.listener(move |t, _, _, cx| t.switch_agent(kind, &id, !off, cx)))
            .when(current, reach)
    }

    fn agent_row(
        &self,
        agent: &Agent,
        installed: bool,
        current: bool,
        ui: UiColors,
        cx: &Context<SettingsWindow>,
    ) -> Div {
        let id = agent.id.clone();
        let selected = self.selected.as_ref() == Some(&id);
        let command = agent.command_line();
        let edited = self.kind.preset(&id).is_some() && self.kind.changed(agent);
        let small = (crate::theme::ui_text(cx) - px(2.)).max(px(10.));
        let muted = || {
            div()
                .text_size(small)
                .line_height(small + px(4.))
                .text_color(rgb(ui.muted))
        };
        let name = row()
            .child(div().min_w_0().truncate().child(agent.name.clone()))
            .when(edited, |s| s.child(muted().flex_none().child(tr("Edited"))));
        let main = div()
            .id(SharedString::from(format!("agent-{id}")))
            .role(Role::Button)
            .aria_label(agent.name.clone())
            .when(edited, |s| s.aria_description(tr("Edited")))
            .flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .items_center()
            .gap_2()
            .px_2()
            .rounded_md()
            .cursor_pointer()
            .tooltip(tip(command.clone()))
            .child(
                crate::icons::agent_mark(&self.reader(&id), 18.)
                    .unwrap_or_else(|| crate::icon!("bot", 18.)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(name)
                    .child(muted().truncate().child(command)),
            )
            .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
            .on_click(cx.listener(move |t, _, w, cx| t.open_agent(Some(id.clone()), w, cx)))
            .aria_selected(selected)
            // The list is one stop. The arrow keys choose in it.
            .when(current, |s| reach(s).track_focus(&self.list));
        div()
            .flex()
            .flex_none()
            .items_center()
            .h((crate::theme::ui_text(cx) * 1.65 + small + px(4.)).max(px(46.)))
            .rounded_md()
            .when(self.highlighted.as_ref() == Some(&agent.id), |s| {
                s.bg(rgb(ui.hover)).text_color(rgb(ui.link))
            })
            .when(selected, |s| {
                s.bg(rgb(ui.selected)).text_color(rgb(ui.link))
            })
            .hover(|s| s.bg(rgb(ui.hover)))
            .child(main)
            .when(installed, |s| s.child(self.switch(agent, current, ui, cx)))
    }

    fn missing_row(
        &self,
        count: usize,
        current: bool,
        ui: UiColors,
        cx: &Context<SettingsWindow>,
    ) -> Stateful<Div> {
        let title = msg("Not installed ({})", &[&count]);
        row()
            .id("missing-agents")
            .role(Role::Button)
            .aria_label(title.clone())
            .aria_expanded(self.missing)
            .h(px(36.))
            .px_2()
            .rounded_md()
            .cursor_pointer()
            .text_color(rgb(ui.muted))
            .when(self.highlighted.as_deref() == Some(""), |s| {
                s.bg(rgb(ui.hover)).text_color(rgb(ui.link))
            })
            .hover(|s| s.bg(rgb(ui.hover)))
            .child(match self.missing {
                true => crate::icon!("chevron-down", 16.),
                false => crate::icon!("chevron-right", 16.),
            })
            .child(title)
            .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
            .on_click(cx.listener(|t, _, _, cx| {
                if let Some(form) = t.current_agent() {
                    form.missing = !form.missing;
                    form.highlighted = Some(String::new());
                    cx.notify();
                }
            }))
            .when(current, |s| reach(s).track_focus(&self.list))
    }

    /// The name of an agent for its logo.
    fn reader(&self, id: &str) -> String {
        match self.kind {
            Kind::Tui => format!("tui:{id}"),
            Kind::Acp => format!("acp:{id}"),
        }
    }

    pub(super) fn render(
        &self,
        card: Div,
        installed: &Installed,
        ui: UiColors,
        cx: &Context<SettingsWindow>,
    ) -> Div {
        let header = row()
            .child(
                div()
                    .text_size(crate::theme::ui_text(cx))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(tr("Agents")),
            )
            .child(self.tabs(ui, cx))
            .child(div().flex_1())
            .child(
                button(cx, ui, tr("Create"))
                    .id("new-agent")
                    .child(crate::icon!("plus", 16.))
                    .flex()
                    .items_center()
                    .gap_2()
                    .on_click(cx.listener(|t, _, w, cx| t.open_agent(None, w, cx))),
            );
        let mut list = div()
            .id("agents")
            .map(crate::tabs::settings_window::scroll_gutter)
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll);
        let rows = self.rows(installed);
        let current = self.current(&rows);
        for (i, line) in rows.iter().enumerate() {
            list = match line {
                Row::Agent(agent, here) => {
                    list.child(self.agent_row(agent, *here, i == current, ui, cx))
                }
                Row::Missing(count) => list.child(self.missing_row(*count, i == current, ui, cx)),
            };
        }
        let fixed = |id: &str| {
            div()
                .id("agent-id")
                .role(Role::Label)
                .aria_label(format!("ID · {id}"))
                .flex()
                .flex_col()
                .gap_1()
                .min_w_0()
                .flex_1()
                .child(label(cx, ui, "ID"))
                .child(div().py(px(5.)).truncate().child(id.to_owned()))
        };
        let block = |i: usize, title: &str| {
            div()
                .flex()
                .flex_col()
                .gap_1()
                .min_w_0()
                .flex_1()
                .child(label(cx, ui, title.to_owned()))
                .child(self.fields[i].clone())
        };
        let mark = div()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .rounded_lg()
            .bg(rgb(ui.field))
            .size(px(72.));
        let mark = if let Some(icon) = &self.preview {
            mark.child(
                img(icon.clone())
                    .size(px(48.))
                    .aspect_square()
                    .object_fit(gpui::ObjectFit::Contain),
            )
        } else {
            mark.child(
                self.selected
                    .as_deref()
                    .and_then(|id| crate::icons::agent_mark(&self.reader(id), 40.))
                    .unwrap_or_else(|| crate::icon!("bot", 40.)),
            )
        };
        use catalog::AgentPart::*;
        let spec = Control::Agents.spec();
        let mut preview = Some(mark);
        let mut fields = div().flex().flex_col().gap_2();
        for parts in &spec.form {
            let mut line = row();
            for part in parts {
                let field = match part {
                    Preview => div()
                        .flex()
                        .flex_col()
                        .flex_none()
                        .w(crate::theme::ui_width(cx, 130.))
                        .gap_2()
                        .items_center()
                        .child(
                            label(cx, ui, tr("Live preview"))
                                .id("agent-preview-title")
                                .max_w_full()
                                .truncate()
                                .tooltip(tip(tr("Live preview"))),
                        )
                        .child(preview.take().unwrap()),
                    Id if let Some(id) = &self.selected => {
                        line = line.child(fixed(id));
                        continue;
                    }
                    _ => {
                        let i = *part as usize;
                        block(i, tr(&spec.parts[i]))
                    }
                };
                line = line.child(field);
            }
            fields = fields.child(line);
        }
        for (warning, text) in self.notes(cx) {
            let color = if warning { ui.warning } else { ui.muted };
            fields = fields.child(
                row()
                    .id(SharedString::from(text.clone()))
                    .role(Role::Status)
                    .aria_label(text.clone())
                    .items_start()
                    .text_size(crate::theme::ui_text(cx))
                    .text_color(rgb(color))
                    .child(match warning {
                        true => crate::icon!("triangle-exclamation-point", 16.),
                        false => crate::icon!("info", 16.),
                    })
                    .child(div().flex_1().min_w_0().whitespace_normal().child(text)),
            );
        }
        let details = div()
            .id("agent-fields")
            .map(crate::tabs::settings_window::scroll_gutter)
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_y_scroll()
            .child(fields);
        let reset = self
            .selected
            .as_deref()
            .filter(|id| self.kind.place(id).is_some());
        let selected = self.selected.clone();
        let discard = self.edited(cx).then(|| {
            button(cx, ui, tr("Discard"))
                .on_click(cx.listener(move |t, _, w, cx| t.agent_form(selected.clone(), w, cx)))
        });
        let actions = row()
            .when_some(reset, |s, id| {
                let title = if self.kind.preset(id).is_some() {
                    tr("Reset")
                } else {
                    tr("Remove")
                };
                s.child(
                    button(cx, ui, title)
                        .text_color(rgb(ui.error))
                        .on_click(cx.listener(move |t, _, w, cx| t.remove_agent(title, w, cx))),
                )
            })
            .children(discard)
            .child(div().flex_1())
            .when(self.kind == Kind::Acp, |s| {
                s.child(
                    button(cx, ui, tr("Check adapter"))
                        .tooltip(tip(crate::i18n::shortcut("ACP · initialize    Ctrl+Enter")))
                        .on_click(cx.listener(|t, _, _, cx| t.check_agent_form(cx))),
                )
            })
            .child(
                primary_button(cx, ui, tr("Save"))
                    .tooltip(tip(crate::i18n::shortcut("Ctrl+S")))
                    .on_click(cx.listener(|t, _, w, cx| t.save_agent_form(w, cx))),
            );
        card.child(header)
            .child(
                row()
                    .flex_1()
                    .min_h_0()
                    .gap_4()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_none()
                            .w(px(256.))
                            .h_full()
                            .child(list)
                            .children(crate::scrollbar::vertical(&self.scroll, cx)),
                    )
                    .child(crate::scrollbar::Panel(details)),
            )
            .child(
                div()
                    .id("agent-status")
                    .text_size(crate::theme::ui_text(cx))
                    .text_color(rgb(ui.muted))
                    .min_h(px(21.))
                    .truncate()
                    .when(!self.notice.is_empty(), |s| {
                        s.child(crate::speech::news(self.notice.clone()))
                    })
                    .tooltip(tip(self.notice.clone()))
                    .when(self.error, |s| s.text_color(rgb(ui.error))),
            )
            .child(actions)
    }
}

pub(in crate::tabs) fn agent_program(program: &str) -> Result<std::path::PathBuf> {
    AgentPath::detect()
        .find(program)
        .ok_or_else(|| anyhow::anyhow!("{}", tr("Choose an executable program.")))
}

/// Start the agent and wait for its first answer. This blocks.
pub(in crate::tabs) fn check_agent(
    helper: Option<std::path::PathBuf>,
    agent: Agent,
) -> Result<String> {
    let program = agent_program(&agent.program)?;
    let helper = helper.ok_or_else(|| anyhow::anyhow!("gladterm-acp"))?;
    let mut cmd = std::process::Command::new(helper);
    gladterm_control::without_console(&mut cmd);
    let out = cmd.arg("--check").arg(program).args(agent.args).output()?;
    ensure!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr).trim()
    );
    Ok(format!("ACP v1 · {}", tr("Ready")))
}

impl SettingsWindow {
    /// Whether the form or the file editor holds unsaved edits of this agent.
    pub(in crate::tabs) fn edits_agent(&self, kind: Kind, id: &str, cx: &App) -> bool {
        let form = self.editor.agents.as_ref().filter(|f| f.kind == kind);
        self.editor.kind == kind && self.source_open(Page::Acp)
            || form.is_some_and(|f| f.selected.as_deref() == Some(id) && f.edited(cx))
    }

    /// Show what another program wrote to the files. Unsaved edits stay.
    pub(in crate::tabs) fn show_agents(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let form = self.editor.agents.as_ref();
        let shown = form.and_then(|form| {
            let id = form.selected.clone()?;
            // Own saves come back here too. They must not move the keyboard.
            let agent = form.kind.resolve(&id);
            let same = agent.is_some_and(|agent| texts(&agent) == form.saved);
            (!same).then_some((form.kind, id))
        });
        match shown {
            Some((kind, id)) => self.show_agent(kind, &id, w, cx),
            None => self.look_for_agents(cx),
        }
        cx.notify();
    }

    /// Show an agent that changed outside this window.
    pub(in crate::tabs) fn show_agent(
        &mut self,
        kind: Kind,
        id: &str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let form = self.editor.agents.as_ref();
        if form.is_some_and(|f| f.kind == kind && f.selected.as_deref() == Some(id))
            && !self.edits_agent(kind, id, cx)
        {
            if self.page == Page::Acp {
                self.agent_form(kind.known(id).then(|| id.to_owned()), w, cx);
            } else {
                self.editor.agents = None;
            }
        }
        self.look_for_agents(cx);
        cx.notify();
    }
}

impl Editor {
    pub(in crate::tabs) fn in_agent_field(&self, w: &Window, cx: &App) -> bool {
        let mut fields = self.agents.iter().flat_map(|form| &form.fields);
        fields.any(|field| field.read(cx).focus.is_focused(w))
    }
}

impl SettingsWindow {
    pub(in crate::tabs) fn focus_agent_field(
        &self,
        i: usize,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(form) = &self.editor.agents {
            // The ID of a saved agent is no field.
            let i = i.max(usize::from(form.selected.is_some()));
            w.focus(&form.fields[i].read(cx).focus.clone(), cx);
        }
    }
    fn current_agent(&mut self) -> Option<&mut Form> {
        let p = &mut self.editor;
        p.agents.as_mut()
    }

    /// Show the agent at this position of all agents in the list.
    pub(in crate::tabs) fn reveal_agent(
        &mut self,
        kind: Kind,
        i: usize,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.choose_kind(kind, w, cx);
        let editor = &mut self.editor;
        if let Some(form) = editor.agents.as_mut().filter(|form| form.kind == kind)
            && let Some(agent) = kind.entries().get(i)
        {
            form.highlight(&agent.id, &editor.installed);
        }
    }

    fn choose_kind(&mut self, kind: Kind, w: &mut Window, cx: &mut Context<Self>) {
        if self.editor.kind != kind && self.current_agent().is_none_or(|f| f.can_leave(cx)) {
            self.editor.kind = kind;
            self.editor.agents = None;
            self.agent_form(None, w, cx);
        }
    }

    /// Find out which agents are installed, without running one.
    pub(super) fn look_for_agents(&mut self, cx: &mut Context<Self>) {
        let search = cx.background_spawn(async {
            let paths = AgentPath::detect();
            let agents = Kind::ALL.into_iter().flat_map(Kind::entries);
            let programs = agents.map(|agent| agent.program);
            programs
                .filter(|program| paths.find(program).is_some())
                .collect()
        });
        self.editor.installed.search = Some(cx.spawn(async move |this, cx| {
            let found = search.await;
            let _ = this.update(cx, |s, cx| {
                let editor = &mut s.editor;
                let found = Some(found);
                if editor.installed.programs == found {
                    return;
                }
                editor.installed.programs = found;
                if let Some(form) = &mut editor.agents
                    && let Some(key) = form.highlighted.clone().or(form.selected.clone())
                {
                    form.show(&key, &editor.installed);
                }
                cx.notify();
            });
        }));
    }

    fn switch_agent(&mut self, kind: Kind, id: &str, off: bool, cx: &mut Context<Self>) {
        if let Err(e) = kind.switch(id, off)
            && let Some(form) = self.current_agent()
        {
            form.report(Err(e));
        }
        cx.notify();
    }

    fn open_agent(&mut self, selected: Option<String>, w: &mut Window, cx: &mut Context<Self>) {
        if self.current_agent().is_none_or(|f| f.can_leave(cx)) {
            self.agent_form(selected, w, cx);
        }
    }

    pub(super) fn agent_form(
        &mut self,
        selected: Option<String>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // An agent that changes on disk must not take the keys from a question.
        let asking = self.dialog.is_some();
        self.edit_preferences(w, cx, |p, w, cx| {
            let mut f = Form::new(p.kind, selected, cx);
            if let Some(old) = p.agents.take() {
                f.scroll = old.scroll;
                f.missing = old.missing;
            }
            if !asking {
                let first = &f.fields[usize::from(f.selected.is_some())];
                w.focus(&first.read(cx).focus.clone(), cx);
            }
            p.cursor = None;
            p.agents = Some(f);
        });
    }

    fn save_agent_form(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        // The text of an input method is not final yet.
        if self.editor.composing(cx) {
            return;
        }
        let Some(f) = self.current_agent() else {
            return;
        };
        let kind = f.kind;
        let result = f.agent(cx).and_then(|mut agent| {
            agent_program(&agent.program)?;
            let id = agent.id.clone();
            let opened = f.selected.as_ref().map(|_| &f.saved);
            change_shown(kind, &id, opened, |current| {
                agent.off = current.is_some_and(|a| a.off);
                Some(agent)
            })?;
            Ok(id)
        });
        match result {
            Ok(id) => {
                self.agent_form(Some(id.clone()), w, cx);
                let editor = &mut self.editor;
                if let Some(f) = &mut editor.agents {
                    f.notice = msg("Saved  ·  {}", &[&id]);
                    // Saving found the program.
                    if let Some(programs) = &mut editor.installed.programs {
                        programs.extend(kind.resolve(&id).map(|agent| agent.program));
                    }
                    f.show(&id, &editor.installed);
                }
            }
            Err(e) => f.report(Err(e)),
        }
        cx.notify();
    }

    fn remove_agent(&mut self, action: &'static str, w: &mut Window, cx: &mut Context<Self>) {
        use crate::tabs::dialog::{Dialog, Outcome, Prompt};
        let Some(form) = self.current_agent() else {
            return;
        };
        let (kind, Some(id)) = (form.kind, form.selected.clone()) else {
            return;
        };
        if !form.can_leave(cx) {
            return;
        }
        let shown = form.saved.clone();
        let parent = cx.weak_entity();
        Dialog::open(
            format!("{} · {action}", kind.title()),
            id.clone(),
            Prompt::Confirm {
                action,
                warning: None,
            },
            w,
            cx,
            move |_, _, w, cx| {
                change_shown(kind, &id, Some(&shown), |now| kind.without(&id, now))?;
                parent.update(cx, |s, cx| {
                    s.agent_form(kind.known(&id).then(|| id.clone()), w, cx);
                    s.focus_agent_field(0, w, cx);
                    s.look_for_agents(cx);
                })?;
                Ok(Outcome::Done)
            },
        );
    }

    fn check_agent_form(&mut self, cx: &mut Context<Self>) {
        if self.editor.composing(cx) {
            return;
        }
        let helper = self.launchers.as_ref().map(|p| p.join("gladterm-acp"));
        let Some(f) = self.current_agent() else {
            return;
        };
        if f.check.is_some() {
            return;
        }
        let a = match f.agent(cx) {
            Ok(a) => a,
            Err(e) => {
                f.report(Err(e));
                cx.notify();
                return;
            }
        };
        let fields = f.fields[0].clone();
        let initial = f.values(cx);
        f.report(Ok(tr("Connecting…").into()));
        f.check = Some(cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { check_agent(helper, a) })
                .await;
            let _ = this.update(cx, |t, cx| {
                if let Some(f) = t.current_agent()
                    && f.fields[0] == fields
                {
                    f.check = None;
                    if f.values(cx) == initial {
                        f.report(result)
                    } else {
                        f.notice.clear()
                    }
                    cx.notify();
                }
            });
        }));
        cx.notify();
    }

    pub(super) fn agent_key(
        &mut self,
        key: &str,
        mods: Modifiers,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(f) = self.current_agent() else {
            return false;
        };
        let main = mods.secondary(cx);
        match key {
            "escape" => self.close(w, cx),
            "s" if main => self.save_agent_form(w, cx),
            "enter" if main && f.kind == Kind::Acp => self.check_agent_form(cx),
            "1" if mods == Modifiers::alt() => self.choose_kind(Kind::Tui, w, cx),
            "2" if mods == Modifiers::alt() => self.choose_kind(Kind::Acp, w, cx),
            "n" if main => self.open_agent(None, w, cx),
            "up" | "down" if mods == Modifiers::default() && f.list.is_focused(w) => {
                let editor = &mut self.editor;
                let f = editor.agents.as_mut().unwrap();
                let rows = f.rows(&editor.installed);
                let at = f.current(&rows);
                let next = if key == "up" {
                    at.saturating_sub(1)
                } else {
                    at + 1
                };
                if let Some(row) = rows.get(next) {
                    f.highlighted = Some(row.key().to_owned());
                    f.scroll.scroll_to_item(next);
                }
                cx.notify();
            }
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::{join, split};

    #[test]
    fn arguments_keep_their_backslashes_on_windows() {
        for (line, args) in [
            (
                r"--add-dir C:\Users\me\work 'C:\a b'",
                &["--add-dir", r"C:\Users\me\work", r"C:\a b"][..],
            ),
            (
                r#""C:\a b\c" \\host\share\ x"#,
                &[r"C:\a b\c", r"\\host\share\", "x"],
            ),
            (r#""\\host\a b\\""#, &[r"\\host\a b\"]),
            // As in every Windows command line.
            (
                r#"-c model=\"o3\" "say \"it's\"""#,
                &["-c", r#"model="o3""#, r#"say "it's""#],
            ),
        ] {
            assert_eq!(split(line, true).unwrap(), args, "{line}");
        }
        // The last quote is escaped. An error is better than a wrong path.
        assert_eq!(split(r#""C:\a b\""#, true), None);
        assert_eq!(split(r"a\ b C:\d", false).unwrap(), ["a b", "C:d"]);
    }

    #[test]
    fn the_text_of_arguments_reads_back_the_same() {
        let args = [
            "",
            "plain",
            "a b",
            r"C:\a\b",
            r"C:\a b\",
            r"\\host\it's",
            r#"\"'\'"#,
            r#"it's "$x""#,
            "陈",
            "#",
            "~",
        ]
        .map(str::to_owned);
        for windows in [false, true] {
            assert_eq!(split(&join(&args, windows), windows).unwrap(), args);
        }
        // Nobody has to read doubled backslashes.
        assert_eq!(join(&args[3..4], true), r"'C:\a\b'");
    }
}
