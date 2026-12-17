//! Hover is a preview. Neither opening it nor choosing a target changes focus.
pub(super) mod acp;
mod icons;
use super::{Action, Tabs, layout::Axis, tip};
use crate::{context_menu, i18n::tr, theme::Theme};
use gladterm_control::Action as Cmd;
use gpui::{Context, Pixels, Task, Window, div, prelude::*, px, rgb};
use std::time::Duration;

#[derive(Default)]
pub(super) struct Launcher {
    pub anchor: Option<Pixels>,
    pub target: Option<(Axis, bool)>,
    agents: Vec<&'static acp::Preset>,
    over_button: bool,
    over_popup: bool,
    transition: Option<Task<()>>,
}

impl Tabs {
    pub(super) fn hover_plus(&mut self, over: &bool, w: &mut Window, cx: &mut Context<Self>) {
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
            && self
                .pages
                .get(self.current)
                .is_some_and(|(_, p)| self.unavailable(Cmd::OpenCode, p.read(cx)).is_none());
        // Allow a diagonal move from the button into the menu.
        self.launcher.transition = Some(cx.spawn_in(w, async move |this, cx| {
            async_io::Timer::after(Duration::from_millis(if over { 180 } else { 150 })).await;
            let agents = if discover {
                cx.background_spawn(async { acp::installed() }).await
            } else {
                Vec::new()
            };
            let _ = this.update_in(cx, |tabs, w, cx| {
                tabs.launcher.agents = agents;
                if over && tabs.panel.is_none() && tabs.app_menu.is_none() && tabs.drag.is_none() {
                    tabs.launcher.anchor = Some(w.mouse_position().x);
                } else {
                    tabs.launcher.anchor = None;
                    tabs.launcher.target = None;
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
        let tile = |name: &'static str| {
            div()
                .id(name)
                .flex()
                .items_center()
                .justify_center()
                .size(px(36.))
                .rounded_md()
                .cursor_pointer()
                .hover(|s| s.bg(rgb(ui.hover)))
        };
        let target = self.launcher.target;
        let page = self.pages[self.current].1.read(cx);
        let row = || div().flex().items_center().justify_center().w_full();
        let mut programs = row().gap(px(8.));
        for cmd in [Cmd::NewTab, Cmd::Claude, Cmd::Codex, Cmd::OpenCode] {
            if self.unavailable(cmd, page).is_some() {
                continue;
            }
            programs = programs.child(
                tile(cmd.id())
                    .role(gpui::Role::Button)
                    .aria_label(tr(cmd.spec().title))
                    .tooltip(tip(tr(cmd.spec().title)))
                    .child(icons::program(cmd, ui.text))
                    .on_click(cx.listener(move |tabs, _, w, cx| {
                        tabs.choose_action(
                            Action::Launch(super::Placement::reader(cmd), target),
                            w,
                            cx,
                        );
                    })),
            );
        }
        let mut extras = div()
            .id("installed-agents")
            .flex()
            .flex_col()
            .gap_1()
            .max_h((w.viewport_size().height - px(170.)).clamp(px(36.), px(156.)))
            .overflow_y_scroll();
        for group in self
            .launcher
            .agents
            .chunks(if cfg!(feature = "distribution") { 1 } else { 5 })
        {
            let mut line = row().gap(px(4.)).flex_none();
            for &agent in group {
                let name = format!("{} · ACP", agent.name);
                let label = format!("{name}    {} {}", agent.program, agent.args.join(" "));
                line = line.child(
                    tile(agent.reader)
                        .role(gpui::Role::Button)
                        .aria_label(name)
                        .tooltip(tip(label))
                        .child(crate::icons::agent_mark(agent.program, 22.).unwrap())
                        .when(cfg!(feature = "distribution"), |d| {
                            d.w_full().gap_2().child(agent.name)
                        })
                        .on_click(cx.listener(move |tabs, _, w, cx| {
                            tabs.choose_action(Action::Launch(Some(agent.reader), target), w, cx);
                        })),
                );
            }
            extras = extras.child(line);
        }
        let mut targets = row().gap(px(4.));
        for (split, name) in [
            (None, "Main · New tab"),
            (Some((Axis::Across, true)), "Split left"),
            (Some((Axis::Across, false)), "Split right"),
            (Some((Axis::Down, true)), "Split above"),
            (Some((Axis::Down, false)), "Split below"),
        ] {
            let enabled = split.is_none_or(|(axis, _)| self.can_split(axis, w));
            targets = targets.child(
                tile(name)
                    .tooltip(tip(tr(if enabled {
                        name
                    } else {
                        "Enlarge this pane or close another view before splitting it again."
                    })))
                    .when(target == split, |s| {
                        s.bg(rgb(ui.selected)).border_1().border_color(rgb(ui.link))
                    })
                    .child(icons::target(
                        split,
                        if target == split { ui.link } else { ui.text },
                    ))
                    .when(!enabled, |s| s.opacity(0.35).cursor_default())
                    .when(enabled, |s| {
                        s.on_click(cx.listener(move |tabs, _, _, cx| {
                            tabs.launcher.target = split;
                            cx.notify();
                        }))
                    }),
            );
        }
        context_menu::popup(cx)
            .id("launch-menu")
            .absolute()
            .left(
                (x - px(110.))
                    .min(w.viewport_size().width - px(226.))
                    .max(px(6.)),
            )
            .top(px((crate::BAR + 32.) / 2.))
            .w(px(220.))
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
            })
            .child(programs)
            .when(
                !self.launcher.agents.is_empty() && self.unavailable(Cmd::OpenCode, page).is_none(),
                |s| s.child(extras),
            )
            .child(div().w_full().h(px(1.)).bg(rgb(ui.border)))
            .child(targets)
    }
}
