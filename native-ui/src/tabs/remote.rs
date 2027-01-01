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
    App, Context, Div, Entity, FontWeight, KeyDownEvent, Modifiers, Task, Window, div, prelude::*,
    px, rgb,
};
use std::{fs, io, path::PathBuf, process::Child};
pub(super) use tunnel::Host;
pub(crate) use tunnel::Route;

struct Helper(Child);

impl Drop for Helper {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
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

fn changed() -> io::Error {
    io::Error::other(tr(
        "This host changed or was removed. Check the updated list and try again.",
    ))
}

fn check_profile(list: &[Host], host: &Host) -> io::Result<()> {
    list.contains(host).then_some(()).ok_or_else(changed)
}

/// A host as the user saw it last. `None` if it was not in the list.
#[derive(Default)]
struct Known {
    target: String,
    saved: Option<Host>,
}

impl Known {
    /// Whether the list still has it like that. If not, the user sees the change
    /// now, so the next save counts unless there is another one.
    fn still(&mut self, target: &str, list: &[Host]) -> bool {
        let now = list.iter().find(|host| host.target == target);
        let same = self.target != target || self.saved.as_ref() == now;
        if !same {
            self.saved = now.cloned();
        }
        same
    }
}

pub(super) fn update_profile(host: &Host, forget: bool) -> io::Result<Vec<Host>> {
    let mut list = saved()?;
    if !forget {
        return put(list, host);
    }
    check_profile(&list, host)?;
    list.retain(|entry| entry.target != host.target);
    persist(list)
}

fn put(mut list: Vec<Host>, host: &Host) -> io::Result<Vec<Host>> {
    list.retain(|entry| entry.target != host.target);
    list.push(host.clone());
    persist(list)
}

fn persist(list: Vec<Host>) -> io::Result<Vec<Host>> {
    let data = serde_json::to_vec_pretty(&list)?;
    crate::theme::write(&location()?, &data, true).map_err(io::Error::other)?;
    Ok(list)
}

/// Whether the form has a host that is not in the saved list.
fn new_host(target: &str, socket: &str, suggested: &str, saved: &[Host]) -> bool {
    let blank = target.is_empty() && socket == suggested;
    let known = |host: &Host| host.target == target && host.socket == socket;
    !blank && !saved.iter().any(known)
}

#[test]
fn only_a_host_that_is_not_saved_can_get_lost() {
    let saved = [Host {
        target: "lab".into(),
        socket: "/run/a".into(),
    }];
    let new = |target, socket| new_host(target, socket, "/run/default", &saved);
    assert!(!new("", "/run/default") && !new("lab", "/run/a"));
    assert!(new("", "/run/b") && new("lab", "/run/b") && new("work", "/run/default"));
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
    /// The host that the form was opened with.
    opened: Known,
    /// Why the saved hosts cannot be read.
    unread: Option<String>,
    reading: Option<Task<()>>,
    pub(super) error: Option<String>,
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
        let mut hosts = Self {
            profiles: vec![],
            unread: None,
            reading: None,
            scroll: Default::default(),
            highlighted: None,
            pairing: None,
            target: input(String::new(), "SSH alias or user@host"),
            socket: input(
                crate::platform::local::suggested_remote_socket(),
                "/absolute/path/to/control",
            ),
            opened: Known::default(),
            error: None,
        };
        hosts.read_again(cx);
        hosts
    }

    fn read() -> (Vec<Host>, Option<String>) {
        match saved() {
            Ok(list) => (list, None),
            Err(e) => (vec![], Some(msg("Check gladterm/hosts.json. {}", &[&e]))),
        }
    }

    /// Show hosts.json as it is now without letting the window wait for the disk.
    pub(super) fn read_again(&mut self, cx: &mut Context<SettingsWindow>) {
        let read = cx.background_spawn(async { Self::read() });
        self.reading = Some(cx.spawn(async move |settings, cx| {
            let (list, unread) = read.await;
            let _ = settings.update(cx, |settings, cx| settings.hosts.show(list, unread, cx));
        }));
    }

