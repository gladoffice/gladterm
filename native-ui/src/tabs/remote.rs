//! SSH destination management. OpenSSH owns authentication and known hosts.
//! A destination is selected explicitly. Merely loading a profile never dials it.
mod device;
mod share;
mod tunnel;
use super::{Tabs, settings_window::SettingsWindow};
use crate::{
    chat_view::{Draft, TextEdit},
    i18n::{msg, tr},
    theme::Theme,
};
use gladterm_control::commands::host::Pairing;
use gpui::{
    App, Context, Div, Entity, FontWeight, KeyDownEvent, Modifiers, Window, div, prelude::*, px,
    rgb,
};
use std::{
    fs, io,
    path::PathBuf,
    process::{ChildStdin, ChildStdout, Command, Stdio},
};
pub(super) use tunnel::Host;
pub(crate) use tunnel::Route;

/// Keep the receiver until Stop or Disconnect. Even cancellation during
/// startup leaves the worker responsible for ending and reaping the child.
fn helper(
    mut cmd: Command,
    executor: &gpui::BackgroundExecutor,
) -> async_channel::Receiver<io::Result<(ChildStdin, ChildStdout)>> {
    let (pipes, connection) = async_channel::bounded(1);
    executor
        .spawn(async move {
            let child = cmd
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn();
            match child {
                Ok(mut child) => {
                    let io = (child.stdin.take().unwrap(), child.stdout.take().unwrap());
                    if pipes.try_send(Ok(io)).is_ok() {
                        pipes.closed().await;
                    }
                    let _ = child.kill();
                    let _ = child.wait();
                }
                Err(error) => {
                    let _ = pipes.try_send(Err(error));
                }
            }
        })
        .detach();
    connection
}

