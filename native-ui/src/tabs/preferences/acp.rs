use super::*;
use crate::{
    agents::{self, Agent},
    button::reach,
    tabs::launcher::acp,
};
use anyhow::{Result, ensure};
use gpui::{Image, Task, img};
use std::sync::Arc;

pub(super) struct Form {
    selected: Option<String>,
    pub fields: [Entity<Draft>; 5],
    saved: [String; 5],
    _changes: Vec<Subscription>,
    preview: Option<Arc<Image>>,
    svg: String,
    notice: String,
    error: bool,
    check: Option<Task<()>>,
    highlighted: Option<usize>,
    /// The keyboard is on the current row of the list.
    list: gpui::FocusHandle,
    scroll: gpui::ScrollHandle,
}

impl Form {
    fn new(selected: Option<String>, cx: &mut Context<SettingsWindow>) -> Self {
        let item = selected
            .as_deref()
            .and_then(acp::resolve)
            .unwrap_or_default();
        let args = shlex::try_join(item.args.iter().map(String::as_str)).unwrap_or_default();
        let fields = [
            ("ID", "my-agent", item.id),
            (tr("Name"), "My Agent", item.name),
            (tr("File path"), "my-agent", item.program),
            ("argv", "--acp", args),
            (
                "SVG",
                "<svg viewBox=\"0 0 24 24\">…</svg>",
                item.svg.clone(),
            ),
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
                    let Some(form) = t.current_acp() else { return };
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
        let failed = agents::error();
        let mut form = Self {
            fields,
            saved: Default::default(),
            selected,
            _changes: changes,
            preview: item.icon,
            svg: item.svg,
            error: failed.is_some(),
            notice: failed.unwrap_or_default(),
            check: None,
            highlighted: None,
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
        self.values(cx) != self.saved
    }

    /// The row that the arrow keys start from.
    fn current(&self) -> usize {
        let agents = acp::entries();
        let selected = || {
            agents
                .iter()
                .position(|a| Some(&a.id) == self.selected.as_ref())
        };
        self.highlighted.or_else(selected).unwrap_or(0)
    }

    fn values(&self, cx: &App) -> [String; 5] {
        self.fields
            .each_ref()
            .map(|f| f.read(cx).text().trim().to_owned())
    }

    fn agent(&self, cx: &App) -> Result<Agent> {
        let [id, name, program, args, svg] = self.values(cx);
        let id = if id.is_empty() {
            program.rsplit('/').next().unwrap_or_default().into()
        } else {
            id
        };
        ensure!(
            self.selected.as_ref().is_none_or(|key| key == &id),
            "ID · {}",
            self.selected.as_deref().unwrap_or_default()
        );
        ensure!(
            self.selected.is_some() || !acp::known(&id),
            "ID · {} · {}",
            id,
            tr("That name is taken. Choose a different name.")
        );
        let args = shlex::split(&args)
            .ok_or_else(|| anyhow::anyhow!("argv · {}", tr("Invalid pattern")))?;
        let mut agent = Agent {
            id,
            name,
            program,
            args,
            svg,
            icon: None,
        };
        agent.validate()?;
        Ok(agent)
    }

    fn report(&mut self, result: Result<String>) {
        self.error = result.is_err();
        self.notice = result.unwrap_or_else(|e| e.to_string());
    }

    pub(super) fn render(&self, card: Div, ui: UiColors, cx: &Context<SettingsWindow>) -> Div {
        let header = row()
            .child(
                div()
                    .text_size(crate::theme::ui_text(cx))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("ACP"),
            )
            .child(div().flex_1())
            .child(
                button(cx, ui, tr("Create"))
                    .id("new-acp")
                    .child(crate::icon!("plus", 16.))
                    .flex()
                    .items_center()
                    .gap_2()
                    .on_click(cx.listener(|t, _, w, cx| t.open_acp(None, w, cx))),
            );
        let mut list = div()
            .id("agents")
            .map(crate::tabs::settings_window::scroll_gutter)
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll);
        let current = self.current();
        for (i, agent) in acp::entries().into_iter().enumerate() {
            let id = agent.id.clone();
            let selected = self.selected.as_deref() == Some(&id);
            let custom = agents::get(&id).is_some();
            list = list.child(
                row()
                    .id(gpui::SharedString::from(format!("acp-{id}")))
                    .role(Role::Button)
                    .aria_label(agent.name.clone())
                    .h(px(36.))
                    .px_2()
                    .rounded_md()
                    .cursor_pointer()
                    .when(self.highlighted == Some(i), |s| {
                        s.bg(rgb(ui.hover)).text_color(rgb(ui.link))
                    })
                    .when(selected, |s| {
                        s.bg(rgb(ui.selected)).text_color(rgb(ui.link))
                    })
                    .hover(|s| s.bg(rgb(ui.hover)))
                    .tooltip(tip(agent.hint()))
                    .child(
                        crate::icons::agent_mark(&id, 18.)
                            .unwrap_or_else(|| crate::icon!("bot", 18.)),
                    )
                    .child(div().flex_1().min_w_0().truncate().child(agent.name))
                    .when(custom, |s| s.child(crate::icon!("check", 14.)))
                    .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                    .on_click(cx.listener(move |t, _, w, cx| t.open_acp(Some(id.clone()), w, cx)))
                    // The list is one stop. The arrow keys choose in it.
                    .when(i == current, |s| reach(s).track_focus(&self.list)),
            );
        }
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
                    .object_fit(gpui::ObjectFit::Contain),
            )
        } else {
            mark.child(
                self.selected
                    .as_deref()
                    .and_then(|id| crate::icons::agent_mark(id, 40.))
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
                        .gap_2()
                        .items_center()
                        .child(label(cx, ui, tr("Live preview")))
                        .child(preview.take().unwrap()),
                    _ => {
                        let i = *part as usize;
                        block(i, tr(&spec.parts[i]))
                    }
                };
                line = line.child(field);
            }
            fields = fields.child(line);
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
            .filter(|key| agents::get(key).is_some());
        let selected = self.selected.clone();
        let discard = (self.values(cx) != self.saved).then(|| {
            button(cx, ui, tr("Discard"))
                .on_click(cx.listener(move |t, _, w, cx| t.acp_form(selected.clone(), w, cx)))
        });
        let actions = row()
            .when_some(reset, |s, id| {
                let title = if acp::AGENTS.iter().any(|a| a.program == id) {
                    tr("Reset")
                } else {
                    tr("Remove")
                };
                s.child(
                    button(cx, ui, title)
                        .text_color(rgb(ui.error))
                        .on_click(cx.listener(move |t, _, w, cx| t.remove_acp(title, w, cx))),
                )
            })
            .children(discard)
            .child(div().flex_1())
            .child(
                button(cx, ui, tr("Check adapter"))
                    .tooltip(tip(crate::i18n::shortcut("ACP · initialize    Ctrl+Enter")))
                    .on_click(cx.listener(|t, _, _, cx| t.check_acp(cx))),
            )
            .child(
                button(cx, ui, tr("Save"))
                    .tooltip(tip(crate::i18n::shortcut("Ctrl+S")))
                    .bg(rgb(ui.accent))
                    .text_color(rgb(ui.on_accent))
                    .hover(|s| s.bg(rgb(ui.accent_hover)))
                    .on_click(cx.listener(|t, _, w, cx| t.save_acp(w, cx))),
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
                            .w(px(186.))
                            .h_full()
                            .gap_2()
                            .child(label(cx, ui, tr("Agents")))
                            .child(list)
                            .children(crate::scrollbar::vertical(&self.scroll, cx)),
                    )
                    .child(crate::scrollbar::Panel(details)),
            )
            .child(
                label(cx, ui, self.notice.clone())
                    .id("acp-status")
                    .role(Role::Status)
                    .min_h(px(21.))
                    .truncate()
                    .tooltip(tip(self.notice.clone()))
                    .when(self.error, |s| s.text_color(rgb(ui.error))),
            )
            .child(actions)
    }
}

