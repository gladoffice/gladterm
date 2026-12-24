//! Hover is a preview. Neither opening it nor choosing a target changes focus.
pub(super) mod acp;
mod icons;
pub(super) mod terminal;
use super::{
    Action, Tabs,
    docks::{EDGES, Item, Side},
    layout::Axis,
    tip,
};
use crate::views::Kind;
use crate::{
    Handoff,
    chat::Harness,
    context_menu,
    i18n::{msg, tr},
    theme::Theme,
};
use gladterm_control::{Action as Cmd, program_name};
use gpui::{Context, MouseButton, MouseDownEvent, Pixels, Task, Window, div, prelude::*, px, rgb};
use std::{io, path::Path, time::Duration};

#[derive(Clone, Copy, PartialEq)]
enum Destination {
    Local(Option<(Axis, bool)>),
    Fixed(Side),
    Window,
}
impl Destination {
    fn initial(tools: bool) -> Self {
        if tools {
            Self::Fixed(Side::Left)
        } else {
            Self::Local(None)
        }
    }
}
impl Default for Destination {
    fn default() -> Self {
        Self::Local(None)
    }
}

#[derive(Default)]
pub(super) struct Launcher {
    pub anchor: Option<Pixels>,
    pub tools: super::tools::Hover,
    target: Destination,
    installed: acp::Installed,
    panes: bool,
    search: bool,
    over_button: bool,
    over_popup: bool,
    transition: Option<Task<()>>,
}

fn find(program: &str, title: &str) -> io::Result<String> {
    gladterm_control::AgentPath::detect()
        .find(program)
        .and_then(|path| path.into_os_string().into_string().ok())
        .ok_or_else(|| {
            io::Error::other(msg(
                "Install {} and add its directory to PATH, then reopen GladTerm.",
                &[&title],
            ))
        })
}

/// The command that starts an entry, and the event reader of one with Chat.
pub(super) fn command(
    plugin: &str,
    launchers: Option<&Path>,
) -> io::Result<(Vec<String>, Option<String>)> {
    if let Some((program, title)) = terminal::resolve(plugin) {
        let program = find(program, title)?;
        // The service can have another PATH than this window. An npm program
        // needs the Node.js installation beside it, which the helper adds.
        let helper = launchers
            .and_then(|bin| {
                bin.join(program_name("gladterm"))
                    .into_os_string()
                    .into_string()
                    .ok()
            })
            .ok_or_else(|| io::Error::other("Requires a local launcher"))?;
        let argv = vec![helper, "--internal-agent".into(), program];
        return Ok((argv, None));
    }
    let builtin = Harness::lookup(plugin);
    let acp = crate::worker::profile::acp_name(plugin).and_then(acp::resolve);
    let name = if acp.is_some() {
        "acp"
    } else {
        builtin.map_or("adapter", Harness::program)
    };
    let helper = launchers
        .ok_or_else(|| io::Error::other("Open a local tab to launch Chat."))?
        .join(program_name(&format!("gladterm-{name}")));
    if !helper.is_file() {
        return Err(io::Error::other(format!(
            "Reinstall GladTerm to restore {}.",
            helper.display()
        )));
    }
    let helper = helper
        .into_os_string()
        .into_string()
        .map_err(|_| io::Error::other("Use a UTF-8 install directory."))?;
    let mut argv = vec![helper, ".".into()];
    let (program, title, args, events) = if let Some(agent) = acp {
        (agent.program, agent.name, agent.args, plugin.to_owned())
    } else if let Some(h) = builtin {
        let program = h.program().to_owned();
        (program.clone(), h.title().into(), vec![], program)
    } else {
        let file = Path::new(plugin)
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| io::Error::other("Choose an installed Chat adapter."))?;
        argv.push(plugin.into());
        return Ok((argv, Some(file.to_owned())));
    };
    argv.push(find(&program, &title)?);
    argv.extend(args);
    Ok((argv, Some(events)))
}

