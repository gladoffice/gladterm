//! Hover is a preview. Neither opening it nor choosing a target changes focus.
//! A shortcut opens the same menu with the keyboard in it.
pub(crate) mod acp;
mod icons;
pub(crate) mod terminal;
use super::{
    Action, Tabs,
    docks::{EDGES, Item, Side},
    layout::Axis,
    tip,
};
use crate::views::Kind;
use crate::{
    Handoff,
    agents::{self, Agent, Launch},
    button::{first_stop, keyboard, step},
    chat::Harness,
    context_menu,
    i18n::{msg, tr},
    theme::Theme,
};
use gladterm_control::{Action as Cmd, program_name};
use gpui::{
    Context, FocusHandle, KeyDownEvent, Modifiers, MouseButton, MouseDownEvent, Pixels,
    ScrollHandle, SharedString, Task, Window, div, prelude::*, px, rgb,
};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    io,
    path::Path,
    time::Duration,
};

/// The rows of tiles from top to bottom, as tab indices. The rows of installed
/// agents have the numbers between these.
const FIRST_ROW: isize = 0;
const DOCKS: isize = 1000;
const TARGETS: isize = 1001;
/// A tile that the keyboard skips.
const DISABLED: isize = -1;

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

/// The keyboard is in the menu.
struct Keyboard {
    focus: FocusHandle,
    first: FocusHandle,
    /// The other tiles that were drawn, to name the one with the focus.
    tiles: RefCell<HashMap<SharedString, FocusHandle>>,
    previous: Option<FocusHandle>,
}

#[derive(Default)]
pub(super) struct Launcher {
    keyboard: Option<Keyboard>,
    scroll: ScrollHandle,
    pub anchor: Option<Pixels>,
    pub preview: super::preview::Preview,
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
/// `start` has arguments for this start only. `picked` is what the entry was
/// when the caller chose it.
pub(super) fn command(
    plugin: &str,
    picked: Option<Agent>,
    start: Vec<String>,
    launchers: Option<&Path>,
) -> io::Result<(Vec<String>, Option<String>, Option<Launch>)> {
    let launchers =
        launchers.ok_or_else(|| io::Error::other("Open a local tab to launch Chat."))?;
    if let Some(id) = terminal::entry(plugin) {
        // An old tab can name an agent that the user removed since.
        let found = picked.or_else(|| agents::Kind::Tui.resolve(id));
        let agent = found.unwrap_or_else(|| Agent {
            name: id.into(),
            program: id.into(),
            ..Default::default()
        });
        let program = find(&agent.program, &agent.name)?;
        let launch = Launch {
            entry: id.into(),
            unasked: agent.looser(),
        };
        let args = terminal::join(start, agent.args);
        let chat = terminal::chat(&agent.program);
        let helper = helper(launchers, chat.map_or("gladterm", helper_name))?;
        let (argv, events) = terminal_command(helper, chat, program, args);
        return Ok((argv, events, Some(launch)));
    }
    let acp = crate::worker::profile::acp_name(plugin)
        .and_then(|id| picked.or_else(|| agents::Kind::Acp.resolve(id)));
    let name = if acp.is_some() {
        "gladterm-acp"
    } else {
        "gladterm-adapter"
    };
    let mut argv = vec![helper(launchers, name)?, ".".into()];
    let Some(agent) = acp else {
        let file = Path::new(plugin)
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| io::Error::other("Choose an installed Chat adapter."))?;
        argv.push(plugin.into());
        argv.extend(start);
        return Ok((argv, Some(file.to_owned()), None));
    };
    argv.push(find(&agent.program, &agent.name)?);
    let launch = Launch {
        entry: plugin.into(),
        unasked: agent.looser(),
    };
    argv.extend(agent.args);
    argv.extend(start);
    Ok((argv, Some(plugin.to_owned()), Some(launch)))
}

fn helper_name(harness: Harness) -> &'static str {
    match harness {
        Harness::Claude => "gladterm-claude",
        Harness::Codex => "gladterm-codex",
        Harness::OpenCode | Harness::Agy => "gladterm-acp",
    }
}