fn program(agent: &Agent) -> Result<std::path::PathBuf> {
    gladterm_control::AgentPath::detect()
        .find(&agent.program)
        .ok_or_else(|| anyhow::anyhow!("{}", tr("Choose an executable program.")))
}

pub(in crate::tabs) fn save_agent(agent: Agent) -> Result<()> {
    program(&agent)?;
    let id = agent.id.clone();
    agents::update(&id, Some(agent))
}

/// Start the agent and wait for its first answer. This blocks.
pub(in crate::tabs) fn check_agent(
    helper: Option<std::path::PathBuf>,
    agent: Agent,
) -> Result<String> {
    let program = program(&agent)?;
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
    pub(in crate::tabs) fn edits_agent(&self, id: &str, cx: &App) -> bool {
        let form = self.editor.acp.as_ref();
        self.source_open(Page::Acp)
            || form.is_some_and(|f| f.selected.as_deref() == Some(id) && f.edited(cx))
    }

    /// Show what another program wrote to acp.json. Unsaved edits stay.
    pub(in crate::tabs) fn show_agents(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let form = self.editor.acp.as_ref();
        if let Some(id) = form.and_then(|form| form.selected.clone()) {
            self.show_agent(&id, w, cx);
        }
        cx.notify();
    }

    /// Show an agent that changed outside this window.
    pub(in crate::tabs) fn show_agent(&mut self, id: &str, w: &mut Window, cx: &mut Context<Self>) {
        let form = self.editor.acp.as_ref();
        if form.is_some_and(|f| f.selected.as_deref() == Some(id)) && !self.edits_agent(id, cx) {
            if self.page == Page::Acp {
                self.acp_form(acp::known(id).then(|| id.to_owned()), w, cx);
            } else {
                self.editor.acp = None;
            }
        }
        cx.notify();
    }
}