impl Item {
    pub(super) fn icon(&self, size: f32) -> gpui::Div {
        match self {
            Self::Sessions(_) => crate::icon!("list-collapse", size),
            Self::Builtin(Kind::Files, _) => crate::icon!("folder-open", size),
            Self::Builtin(Kind::Editor, _) => crate::icon!("code-xml", size),
            Self::Builtin(Kind::Git, _) => crate::icon!("git-branch", size),
            Self::Inbox => crate::icon!("inbox", size),
            Self::Plugin(_) => crate::icon!("app-window", size),
            Self::Agent(_, saved) => saved.mark(size),
        }
    }
}

impl Tabs {
    pub(super) fn hover_launcher(
        &mut self,
        panes: bool,
        search: bool,
        over: &bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.launcher.panes != panes || self.launcher.search != search {
            if !over {
                return;
            }
            self.launcher = Launcher {
                panes,
                search,
                target: Destination::initial(panes),
                ..Default::default()
            };
            cx.notify();
        }
        if *over {
            self.launcher.tools = Default::default();
        }
        self.launcher.over_button = *over;
        self.update_launcher(w, cx);
    }

    fn update_launcher(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.launcher.transition = None;
        // A single move can enter the popup before GPUI reports leaving +.
        let over = self.launcher.over_button || self.launcher.over_popup;
        if over == self.launcher.anchor.is_some() {
            return;
        }
        let discover = over
            && !self.launcher.search
            && !self.launcher.panes
            && self.command_unavailable(Cmd::OpenCode, cx).is_none();
        // Allow a diagonal move from the button into the menu.
        self.launcher.transition = Some(cx.spawn_in(w, async move |this, cx| {
            async_io::Timer::after(Duration::from_millis(if over { 180 } else { 150 })).await;
            let installed = if discover {
                cx.background_spawn(async { acp::installed() }).await
            } else {
                acp::Installed::default()
            };
            let _ = this.update_in(cx, |tabs, w, cx| {
                tabs.launcher.installed = installed;
                if over
                    && w.is_window_hovered()
                    && tabs.panel.is_none()
                    && tabs.view_menu.is_none()
                    && tabs.drag.is_none()
                    && !cx.has_active_drag()
                {
                    tabs.launcher.anchor = Some(w.mouse_position().x);
                } else {
                    tabs.launcher.anchor = None;
                    tabs.launcher.target = Destination::initial(tabs.launcher.panes);
                }
                cx.notify();
            });
        }));
    }