fn helper(launchers: &Path, name: &str) -> io::Result<String> {
    let helper = launchers.join(program_name(name));
    if !helper.is_file() {
        return Err(io::Error::other(format!(
            "Reinstall GladTerm to restore {}.",
            helper.display()
        )));
    }
    helper
        .into_os_string()
        .into_string()
        .map_err(|_| io::Error::other("Use a UTF-8 install directory."))
}

/// How a program starts in a terminal, with its launcher if it has Chat.
fn terminal_command(
    helper: String,
    chat: Option<Harness>,
    program: String,
    args: Vec<String>,
) -> (Vec<String>, Option<String>) {
    let mut argv = vec![helper];
    match chat {
        // The service can have another PATH than this window. An npm program
        // needs the Node.js installation beside it, which the helper adds.
        None => argv.push("--internal-agent".into()),
        Some(Harness::OpenCode) => argv.extend(["--opencode".into(), ".".into()]),
        Some(_) => argv.push(".".into()),
    }
    argv.push(program);
    argv.extend(args);
    (argv, chat.map(|harness| harness.program().to_owned()))
}

impl Item {
    pub(super) fn icon(&self, size: f32) -> gpui::Div {
        match self {
            Self::Sessions(_) => crate::icon!("list-collapse", size),
            Self::Builtin(Kind::Files, _) => crate::icon!("folder-open", size),
            Self::Builtin(Kind::Editor, _) => crate::icon!("code-xml", size),
            Self::Builtin(Kind::Git, _) => crate::icon!("git-branch", size),
            Self::Plugin(_) => crate::icon!("app-window", size),
            Self::Host(..) => crate::icon!("server", size),
            Self::Agent(_, saved) => saved.mark(size),
        }
    }
}

fn row(w: &Window, cx: &gpui::App) -> Option<isize> {
    w.focused(cx).map(|focus| focus.tab_index)
}

/// Move to the first tile of the next or previous row.
fn step_row(back: bool, w: &mut Window, cx: &mut gpui::App) {
    // A menu has far fewer tiles. This ends the search if it has only one row.
    const TILES: usize = 1000;
    let start = row(w, cx);
    for _ in 0..TILES {
        step(back, w, cx);
        if row(w, cx) != start {
            break;
        }
    }
    let found = row(w, cx);
    if back && found != start {
        for _ in 0..TILES {
            step(true, w, cx);
            if row(w, cx) != found {
                return step(false, w, cx);
            }
        }
    }
}

impl Keyboard {
    // The first tile has the focus before it is drawn.
    fn focused(&self, w: &Window, cx: &gpui::App) -> bool {
        self.first.is_focused(w) || self.focus.contains_focused(w, cx)
    }
}

impl Tabs {
    /// Open the menu of + or New pane with the keyboard in it, or close it.
    pub(super) fn open_launcher(&mut self, panes: bool, w: &mut Window, cx: &mut Context<Self>) {
        let same = self.launcher.keyboard.is_some() && self.launcher.panes == panes;
        self.close_launcher(w, cx);
        self.dismiss_menu(w, cx);
        if same {
            return;
        }
        // A disconnected tab offers no programs, only destinations.
        let start = if panes || self.command_unavailable(Cmd::NewTab, cx).is_none() {
            FIRST_ROW
        } else {
            TARGETS
        };
        let first = cx.focus_handle().tab_stop(true).tab_index(start);
        self.launcher = Launcher {
            panes,
            target: Destination::initial(panes),
            anchor: Some(w.viewport_size().width / 2.),
            keyboard: Some(Keyboard {
                focus: cx.focus_handle(),
                previous: keyboard(w, cx),
                first: first.clone(),
                tiles: RefCell::default(),
            }),
            ..Default::default()
        };
        w.focus(&first, cx);
        if !panes && self.command_unavailable(Cmd::OpenCode, cx).is_none() {
            // The agents appear as soon as they are found.
            self.launcher.transition = Some(cx.spawn(async move |this, cx| {
                let installed = cx.background_spawn(async { acp::offered() }).await;
                let _ = this.update(cx, |tabs, cx| {
                    tabs.launcher.installed = installed;
                    cx.notify();
                });
            }));
        }
        cx.notify();
    }