#[cfg(all(test, target_os = "linux"))]
#[test]
fn quiet_window_disconnect_reaps_the_workers_helper() {
    use std::{io::BufRead, time::Duration};
    let executor = gpui_platform::background_executor();
    let mut cmd = Command::new("/bin/sh");
    cmd.args(["-c", "echo $$; read -r line"]);
    let connection = helper(cmd, &executor);
    let (_input, output) = connection.recv_blocking().unwrap().unwrap();
    let pid = io::BufReader::new(output).lines().next().unwrap().unwrap();
    let child = PathBuf::from(format!("/proc/{pid}"));
    assert!(child.exists());
    assert!(
        !fs::read_to_string("/proc/thread-self/children")
            .unwrap()
            .split_whitespace()
            .any(|id| id == pid)
    );
    drop(connection);
    for _ in 0..200 {
        if !child.exists() {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("Helper still present after disconnect");
}

fn location() -> io::Result<PathBuf> {
    Ok(crate::plugin_paths::config_dir()?.join("hosts.json"))
}

pub(super) fn saved() -> io::Result<Vec<Host>> {
    let path = location()?;
    match fs::File::open(path) {
        Ok(f) => parse(io::BufReader::new(f)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(vec![]),
        Err(e) => Err(e),
    }
}

fn parse(reader: impl io::Read) -> io::Result<Vec<Host>> {
    let hosts: Vec<Host> = serde_json::from_reader(reader)?;
    let mut targets = std::collections::HashSet::new();
    for host in &hosts {
        host.validate().map_err(io::Error::other)?;
        if !targets.insert(&host.target) {
            return Err(io::Error::other(tr(
                "That name is taken. Choose a different name.",
            )));
        }
    }
    Ok(hosts)
}

pub(super) fn save_source(text: &str) -> io::Result<()> {
    persist(parse(text.as_bytes())?).map(drop)
}

pub(super) fn update_profile(host: &Host, forget: bool) -> io::Result<Vec<Host>> {
    let mut list = saved()?;
    list.retain(|entry| entry.target != host.target);
    if !forget {
        list.push(host.clone());
    }
    persist(list)
}

fn persist(list: Vec<Host>) -> io::Result<Vec<Host>> {
    let data = serde_json::to_vec_pretty(&list)?;
    crate::theme::write(&location()?, &data, true).map_err(io::Error::other)?;
    Ok(list)
}

fn launcher() -> io::Result<std::process::Command> {
    let bin = std::env::var_os("GLADTERM_LAUNCHERS")
        .ok_or_else(|| io::Error::other("Open a local GladTerm window."))?;
    let program = PathBuf::from(bin).join(gladterm_control::program_name("gladterm"));
    let mut cmd = std::process::Command::new(program);
    gladterm_control::without_console(&mut cmd);
    Ok(cmd)
}

enum Mode {
    Share(Entity<share::Share>),
    Join(Entity<device::Device>),
}

pub(super) struct Hosts {
    pairing: Option<Mode>,
    pub(super) profiles: Vec<Host>,
    scroll: gpui::ScrollHandle,
    highlighted: Option<usize>,
    target: Entity<Draft>,
    socket: Entity<Draft>,
    error: Option<String>,
}

impl Hosts {
    pub(super) fn new(cx: &mut Context<SettingsWindow>) -> Self {
        let mut input = |text: String, placeholder: &str| {
            cx.new(|cx| {
                let mut field = Draft::terminal_field("SSH", tr(placeholder), cx);
                field.set_text(text, cx);
                field.focus = field.focus.tab_stop(true);
                field
            })
        };
        let (profiles, error) = match saved() {
            Ok(v) => (v, None),
            Err(e) => (vec![], Some(msg("Check gladterm/hosts.json. {}", &[&e]))),
        };
        Self {
            profiles,
            scroll: Default::default(),
            highlighted: None,
            pairing: None,
            target: input(String::new(), "SSH alias or user@host"),
            socket: input(
                crate::platform::local::suggested_remote_socket(),
                "/absolute/path/to/control",
            ),
            error,
        }
    }

    fn edit(&mut self, host: &Host, cx: &mut Context<SettingsWindow>) {
        self.target
            .update(cx, |draft, cx| draft.set_text(host.target.clone(), cx));
        self.socket
            .update(cx, |draft, cx| draft.set_text(host.socket.clone(), cx));
        self.error = None;
    }

    /// Follow a change that a command made in the saved list.
    pub(super) fn refresh(&mut self, list: Vec<Host>) {
        self.highlighted = None;
        self.profiles = list;
    }

    /// Never a code, an address or a key.
    pub(super) fn pairing(&self, cx: &App) -> Pairing {
        let (sharing, control) = match &self.pairing {
            Some(Mode::Share(view)) => view.read(cx).sharing(),
            _ => ("off", false),
        };
        Pairing {
            sharing: sharing.into(),
            devices: (sharing == "connected").into(),
            control,
            joined: matches!(&self.pairing, Some(Mode::Join(view)) if view.read(cx).joined()),
        }
    }

    pub(super) fn failed(
        &mut self,
        host: &Host,
        error: io::Error,
        cx: &mut Context<SettingsWindow>,
    ) {
        self.edit(host, cx);
        self.error = Some(msg(
            "{} · {} Check the host socket and StreamLocal forwarding.",
            &[&host.target, &error],
        ));
    }

    pub(super) fn focus_socket(&self, w: &mut Window, cx: &mut Context<SettingsWindow>) {
        w.focus(&self.socket.read(cx).focus.clone(), cx);
    }
    pub(super) fn reveal(&mut self, i: usize) {
        self.highlighted = Some(i);
        self.scroll.scroll_to_item(i + 1);
    }
    pub(super) fn focus(&self, w: &mut Window, cx: &mut Context<SettingsWindow>) {
        if self.pairing.is_none() {
            w.focus(&self.target.read(cx).focus.clone(), cx);
        }
    }

    // Nothing on another page would show that a device is connected.
    pub(super) fn stop_sharing(&mut self) {
        if matches!(self.pairing, Some(Mode::Share(_))) {
            self.pairing = None;
        }
    }

    pub(super) fn can_leave(&mut self, cx: &mut Context<SettingsWindow>) -> bool {
        if self.composing(cx) {
            return false;
        }
        let target = self.target.read(cx).text();
        let socket = self.socket.read(cx).text();
        if (target.is_empty() && socket == crate::platform::local::suggested_remote_socket())
            || self
                .profiles
                .iter()
                .any(|h| h.target == target && h.socket == socket)
        {
            return true;
        }
        self.error = Some(tr("Close Hosts to discard your unsaved edits.").into());
        cx.notify();
        false
    }

    pub(super) fn composing(&self, cx: &App) -> bool {
        self.target.read(cx).composing() || self.socket.read(cx).composing()
    }

    pub fn render(&self, card: Div, local: bool, cx: &Context<SettingsWindow>) -> Div {
        let ui = Theme::get(cx).ui();
        let caption = || {
            div()
                .text_size(crate::theme::ui_text(cx))
                .text_color(rgb(ui.muted))
        };
        let button = |label| crate::button::stop(super::picker::page_button(ui, label, false), cx);
        let share = button("Share this computer")
            .text_color(rgb(ui.link))
            .on_click(cx.listener(|tabs, _, w, cx| tabs.pair(true, w, cx)));
        let join = button("Join with code")
            .on_click(cx.listener(|tabs, _, w, cx| tabs.pair(false, w, cx)));
        if let Some(mode) = &self.pairing {
            let (title, body) = match mode {
                Mode::Share(view) => ("Share this computer", view.clone().into_any_element()),
                Mode::Join(view) => ("Join with code", view.clone().into_any_element()),
            };
            return card
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_size(crate::theme::ui_text(cx))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(tr(title)),
                        ),
                )
                .child(crate::scrollbar::Panel(
                    div()
                        .id("pair-scroll")
                        .map(crate::tabs::settings_window::scroll_gutter)
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .child(body),
                ));
        }
        let mut content = div()
            .id("ssh-scroll")
            .map(crate::tabs::settings_window::scroll_gutter)
            .track_scroll(&self.scroll)
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .flex_none()
                    .flex()
                    .gap_2()
                    .items_center()
                    .child(
                        div()
                            .flex_1()
                            .font_weight(FontWeight::MEDIUM)
                            .child(tr(if local {
                                "This computer"
                            } else {
                                "Startup socket"
                            })),
                    )
                    .child(button("Sessions").on_click(cx.listener(|tabs, _, w, cx| {
                        if tabs.hosts.can_leave(cx) {
                            tabs.workspace(w, cx, |tabs, w, cx| {
                                tabs.browse_route(tabs.primary.clone(), w, cx)
                            });
                        }
                    }))),
            );
        for (i, host) in self.profiles.iter().enumerate() {
            content = content.child(
                div()
                    .id(("ssh-host", i))
                    .when(self.highlighted == Some(i), |r| r.bg(rgb(ui.selected)))
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .truncate()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(host.target.clone()),
                            )
                            .child(caption().truncate().child(host.socket.clone())),
                    )
                    .child(
                        button("Forget")
                            .aria_description(host.target.clone())
                            .text_color(rgb(ui.error))
                            .on_click(cx.listener(move |tabs, _, w, cx| {
                                tabs.forget_host(i, cx);
                                // The next host must not take a second press.
                                w.focus(&tabs.focus, cx);
                            })),
                    )
                    .child(
                        button("Edit")
                            .aria_description(host.target.clone())
                            .on_click(cx.listener(move |tabs, _, w, cx| tabs.edit_host(i, w, cx))),
                    )
                    .child(
                        button("Connect")
                            .aria_description(host.target.clone())
                            .text_color(rgb(ui.link))
                            .on_click(
                                cx.listener(move |tabs, _, w, cx| tabs.dial_host(Some(i), w, cx)),
                            ),
                    ),
            );
        }
        let editor = div().flex_none().flex().flex_col().gap_2().border_t_1().border_color(rgb(ui.border)).pt_3()
            .child(div().font_weight(FontWeight::MEDIUM).child(tr("Add or update an SSH host")))
            .child(self.target.clone())
            .child(caption().child(tr("GladTerm socket on the host")))
            .child(self.socket.clone())
            .child(caption().child(tr("Use a trusted SSH alias with key-based login. Check the user ID in the path. Saving replaces the same alias.")))
            .when_some(self.error.clone(), |s, text| s.child(div().text_color(rgb(ui.warning)).child(text)));
        card.child(
            div()
                .flex_none()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(crate::theme::ui_text(cx))
                        .child(tr("Hosts")),
                ),
        )
        .when(local, |el| {
            el.child(div().flex().flex_wrap().gap_2().child(share).child(join))
        })
        .child(crate::scrollbar::Panel(content.child(editor)))
        .child(
            div()
                .flex_none()
                .flex()
                .justify_end()
                .items_center()
                .gap_3()
                .child(
                    caption()
                        .flex_1()
                        .min_w_0()
                        .child(tr("SSH    ·    OpenSSH config and keys")),
                )
                .child(
                    crate::button::stop(super::picker::page_button(ui, "Save & connect", true), cx)
                        .on_click(cx.listener(|tabs, _, w, cx| tabs.dial_host(None, w, cx))),
                ),
        )
    }
}