    pub(super) fn render_launcher(
        &self,
        x: Pixels,
        w: &Window,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let ui = Theme::get(cx).ui();
        let tile = |id: gpui::SharedString| {
            div()
                .id(id)
                .role(gpui::Role::Button)
                .flex()
                .items_center()
                .justify_center()
                .size(px(36.))
                .rounded_md()
                .cursor_pointer()
                .hover(|s| s.bg(rgb(ui.hover)))
                .active(|s| s.bg(rgb(ui.selected)))
        };
        let width = if self.launcher.search { 306. } else { 260. };
        let inset = if self.launcher.search {
            width / 2.
        } else {
            110.
        };
        let popup = context_menu::popup(cx)
            .id("launch-menu")
            .absolute()
            .left(
                (x - px(inset))
                    .min(w.viewport_size().width - px(width + 6.))
                    .max(px(6.)),
            )
            .top(px((crate::BAR + 32.) / 2.))
            .w(px(width))
            .p(px(10.))
            .gap(px(7.))
            .occlude()
            .on_hover(cx.listener(|tabs, over: &bool, w, cx| {
                tabs.launcher.over_popup = *over;
                tabs.update_launcher(w, cx);
            }))
            .on_mouse_down_out(cx.listener(|tabs, _, _, cx| {
                tabs.launcher = Default::default();
                cx.notify();
            }))
            .on_any_mouse_down(|_, w, cx| {
                w.prevent_default();
                cx.stop_propagation();
            });
        if self.launcher.search {
            return popup
                .gap_1()
                .children(super::search_window::SECTIONS.map(|(mode, label)| {
                    div()
                        .id(label)
                        .role(gpui::Role::MenuItem)
                        .aria_label(tr(label))
                        .flex()
                        .items_center()
                        .rounded_md()
                        .py_1()
                        .px_2()
                        .gap_2()
                        .cursor_pointer()
                        .hover(|s| s.bg(rgb(ui.hover)))
                        .on_click(cx.listener(move |tabs, _, w, cx| {
                            tabs.choose_action(Action::Run(mode), w, cx)
                        }))
                        .child(div().flex_1().min_w_0().truncate().child(tr(label)))
                        .child(div().text_color(rgb(ui.muted)).child(self.keys.label(mode)))
                }));
        }
        let selected = self.launcher.target;
        let launch = move |reader| match selected {
            Destination::Local(split) => Action::Launch(reader, split),
            Destination::Window => Action::NewWindow(reader),
            Destination::Fixed(_) => unreachable!(),
        };
        let row = || div().flex().items_center().justify_center().w_full();
        let installed = &self.launcher.installed;
        let mut programs = row().gap(px(8.));
        if self.command_unavailable(Cmd::NewTab, cx).is_none() {
            let label = tr("Terminal");
            programs = programs.child(
                tile(Cmd::NewTab.id().into())
                    .aria_label(label)
                    .tooltip(tip(label))
                    .child(icons::terminal(ui.text))
                    .on_click(cx.listener(move |tabs, _, w, cx| {
                        tabs.choose_action(launch(None), w, cx);
                    })),
            );
        }
        let agent_tile = |agent: &terminal::Tile| {
            let choices = agent.choices();
            let reader = choices[0].1.clone();
            tile(reader.clone().into())
                .aria_label(agent.label())
                .tooltip(tip(agent.hint()))
                .child(
                    crate::icons::agent_mark(agent.id(), 22.)
                        .unwrap_or_else(|| crate::icon!("bot", 22.)),
                )
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |tabs, e: &MouseDownEvent, w, cx| {
                        w.prevent_default();
                        cx.stop_propagation();
                        let mut menu = context_menu::Actions::new(e.position, vec![]);
                        for (label, reader) in &choices {
                            let action = launch(Some(reader.clone()));
                            menu.push(tr(label), "", Some(Handoff::Tab(action)));
                        }
                        tabs.show_menu(menu, w, cx);
                    }),
                )
                .on_click(cx.listener(move |tabs, _, w, cx| {
                    tabs.choose_action(launch(Some(reader.clone())), w, cx);
                }))
        };
        let local = self.command_unavailable(Cmd::OpenCode, cx).is_none();
        if local {
            programs = programs.children(installed.featured.iter().map(agent_tile));
        }
        let mut extras = div()
            .id("installed-agents")
            .flex()
            .flex_col()
            .gap_1()
            // Leave both fixed rows reachable even at the minimum window height.
            .max_h((w.viewport_size().height - px(215.)).clamp(px(36.), px(156.)))
            .overflow_y_scroll();
        for group in installed.agents.chunks(5) {
            extras = extras.child(
                row()
                    .gap(px(4.))
                    .flex_none()
                    .children(group.iter().map(agent_tile)),
            );
        }
        let mut tools = row().gap(px(4.));
        for item in [
            Item::Sessions(0),
            Item::Builtin(Kind::Files, 0),
            Item::Builtin(Kind::Editor, 0),
            Item::Builtin(Kind::Git, 0),
            Item::Inbox,
        ] {
            let label = gpui::SharedString::from(item.title().to_owned());
            tools = tools.child(
                tile(label.clone())
                    .aria_label(label.clone())
                    .tooltip(tip(label))
                    .child(item.icon(21.))
                    .on_click(cx.listener(move |tabs, _, w, cx| {
                        let item = item.fresh();
                        if selected != Destination::Window
                            && matches!(item, Item::Builtin(Kind::Files, _))
                        {
                            tabs.docks.initial_folder = tabs.files_folder(cx);
                        }
                        match selected {
                            Destination::Window => tabs.new_tool_window(item.clone(), w, cx),
                            Destination::Local(split) => {
                                tabs.launch_tool(item.clone(), split, w, cx)
                            }
                            Destination::Fixed(side) => tabs.place_fixed(item.clone(), side, w, cx),
                        }
                    })),
            );
        }
        let mut targets = row().justify_start().gap(px(4.));
        let mut destinations = [
            (Some((Axis::Across, true)), "Split left"),
            (Some((Axis::Across, false)), "Split right"),
            (Some((Axis::Down, false)), "Split below"),
            (Some((Axis::Down, true)), "Split above"),
            (None, "New tab"),
        ];
        if !self.launcher.panes {
            destinations.rotate_right(1);
        }
        for (split, name) in destinations {
            let enabled = split.is_none_or(|(axis, _)| self.can_split(axis, w));
            let hint = tr(if enabled {
                name
            } else if self.groups.is_empty() {
                "Open a tab first"
            } else {
                "Enlarge this pane or close another view before splitting it again."
            });
            targets = targets.child(
                tile(name.into())
                    .aria_label(tr(name))
                    .aria_toggled((selected == Destination::Local(split)).into())
                    .tooltip(tip(hint))
                    .when(selected == Destination::Local(split), |s| {
                        s.bg(rgb(ui.selected)).border_1().border_color(rgb(ui.link))
                    })
                    .child(icons::target(
                        split,
                        if selected == Destination::Local(split) {
                            ui.link
                        } else {
                            ui.text
                        },
                    ))
                    .when(!enabled, |s| {
                        s.aria_description(hint).opacity(0.35).cursor_default()
                    })
                    .when(enabled, |s| {
                        s.on_click(cx.listener(move |tabs, _, _, cx| {
                            tabs.launcher.target = Destination::Local(split);
                            cx.notify();
                        }))
                    }),
            );
        }
        let active = selected == Destination::Window;
        targets = targets.child(
            tile("new-window".into())
                .aria_label(tr("New window"))
                .aria_toggled(active.into())
                .tooltip(tip(tr("New window")))
                .when(active, |s| {
                    s.bg(rgb(ui.selected)).border_1().border_color(rgb(ui.link))
                })
                .child(
                    gpui::svg()
                        .data(include_bytes!("../../../assets/new-window.svg"))
                        .size(px(22.))
                        .text_color(rgb(if active { ui.link } else { ui.text })),
                )
                .on_click(cx.listener(|t, _, _, cx| {
                    t.launcher.target = Destination::Window;
                    cx.notify();
                })),
        );
        let divider = || div().w_full().h(px(1.)).bg(rgb(ui.border));
        let popup = if self.launcher.panes {
            popup.child(tools)
        } else {
            popup
                .child(programs)
                .when(!installed.agents.is_empty() && local, |s| {
                    s.child(crate::scrollbar::Panel(extras))
                })
                .children(
                    installed
                        .error
                        .clone()
                        .map(|e| div().text_color(rgb(ui.error)).child(e)),
                )
        };
        let popup = popup.child(divider());
        popup
            .when(self.launcher.panes, |popup| {
                let mut fixed = row().justify_start().gap(px(4.));
                for side in EDGES {
                    let name = match side {
                        Side::Left => "Fixed left dock",
                        Side::Right => "Fixed right dock",
                        Side::Bottom => "Fixed bottom dock",
                    };
                    let active = selected == Destination::Fixed(side);
                    fixed = fixed.child(
                        tile(name.into())
                            .aria_label(tr(name))
                            .aria_toggled(active.into())
                            .tooltip(tip(tr(name)))
                            .when(active, |s| {
                                s.bg(rgb(ui.selected)).border_1().border_color(rgb(ui.link))
                            })
                            .child(icons::fixed(side, if active { ui.link } else { ui.text }))
                            .on_click(cx.listener(move |tabs, _, _, cx| {
                                tabs.launcher.target = Destination::Fixed(side);
                                cx.notify();
                            })),
                    );
                }
                popup.child(fixed)
            })
            .child(targets)
    }
}