    /// Close the menu. If the keyboard is in it, it returns where it was.
    pub(super) fn close_launcher(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let launcher = std::mem::take(&mut self.launcher);
        if launcher.anchor.is_some() || launcher.preview.popup.is_some() {
            cx.notify();
        }
        if let Some(keyboard) = launcher.keyboard
            && keyboard.focused(w, cx)
        {
            self.refocus(keyboard.previous, w, cx);
        }
    }

    /// Whether the open menu took the key. GPUI presses the focused tile.
    pub(super) fn launcher_key(
        &mut self,
        e: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(keyboard) = &self.launcher.keyboard else {
            return false;
        };
        if !keyboard.focused(w, cx) {
            self.close_launcher(w, cx);
            return false;
        }
        let k = &e.keystroke;
        let plain = k.modifiers == Modifiers::default();
        let shift = k.modifiers == Modifiers::shift();
        match k.key.as_str() {
            "enter" | "space" if plain && !e.is_held => return true,
            "tab" if plain || shift => step(shift, w, cx),
            "left" | "right" if plain => step(k.key == "left", w, cx),
            "up" | "down" if plain => step_row(k.key == "up", w, cx),
            "escape" if !e.is_held => {
                self.swallow_held = true;
                self.close_launcher(w, cx)
            }
            _ if e.is_held => {}
            _ => {
                if let Some(cmd @ (Cmd::TabMenu | Cmd::PaneMenu)) = self.keys.pressed(e) {
                    self.open_launcher(cmd == Cmd::PaneMenu, w, cx);
                }
            }
        }
        if let Some(row) = row(w, cx).filter(|row| (1..DOCKS).contains(row)) {
            self.launcher.scroll.scroll_to_item(row as usize - 1);
        }
        w.prevent_default();
        cx.stop_propagation();
        cx.notify();
        true
    }

    pub(super) fn launcher_has_keyboard(&self) -> bool {
        self.launcher.keyboard.is_some()
    }