impl Editor {
    pub(in crate::tabs) fn in_agent_field(&self, w: &Window, cx: &App) -> bool {
        let mut fields = self.acp.iter().flat_map(|form| &form.fields);
        fields.any(|field| field.read(cx).focus.is_focused(w))
    }

    pub(in crate::tabs) fn reveal_agent(&mut self, i: usize) {
        if let Some(form) = self.acp.as_mut() {
            form.highlighted = Some(i);
            form.scroll.scroll_to_item(i);
        }
    }
}

impl SettingsWindow {
    pub(in crate::tabs) fn focus_agent_field(
        &self,
        i: usize,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(form) = &self.editor.acp {
            w.focus(&form.fields[i].read(cx).focus.clone(), cx);
        }
    }
    fn current_acp(&mut self) -> Option<&mut Form> {
        let p = &mut self.editor;
        p.acp.as_mut()
    }

    fn open_acp(&mut self, selected: Option<String>, w: &mut Window, cx: &mut Context<Self>) {
        if self.current_acp().is_none_or(|f| f.can_leave(cx)) {
            self.acp_form(selected, w, cx);
        }
    }

    pub(super) fn acp_form(
        &mut self,
        selected: Option<String>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.edit_preferences(w, cx, |p, w, cx| {
            let mut f = Form::new(selected, cx);
            if let Some(old) = p.acp.take() {
                f.scroll = old.scroll;
            }
            w.focus(
                &f.fields[usize::from(f.selected.is_some())]
                    .read(cx)
                    .focus
                    .clone(),
                cx,
            );
            p.cursor = None;
            p.acp = Some(f);
        });
    }

    fn save_acp(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(f) = self.current_acp() else { return };
        let result = f.agent(cx).and_then(|a| {
            let id = a.id.clone();
            save_agent(a)?;
            Ok(id)
        });
        match result {
            Ok(id) => {
                self.acp_form(Some(id.clone()), w, cx);
                if let Some(f) = self.current_acp() {
                    f.notice = msg("Saved  ·  {}", &[&id]);
                    f.scroll.scroll_to_item(0);
                }
            }
            Err(e) => f.report(Err(e)),
        }
        cx.notify();
    }

    fn remove_acp(&mut self, action: &'static str, w: &mut Window, cx: &mut Context<Self>) {
        use crate::tabs::dialog::{Dialog, Outcome, Prompt};
        let Some(id) = self.current_acp().and_then(|f| f.selected.clone()) else {
            return;
        };
        let parent = cx.weak_entity();
        Dialog::open(
            format!("ACP · {action}"),
            id.clone(),
            Prompt::Confirm {
                action,
                warning: None,
            },
            w,
            cx,
            move |_, _, w, cx| {
                agents::update(&id, None)?;
                parent.update(cx, |s, cx| {
                    s.acp_form(acp::known(&id).then(|| id.clone()), w, cx)
                })?;
                Ok(Outcome::Done)
            },
        );
    }

    fn check_acp(&mut self, cx: &mut Context<Self>) {
        let helper = self.launchers.as_ref().map(|p| p.join("gladterm-acp"));
        let Some(f) = self.current_acp() else { return };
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
                if let Some(f) = t.current_acp()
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

    pub(super) fn acp_key(
        &mut self,
        key: &str,
        mods: Modifiers,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(f) = self.current_acp() else {
            return false;
        };
        let main = mods.secondary(cx);
        match key {
            "escape" => self.close(w, cx),
            "s" if main => self.save_acp(w, cx),
            "enter" if main => self.check_acp(cx),
            "n" if main => self.open_acp(None, w, cx),
            "up" | "down" if mods == Modifiers::default() && f.list.is_focused(w) => {
                let last = acp::entries().len().saturating_sub(1);
                let at = f.current();
                let next = if key == "up" {
                    at.saturating_sub(1)
                } else {
                    (at + 1).min(last)
                };
                f.highlighted = Some(next);
                f.scroll.scroll_to_item(next);
                cx.notify();
            }
            _ => return false,
        }
        true
    }
}