    /// What the user entered stays, also what came while the file was read.
    fn show(&mut self, list: Vec<Host>, unread: Option<String>, cx: &mut Context<SettingsWindow>) {
        if list != self.profiles {
            self.refresh(list, cx);
        }
        self.unread = unread;
        cx.notify();
    }

    /// Empty the form.
    fn clear(&mut self, cx: &mut Context<SettingsWindow>) {
        let blank = Host {
            target: String::new(),
            socket: crate::platform::local::suggested_remote_socket(),
        };
        self.edit(&blank, cx);
    }

    fn edit(&mut self, host: &Host, cx: &mut Context<SettingsWindow>) {
        self.target
            .update(cx, |draft, cx| draft.set_text(host.target.clone(), cx));
        self.socket
            .update(cx, |draft, cx| draft.set_text(host.socket.clone(), cx));
        self.opened = Known {
            target: host.target.clone(),
            saved: Some(host.clone()),
        };
        self.error = None;
    }

    /// Follow a change of the saved list. What the user entered stays, and a read
    /// that began before is out of date.
    pub(super) fn refresh(&mut self, list: Vec<Host>, cx: &mut Context<SettingsWindow>) {
        self.reading = None;
        // Not what the user entered to join a host. That is no part of this form.
        let entered = self.composing(cx) || self.edited(cx);
        self.highlighted = None;
        self.profiles = list;
        self.unread = None;
        // The form still holds a host as it was before. Saving it would undo
        // the change.
        if !entered && self.edited(cx) {
            self.clear(cx);
        }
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
        // Another window can have opened this form to enter a different host.
        if !self.unsaved(cx) {
            self.edit(host, cx);
        }
        self.error = Some(msg(
            "{} · {} Check the host socket and StreamLocal forwarding.",
            &[&host.target, &error],
        ));
    }

    pub(super) fn focus_socket(&self, w: &mut Window, cx: &mut Context<SettingsWindow>) {
        w.focus(&self.socket.read(cx).focus.clone(), cx);
    }
    pub(super) fn reveal(&mut self, target: &str) {
        self.highlighted = self.profiles.iter().position(|host| host.target == target);
        if let Some(i) = self.highlighted {
            self.scroll.scroll_to_item(i + 1);
        }
    }
    pub(super) fn focus(&self, w: &mut Window, cx: &mut Context<SettingsWindow>) {
        let socket = &self.socket.read(cx).focus;
        // The user can be typing there when a failed connection leads here.
        if self.pairing.is_none() && !(socket.is_focused(w) && self.edited(cx)) {
            w.focus(&self.target.read(cx).focus.clone(), cx);
        }
    }

    // Nothing on another page would show that a device is connected.
    pub(super) fn stop_pairing(&mut self, cx: &mut App) {
        match &self.pairing {
            Some(Mode::Share(_)) => self.pairing = None,
            Some(Mode::Join(view)) => view.update(cx, |device, cx| {
                if device.connected() {
                    device.end(None, cx);
                }
            }),
            None => {}
        }
    }

    pub(super) fn can_leave(&mut self, cx: &mut Context<SettingsWindow>) -> bool {
        if self.composing(cx) {
            return false;
        }
        if !self.unsaved(cx) {
            return true;
        }
        self.error = Some(tr("Save or discard your edits first.").into());
        cx.notify();
        false
    }

    fn edited(&self, cx: &App) -> bool {
        let suggested = crate::platform::local::suggested_remote_socket();
        let (target, socket) = (self.target.read(cx), self.socket.read(cx));
        // Saving trims them, too.
        let (target, socket) = (target.text().trim(), socket.text().trim());
        new_host(target, socket, &suggested, &self.profiles)
    }

    /// Whether leaving would lose something the user entered. The SSH form must be
    /// settled before the other two take its place.
    pub(super) fn unsaved(&self, cx: &App) -> bool {
        match &self.pairing {
            Some(Mode::Join(view)) => view.read(cx).unsent(cx),
            Some(Mode::Share(_)) => false,
            None => self.composing(cx) || self.edited(cx),
        }
    }