    pub(super) fn hover_launcher(
        &mut self,
        panes: bool,
        search: bool,
        over: &bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.launcher.keyboard.is_some() {
            return;
        }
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
            self.launcher.preview = Default::default();
        }
        self.launcher.over_button = *over;
        self.update_launcher(w, cx);
    }

    fn update_launcher(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.launcher.keyboard.is_some() {
            return;
        }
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
                cx.background_spawn(async { acp::offered() }).await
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
        let keyboard = self.launcher.keyboard.as_ref();
        let first = Cell::new(keyboard.map(|keyboard| &keyboard.first));
        let focused = Cell::new(None);
        let tile = |id: SharedString, label: SharedString, row: isize| {
            div()
                .id(id.clone())
                .role(gpui::Role::Button)
                .aria_label(label.clone())
                .flex()
                .items_center()
                .justify_center()
                .relative()
                .size(px(36.))
                .rounded_md()
                .cursor_pointer()
                .hover(|s| s.bg(rgb(ui.hover)))
                .active(|s| s.bg(rgb(ui.selected)))
                .when_some(keyboard.filter(|_| row != DISABLED), |tile, keyboard| {
                    let mut tiles = keyboard.tiles.borrow_mut();
                    let focus = match first.get().filter(|first| row == first.tab_index) {
                        Some(focus) => {
                            first.set(None);
                            focus
                        }
                        None => tiles
                            .entry(id)
                            .or_insert_with(|| cx.focus_handle().tab_stop(true).tab_index(row)),
                    };
                    if focus.is_focused(w) {
                        focused.set(Some(label));
                    }
                    first_stop(tile, focus, cx)
                })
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
            .when_some(keyboard, |popup, keyboard| {
                popup.track_focus(&keyboard.focus)
            })
            .on_hover(cx.listener(|tabs, over: &bool, w, cx| {
                tabs.launcher.over_popup = *over;
                tabs.update_launcher(w, cx);
            }))
            .on_mouse_down_out(cx.listener(|tabs, _, w, cx| tabs.close_launcher(w, cx)))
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
        // Only one of these two rows is shown.
        let (programs_row, tools_row) = if self.launcher.panes {
            (DISABLED, FIRST_ROW)
        } else {
            (FIRST_ROW, DISABLED)
        };
        let installed = &self.launcher.installed;
        let mut programs = row().gap(px(8.));
        if self.command_unavailable(Cmd::NewTab, cx).is_none() {
            let label = tr("Terminal");
            programs = programs.child(
                tile(Cmd::NewTab.id().into(), label.into(), programs_row)
                    .tooltip(tip(label))
                    .child(icons::terminal(ui.text))
                    .on_click(cx.listener(move |tabs, _, w, cx| {
                        tabs.choose_action(launch(None), w, cx);
                    })),
            );
        }
        let agent_tile = |agent: &terminal::Tile, row: isize| {
            let choices = agent.choices();
            let reader = choices[0].1.clone();
            let logo = agent.logo();
            tile(reader.clone().into(), agent.label().into(), row)
                .tooltip(tip(agent.hint()))
                .child(
                    crate::icons::agent_mark(&logo, 22.)
                        .unwrap_or_else(|| crate::icon!("bot", 22.)),
                )
                // The others open their own program.
                .when(agent.terminal.is_none(), |s| s.child(icons::acp(&ui)))
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |tabs, e: &MouseDownEvent, w, cx| {
                        w.prevent_default();
                        cx.stop_propagation();
                        let mut menu = context_menu::Actions::new(e.position, vec![]);
                        for (label, reader) in &choices {
                            let action = launch(Some(reader.clone()));
                            let item = menu.push(label.clone(), "", Some(Handoff::Tab(action)));
                            item.logo = Some(reader.clone().into());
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
            programs = programs.children(
                installed
                    .featured
                    .iter()
                    .map(|agent| agent_tile(agent, programs_row)),
            );
        }
        let name_line = if keyboard.is_some() { 27. } else { 0. };
        let mut extras = div()
            .id("installed-agents")
            .flex()
            .flex_col()
            .gap_1()
            // Leave both fixed rows reachable even at the minimum window height.
            .max_h((w.viewport_size().height - px(215. + name_line)).clamp(px(36.), px(156.)))
            .track_scroll(&self.launcher.scroll)
            .overflow_y_scroll();
        for (group, i) in installed.agents.chunks(5).zip(1..) {
            extras = extras.child(
                row()
                    .gap(px(4.))
                    .flex_none()
                    .children(group.iter().map(|agent| agent_tile(agent, i))),
            );
        }
        let mut tools = row().gap(px(4.));
        for item in [
            Item::Sessions(0),
            Item::Builtin(Kind::Files, 0),
            Item::Builtin(Kind::Editor, 0),
            Item::Builtin(Kind::Git, 0),
        ] {
            let label = SharedString::from(item.title().to_owned());
            tools = tools.child(
                tile(label.clone(), label.clone(), tools_row)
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
                tile(
                    name.into(),
                    tr(name).into(),
                    if enabled { TARGETS } else { DISABLED },
                )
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
                    crate::button::disabled(s)
                        .aria_description(hint)
                        .opacity(0.35)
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
            tile("new-window".into(), tr("New window").into(), TARGETS)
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
                    s.child(extras.children(crate::scrollbar::vertical(&self.launcher.scroll, cx)))
                })
                .children(installed.error.clone().map(|e| {
                    div()
                        .text_color(rgb(ui.error))
                        .child(crate::speech::news(e))
                }))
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
                        tile(name.into(), tr(name).into(), DOCKS)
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
            // The mouse gets the names from tooltips.
            .when(keyboard.is_some(), |popup| {
                popup.child(
                    div()
                        .h(px(20.))
                        .line_height(px(20.))
                        .text_center()
                        .truncate()
                        .children(focused.take()),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arguments_of_an_agent_reach_its_program() {
        let start = |chat| {
            let args = vec!["--model".into(), "opus".into()];
            let (argv, events) = terminal_command("helper".into(), chat, "/bin/x".into(), args);
            (argv.join(" "), events)
        };
        let end = "/bin/x --model opus";
        assert_eq!(
            start(None),
            (format!("helper --internal-agent {end}"), None)
        );
        for harness in [Harness::Claude, Harness::Codex] {
            let events = Some(harness.program().to_owned());
            assert_eq!(start(Some(harness)), (format!("helper . {end}"), events));
        }
        assert_eq!(
            start(Some(Harness::OpenCode)),
            (
                format!("helper --opencode . {end}"),
                Some("opencode".into())
            )
        );
    }
}