impl Tabs {
    /// The route that open terminals of this host use.
    pub(super) fn open_route(&self, host: &Host, cx: &App) -> io::Result<Option<Route>> {
        let route = self
            .pages
            .iter()
            .map(|(_, p)| &p.read(cx).route)
            .find(|r| r.host().is_some_and(|h| h.target == host.target));
        if let Some(route) = route
            && route.host() != Some(host)
        {
            return Err(io::Error::other(tr(
                "Detach the open tabs for this host before changing its socket.",
            )));
        }
        Ok(route.cloned())
    }
}

impl SettingsWindow {
    fn pair(&mut self, share: bool, w: &mut Window, cx: &mut Context<Self>) {
        let hosts = &mut self.hosts;
        if hosts.can_leave(cx) {
            hosts.pairing = Some(if share {
                Mode::Share(cx.new(share::Share::new))
            } else {
                Mode::Join(cx.new(device::Device::new))
            });
            w.focus(&self.focus, cx);
            cx.notify();
        }
    }

    pub(super) fn host_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let hosts = &self.hosts;
        if !window.is_window_active() || event.prefer_character_input || hosts.composing(cx) {
            return;
        }
        let key = &event.keystroke;
        if key.key == "tab"
            && (key.modifiers == Modifiers::default() || key.modifiers == Modifiers::shift())
        {
            crate::button::step(key.modifiers.shift, window, cx);
            let socket = hosts.socket.clone();
            if socket.read(cx).focus.is_focused(window) {
                socket.update(cx, |d, cx| d.edit(TextEdit::SelectAll, window, cx));
            }
            return cx.stop_propagation();
        }
        if key.modifiers != Modifiers::default() {
            return;
        }
        let target = &hosts.target.read(cx).focus;
        let in_socket = hosts.socket.read(cx).focus.is_focused(window);
        let on_button = !in_socket && !target.is_focused(window);
        match key.key.as_str() {
            "escape" if hosts.pairing.is_some() => {
                self.hosts.pairing = None;
                self.hosts.focus(window, cx);
                cx.notify();
            }
            "escape" => self.close(window, cx),
            _ if hosts.pairing.is_some() => return,
            "enter" if target.is_focused(window) => {
                let focus = hosts.socket.read(cx).focus.clone();
                window.focus(&focus, cx);
                hosts
                    .socket
                    .update(cx, |d, cx| d.edit(TextEdit::SelectAll, window, cx));
            }
            // A focused button takes its own press, but not one that began before.
            "enter" | "space" if event.is_held && on_button => {}
            "enter" if !event.is_held && (in_socket || self.focus.is_focused(window)) => {
                self.dial_host(None, window, cx)
            }
            _ => return,
        };
        cx.stop_propagation();
    }

    fn edit_host(&mut self, i: usize, w: &mut Window, cx: &mut Context<Self>) {
        let hosts = &mut self.hosts;
        if !hosts.can_leave(cx) {
            return;
        }
        hosts.edit(&hosts.profiles[i].clone(), cx);
        let focus = hosts.target.read(cx).focus.clone();
        w.focus(&focus, cx);
        cx.notify();
    }

    fn forget_host(&mut self, i: usize, cx: &mut Context<Self>) {
        let hosts = &mut self.hosts;
        match update_profile(&hosts.profiles[i], true) {
            Ok(list) => {
                hosts.highlighted = None;
                hosts.profiles = list;
                hosts.error = None;
            }
            Err(e) => hosts.error = Some(msg("Cannot update hosts.json. {}", &[&e])),
        }
        cx.notify();
    }

    fn dial_host(&mut self, selected: Option<usize>, w: &mut Window, cx: &mut Context<Self>) {
        let hosts = &mut self.hosts;
        let host = match selected {
            Some(_) if !hosts.can_leave(cx) => return,
            Some(i) => hosts.profiles[i].clone(),
            None if hosts.composing(cx) => return,
            None => Host {
                target: hosts.target.read(cx).text().trim().to_owned(),
                socket: hosts.socket.read(cx).text().trim().to_owned(),
            },
        };
        let open = || -> io::Result<Route> {
            host.validate().map_err(io::Error::other)?;
            let main = self.main.read(cx).map_err(io::Error::other)?;
            let existing = main.open_route(&host, cx)?;
            if selected.is_none() {
                update_profile(&host, false)?;
            }
            existing.map_or_else(|| Route::new(host), Ok)
        };
        match open() {
            Ok(route) => self.workspace(w, cx, |tabs, w, cx| tabs.browse_route(route, w, cx)),
            Err(e) => {
                hosts.error = Some(e.to_string());
                cx.notify();
            }
        }
    }
}