    /// What the forms hold, to notice another edit.
    pub(super) fn contents(&self, cx: &App) -> String {
        let device = match &self.pairing {
            Some(Mode::Join(view)) => view.read(cx).typed(cx),
            _ => "",
        };
        let (target, socket) = (self.target.read(cx), self.socket.read(cx));
        format!("{:?}", [target.text(), socket.text(), device])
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
                                .child(crate::speech::text(tr(title))),
                        ),
                )
                .children(self.error.clone().map(|text| {
                    div()
                        .text_color(rgb(ui.warning))
                        .child(crate::speech::news(text))
                }))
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
            let forget = host.clone();
            let connect = host.clone();
            let edit = host.clone();
            content = content.child(
                div()
                    // A host can change between the press and the release of a button.
                    .id(gpui::SharedString::from(format!(
                        "ssh-host-{} {}",
                        host.target, host.socket
                    )))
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
                            .on_click(crate::button::once(cx.listener(move |tabs, _, w, cx| {
                                tabs.forget_host(&forget, cx);
                                // The next host must not take a second press.
                                w.focus(&tabs.focus, cx);
                            }))),
                    )
                    .child(
                        button("Edit")
                            .aria_description(host.target.clone())
                            .on_click(
                                cx.listener(move |tabs, _, w, cx| tabs.edit_host(&edit, w, cx)),
                            ),
                    )
                    .child(
                        button("Connect")
                            .aria_description(host.target.clone())
                            .text_color(rgb(ui.link))
                            .on_click(cx.listener(move |tabs, _, w, cx| {
                                tabs.dial_host(Some(&connect), w, cx)
                            })),
                    ),
            );
        }
        let editor = div().flex_none().flex().flex_col().gap_2().border_t_1().border_color(rgb(ui.border)).pt_3()
            .child(div().font_weight(FontWeight::MEDIUM).child(crate::speech::text(tr("Add or update an SSH host"))))
            .child(self.target.clone())
            .child(caption().child(crate::speech::text(tr("GladTerm socket on the host"))))
            .child(self.socket.clone())
            .child(caption().child(crate::speech::text(tr("Use a trusted SSH alias with key-based login. Check the user ID in the path. Saving replaces the same alias."))))
            .children([&self.unread, &self.error].into_iter().flatten().cloned().map(|text| div().text_color(rgb(ui.warning)).child(crate::speech::news(text))));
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
                        .child(crate::speech::text(tr("Hosts"))),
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
                .child(caption().flex_1().min_w_0().child(crate::speech::text(tr(
                    "SSH    ·    OpenSSH config and keys",
                ))))
                .when(self.edited(cx), |row| {
                    row.child(button("Discard").on_click(cx.listener(|tabs, _, _, cx| {
                        tabs.hosts.clear(cx);
                        cx.notify();
                    })))
                })
                .child(
                    crate::button::stop(super::picker::page_button(ui, "Save & connect", true), cx)
                        .on_click(cx.listener(|tabs, _, w, cx| tabs.dial_host(None, w, cx))),
                ),
        )
    }
}

impl Tabs {
    /// What the terminals and the views of files on a host use.
    fn routes<'a>(&'a self, cx: &'a App) -> impl Iterator<Item = &'a Route> {
        let pages = self.pages.iter().map(|(_, page)| &page.read(cx).route);
        let files = self.docks.hosts.values();
        pages.chain(files.map(|view| view.read(cx).route()))
    }

    /// Whether anything here still uses another socket of this host.
    pub(super) fn keeps_socket(&self, host: &Host, cx: &App) -> bool {
        let browsed = self.sessions.view.as_ref().map(|view| &view.route);
        let mut hosts = self.routes(cx).chain(browsed).filter_map(Route::host);
        hosts.any(|open| open.target == host.target && open != host)
    }

    /// The route that this host already has here.
    pub(super) fn open_route(&self, host: &Host, cx: &App) -> io::Result<Option<Route>> {
        let route = self
            .routes(cx)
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
                if self.hosts.can_leave(cx) {
                    self.hosts.pairing = None;
                    self.hosts.error = None;
                    self.hosts.focus(window, cx);
                    cx.notify();
                }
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

    fn edit_host(&mut self, host: &Host, w: &mut Window, cx: &mut Context<Self>) {
        let hosts = &mut self.hosts;
        if !hosts.can_leave(cx) {
            return;
        }
        hosts.edit(host, cx);
        let focus = hosts.target.read(cx).focus.clone();
        w.focus(&focus, cx);
        cx.notify();
    }

    fn forget_host(&mut self, host: &Host, cx: &mut Context<Self>) {
        let hosts = &mut self.hosts;
        match update_profile(host, true) {
            Ok(list) => {
                hosts.refresh(list, cx);
                hosts.error = None;
            }
            Err(e) => {
                if let Ok(list) = saved() {
                    hosts.refresh(list, cx);
                }
                hosts.error = Some(msg("Cannot update hosts.json. {}", &[&e]));
            }
        }
        cx.notify();
    }

    fn dial_host(&mut self, selected: Option<&Host>, w: &mut Window, cx: &mut Context<Self>) {
        let hosts = &mut self.hosts;
        let host = match selected {
            Some(_) if !hosts.can_leave(cx) => return,
            Some(host) => host.clone(),
            None if hosts.composing(cx) => return,
            None => Host {
                target: hosts.target.read(cx).text().trim().to_owned(),
                socket: hosts.socket.read(cx).text().trim().to_owned(),
            },
        };
        let open = || -> io::Result<Route> {
            if selected.is_some() {
                hosts.refresh(saved()?, cx);
                check_profile(&hosts.profiles, &host)?;
            }
            host.validate().map_err(io::Error::other)?;
            let main = self.main.read(cx).map_err(io::Error::other)?;
            let existing = main.open_route(&host, cx)?;
            if selected.is_none() {
                // Sessions of the own window goes on to the new socket.
                if main
                    .other_windows(cx)
                    .any(|tabs| tabs.keeps_socket(&host, cx))
                {
                    return Err(io::Error::other(tr(
                        "Another window still uses the old socket of this host. Disconnect the host there first.",
                    )));
                }
                let list = saved()?;
                if !hosts.opened.still(&host.target, &list) {
                    hosts.refresh(list, cx);
                    return Err(changed());
                }
                hosts.refresh(put(list, &host)?, cx);
                hosts.opened = Known {
                    target: host.target.clone(),
                    saved: Some(host.clone()),
                };
            }
            existing.map_or_else(|| Route::new(host), Ok)
        };
        match open() {
            Ok(route) => {
                // This window stays open if the main one waits for something else.
                let blocked = self.main.read(cx).ok().and_then(|tabs| tabs.blocked(cx));
                self.hosts.error = blocked.map(|reason| tr(reason).into());
                cx.notify();
                self.workspace(w, cx, |tabs, w, cx| tabs.browse_route(route, w, cx));
            }
            Err(e) => {
                hosts.error = Some(e.to_string());
                cx.notify();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_host_must_still_have_the_displayed_socket() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let read = || parse(fs::File::open(file.path()).unwrap()).unwrap();
        fs::write(file.path(), r#"[{"target":"lab","socket":"/one"}]"#).unwrap();
        let shown = read().remove(0);
        fs::write(file.path(), r#"[{"target":"lab","socket":"/two"}]"#).unwrap();
        let changed = read();
        assert!(check_profile(&changed, &shown).is_err());
        assert!(check_profile(&changed, &changed[0]).is_ok());
        assert!(check_profile(&[], &shown).is_err());
    }

    #[test]
    fn every_change_by_another_desktop_stops_one_save() {
        let lab = |socket: &str| Host {
            target: "lab".into(),
            socket: socket.into(),
        };
        let mut known = Known {
            target: "lab".into(),
            saved: Some(lab("/one")),
        };
        assert!(known.still("lab", &[lab("/one")]));
        for list in [
            vec![lab("/two")],
            vec![lab("/three")],
            vec![],
            vec![lab("/one")],
        ] {
            assert!(!known.still("lab", &list));
            assert!(known.still("lab", &list));
        }
        // The form of one host can name another, which it replaces.
        assert!(known.still("work", &[]));
    }
}
