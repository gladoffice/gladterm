//! `gladterm host`
use super::{Answer, Order, call::failure};
use crate::{
    Client,
    platform::{local::suggested_remote_socket, ssh::mounts},
    tabs::{
        Access, LaunchOrigin, Mode, Quiet, Route, Tabs,
        docks::Item,
        layout::Group,
        remote::{self, Host},
        settings_window::SettingsWindow,
    },
    wire::SessionList,
};
use anyhow::{Result, anyhow};
use gladterm_control::commands::{
    Call, Failure, Nothing,
    host::{
        HostClosed, HostInfo, HostList, HostPane, HostSession, HostSessions, InWindow, Pairing,
        RemoteFolder, RemoteFolders,
    },
};
use gpui::{App, AppContext, AsyncApp, Context, Entity, Window};
use std::{collections::HashSet, rc::Rc};

/// What `host open` starts or attaches.
struct Terminal {
    attach: Option<u64>,
    watch: bool,
    cwd: Option<String>,
    argv: Vec<String>,
}

impl Terminal {
    fn check(&self) -> Result<(), Failure> {
        if self.attach.is_some() && (self.cwd.is_some() || !self.argv.is_empty()) {
            return Err(Failure::usage(
                "--attach opens a running session. Omit --cwd and the program.",
            ));
        }
        if self.watch && self.attach.is_none() {
            return Err(Failure::usage("Use --watch with --attach N."));
        }
        if self.cwd.as_ref().is_some_and(|dir| !dir.starts_with('/')) {
            return Err(Failure::usage(
                "Use an absolute folder on the host for --cwd.",
            ));
        }
        Ok(())
    }
}

fn unknown(name: &str) -> Failure {
    Failure::missing(format!("No saved host {name:?}. See host list."))
}

/// The saved host that a command works on, read without blocking the window.
pub(super) async fn named(call: &Call, cx: &AsyncApp) -> Result<Option<Host>, Failure> {
    let uses = ["host open", "host connect", "host set", "host remove"];
    let name = call.args.get("host").and_then(|name| name.as_str());
    let Some(name) = name.filter(|_| uses.contains(&call.command.as_str())) else {
        return Ok(None);
    };
    let list = cx.background_spawn(async { remote::saved() }).await;
    let list = list.map_err(|e| failure(e.into()))?;
    Ok(list.into_iter().find(|host| host.target == name))
}

fn saved<'a>(name: &str, order: &'a Order) -> Result<&'a Host, Failure> {
    order.host.as_ref().ok_or_else(|| unknown(name))
}

/// Whether this terminal lost its connection. `None` if it is on another host.
fn lost(client: &Entity<Client>, target: &str, cx: &App) -> Option<bool> {
    let page = client.read(cx);
    (page.route.host()?.target == target).then_some(matches!(page.mode, Mode::Disconnected))
}

/// Save the list and show it in an open Settings window.
fn save(host: &Host, forget: bool, cx: &mut App) -> Result<()> {
    let list = remote::update_profile(host, forget)?;
    if let Some(window) = SettingsWindow::find(cx) {
        let _ = window.update(cx, |settings, _, cx| {
            settings.hosts.refresh(list, cx);
            cx.notify();
        });
    }
    Ok(())
}

fn keep_drafts(host: &str, drafts: usize, discard: bool) -> Result<(), Failure> {
    if drafts == 0 || discard {
        return Ok(());
    }
    Err(Failure::denied(format!(
        "{drafts} terminals of {host} have a draft in Chat. Send or clear it, or add --discard-drafts."
    )))
}

/// `None` keeps the suggested socket.
fn new_host(target: String, socket: Option<String>) -> Result<Host, Failure> {
    let host = Host {
        target,
        socket: socket.unwrap_or_else(suggested_remote_socket),
    };
    host.validate().map_err(Failure::usage)?;
    Ok(host)
}

impl Tabs {
    pub(super) fn host_command(
        &mut self,
        request: InWindow,
        order: &Order,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Answer> {
        match request {
            InWindow::List {} => Answer::now(self.hosts(cx)?),
            InWindow::Connect { host } => self.connect_host(&host, order, w, cx),
            InWindow::Disconnect {
                host,
                discard_drafts,
            } => Answer::now(self.disconnect_host(host, discard_drafts, w, cx)?),
            InWindow::Open {
                host,
                attach,
                watch,
                cwd,
                argv,
            } => {
                let terminal = Terminal {
                    attach,
                    watch,
                    cwd,
                    argv,
                };
                self.open_on_host(&host, terminal, order, w, cx)
            }
            InWindow::Add { host, socket } => {
                let host = new_host(host, socket)?;
                if remote::saved()?.iter().any(|h| h.target == host.target) {
                    return Err(Failure::usage(format!(
                        "{} is already saved. Use host set to change its socket.",
                        host.target
                    ))
                    .into());
                }
                save(&host, false, cx)?;
                Answer::now(Nothing)
            }
            InWindow::Set { host, socket } => {
                let host = new_host(host, Some(socket))?;
                saved(&host.target, order)?;
                let used = std::iter::once(&*self)
                    .chain(self.other_windows(cx))
                    .any(|tabs| tabs.keeps_socket(&host, cx));
                anyhow::ensure!(
                    !used,
                    "A window still uses the old socket of {0}. Run host disconnect {0} there first.",
                    host.target
                );
                save(&host, false, cx)?;
                Answer::now(Nothing)
            }
            InWindow::Remove { host } => {
                save(saved(&host, order)?, true, cx)?;
                Answer::now(Nothing)
            }
            InWindow::Folders {} => Answer::background(
                async {
                    let folder = |mount: mounts::Mount| RemoteFolder {
                        path: mount.path.to_string_lossy().into_owned(),
                        protocol: mount.protocol.into(),
                        name: mount.label,
                    };
                    Ok(RemoteFolders {
                        folders: mounts::folders().into_iter().map(folder).collect(),
                    })
                },
                cx,
            ),
            InWindow::Pairing {} => {
                let shown = SettingsWindow::find(cx)
                    .and_then(|window| Some(window.read(cx).ok()?.hosts.pairing(cx)));
                Answer::now(shown.unwrap_or(Pairing {
                    sharing: "off".into(),
                    devices: 0,
                    control: false,
                    joined: false,
                }))
            }
        }
    }

    /// The host that Sessions shows.
    fn browsed_host(&self) -> Option<&Host> {
        self.sessions.view.as_ref()?.route.host()
    }

    fn hosts(&self, cx: &App) -> Result<HostList> {
        let windows: Vec<&Tabs> = std::iter::once(self)
            .chain(self.other_windows(cx))
            .collect();
        let saved: Vec<_> = remote::saved()?.into_iter().map(|h| h.target).collect();
        let mut names = saved.clone();
        for tabs in &windows {
            let open = tabs.pages.iter().map(|(_, page)| &page.read(cx).route);
            let files = tabs.docks.hosts.values();
            let files = files.map(|view| view.read(cx).route());
            let open = open.chain(files).filter_map(Route::host);
            let open = open.chain(tabs.browsed_host());
            for host in open {
                if !names.contains(&host.target) {
                    names.push(host.target.clone());
                }
            }
        }
        let hosts = names.into_iter().map(|host| {
            let count = |tabs: &Tabs| {
                let pages = tabs.pages.iter();
                pages
                    .filter_map(|(_, page)| lost(page, &host, cx))
                    .collect::<Vec<_>>()
            };
            let all: Vec<bool> = windows.iter().flat_map(|tabs| count(tabs)).collect();
            let files = windows.iter().flat_map(|tabs| tabs.docks.hosts.values());
            let files = files.map(|view| view.read(cx));
            let files = files.filter(|view| {
                let route = view.route().host();
                route.is_some_and(|h| h.target == host)
            });
            let mut browsed = windows
                .iter()
                .filter(|tabs| tabs.browsed_host().is_some_and(|h| h.target == host))
                .map(|tabs| tabs.board_failed())
                .chain(files.map(|view| view.lost))
                .peekable();
            let closed = all.is_empty() && browsed.peek().is_none();
            let state = if all.contains(&false) || all.is_empty() && browsed.any(|failed| !failed) {
                "connected"
            } else if closed {
                "closed"
            } else {
                "lost"
            };
            HostInfo {
                saved: saved.contains(&host),
                state: state.into(),
                terminals: all.len(),
                here: count(self).len(),
                host,
            }
        });
        Ok(HostList {
            hosts: hosts.collect(),
        })
    }

    /// Reuse the connection of this window. Merely making a route dials nothing.
    pub(in crate::tabs) fn route_to(&self, host: &Host, cx: &App) -> Result<Route> {
        if let Some(route) = self.open_route(host, cx)? {
            return Ok(route);
        }
        let browsed = self.sessions.view.as_ref().map(|view| &view.route);
        match browsed.filter(|route| route.host() == Some(host)) {
            Some(route) => Ok(route.clone()),
            None => Ok(Route::new(host.clone())?),
        }
    }

    /// A dialog or a composition belongs to the user. Do not act behind it.
    pub(super) fn ready_for_command(&self, cx: &App) -> Result<()> {
        match self.blocked(cx) {
            Some(reason) => Err(anyhow!(reason)),
            None => Ok(()),
        }
    }

    /// Open something in a dock and leave the keyboard where it is.
    pub(super) fn keep_keyboard(
        &mut self,
        w: &mut Window,
        cx: &mut Context<Self>,
        open: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>),
    ) {
        let before = w.focused(cx);
        open(self, w, cx);
        if let Some(focus) = before {
            w.focus(&focus, cx);
            self.title(w, cx);
        }
    }

    /// Name the host of a command that runs until the result is dropped.
    fn host_work(&mut self, name: &str) -> Rc<str> {
        let work: Rc<str> = name.into();
        self.host_work.retain(|work| work.strong_count() > 0);
        self.host_work.push(Rc::downgrade(&work));
        work
    }

    /// The numbers that the user knows can belong to a service that was replaced.
    fn service_replaced(&self, route: &Route, instance: &str, cx: &App) -> bool {
        let pages = self.pages.iter().map(|(_, page)| page.read(cx));
        let pages = pages.map(|page| (&page.route, &page.view.instance));
        let browsed = self.sessions.view.as_ref();
        let browsed = browsed.map(|view| (&view.route, &view.list.instance));
        pages
            .chain(browsed)
            .any(|(known, old)| known == route && old != instance)
    }

    fn connect_host(
        &mut self,
        name: &str,
        order: &Order,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Answer> {
        self.ready_for_command(cx)?;
        let route = self.route_to(saved(name, order)?, cx)?;
        let name = self.host_work(name);
        let focus = order.focus;
        let job = load(route.clone(), true, cx);
        let work = cx.spawn_in(w, async move |tabs, cx| {
            let list = job.await?;
            tabs.update_in(cx, |tabs, w, cx| {
                tabs.ready_for_command(cx)?;
                anyhow::ensure!(!tabs.sessions.composing(cx), crate::COMPOSING);
                let sessions = list.entries.iter().map(|entry| HostSession {
                    session: entry.id,
                    program: entry.program.clone(),
                    agent: entry.agent.clone(),
                    controlled: entry.controlled,
                    ended: entry.exit.is_some(),
                });
                let reply = HostSessions {
                    host: name.to_string(),
                    sessions: sessions.collect(),
                };
                tabs.new_sessions(route, list, None, cx)
                    .map_err(|e| anyhow!(e))?;
                // A refresh that asked the previous computer must not return.
                tabs.sessions.load = None;
                let item = tabs.session_item();
                if focus {
                    tabs.open_tool(item, w, cx);
                    w.activate_window();
                } else if tabs.session_ids().next().is_none() {
                    tabs.keep_keyboard(w, cx, |tabs, w, cx| tabs.open_tool(item, w, cx));
                }
                cx.notify();
                Ok(reply)
            })?
        });
        Answer::later(work, cx)
    }

    fn disconnect_host(
        &mut self,
        host: String,
        discard: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<HostClosed> {
        self.ready_for_command(cx)?;
        let mut work = self.host_work.iter().filter_map(std::rc::Weak::upgrade);
        anyhow::ensure!(
            !work.any(|name| *name == *host),
            "Another command for {host} is still running. Try again afterwards."
        );
        let files: Vec<Item> = self
            .items()
            .filter(|item| matches!(item, Item::Host(_, name) if **name == *host))
            .cloned()
            .collect();
        anyhow::ensure!(
            self.unsaved_hosts(&files, cx).is_empty(),
            "A file of {host} has unsaved changes. Save or discard them in its view first."
        );
        let mut keys: HashSet<u64> = self
            .pages
            .iter()
            .filter(|(_, page)| lost(page, &host, cx).is_some())
            .map(|(key, _)| *key)
            .collect();
        let sending = |key: &u64| {
            self.terminal_in(*key)
                .is_some_and(|page| page.read(cx).sending())
        };
        anyhow::ensure!(
            !keys.iter().any(sending),
            "A terminal of {host} is sending something. Try again afterwards."
        );
        let browsed = self.browsed_host().is_some_and(|h| h.target == host);
        if keys.is_empty() && !browsed && files.is_empty() {
            return Err(Failure::missing(format!(
                "This window has no connection to {host:?}. See host list."
            ))
            .into());
        }
        let drafts = self
            .pages
            .iter()
            .filter(|(key, page)| keys.contains(key) && page.read(cx).conversation.has_draft(cx))
            .count();
        keep_drafts(&host, drafts, discard)?;
        // Sessions keeps its connection too. It returns to the current service.
        if browsed {
            self.sessions.release();
        }
        let selected = self.groups.get(self.group).map(|group| group.selected);
        let detached = keys.len();
        for item in files {
            self.docks.forget(&item);
            match self.docks.edge(&item) {
                Some(side) => self.docks.slots[side as usize].remove(&item),
                None => keys.extend(self.tool_id(&item)),
            }
        }
        if !keys.is_empty() {
            self.remove_pages(&keys, w, cx);
        }
        if selected.is_some_and(|pane| keys.contains(&pane)) {
            self.finish_pending(None, w, cx);
        } else {
            self.refresh_layout(w, cx);
        }
        cx.notify();
        let remaining = self
            .other_windows(cx)
            .flat_map(|tabs| &tabs.pages)
            .filter(|(_, page)| lost(page, &host, cx).is_some())
            .count();
        Ok(HostClosed {
            detached,
            remaining,
            host,
        })
    }

    fn open_on_host(
        &mut self,
        name: &str,
        terminal: Terminal,
        order: &Order,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Answer> {
        terminal.check()?;
        let route = self.route_to(saved(name, order)?, cx)?;
        let name = self.host_work(name);
        let focus = order.focus;
        let job = load(route.clone(), false, cx);
        let work = cx.spawn_in(w, async move |tabs, cx| {
            let list = job.await?;
            let instance = list.instance;
            let attach = match terminal.attach {
                None => None,
                Some(id) => {
                    let entry = list.entries.iter().find(|entry| entry.id == id);
                    let entry = entry.ok_or_else(|| {
                        Failure::missing(format!("No session {id} on {name}. See host connect."))
                    })?;
                    let access = if terminal.watch || entry.controlled {
                        Access::Watch
                    } else {
                        Access::Control
                    };
                    Some((id, access))
                }
            };
            // This window may already show the session.
            if let Some((id, _)) = attach {
                let open = tabs.update_in(cx, |tabs, w, cx| {
                    anyhow::ensure!(
                        !tabs.service_replaced(&route, &instance, cx),
                        "The GladTerm service on {name} was replaced, so session numbers changed. Detach its old tabs, run host connect and check the number."
                    );
                    let Some(index) = tabs.session_index(&route, &instance, id, cx) else {
                        return Ok(None);
                    };
                    let (pane, page) = &tabs.pages[index];
                    let (pane, page) = (*pane, page.read(cx));
                    anyhow::ensure!(
                        !matches!(page.mode, Mode::Disconnected),
                        "Pane {pane} has session {id}, but lost its connection. Reconnect it with F5 or close it."
                    );
                    anyhow::ensure!(
                        !terminal.watch || page.view.watching(),
                        "Pane {pane} already controls session {id}. Release it there first, or omit --watch."
                    );
                    if focus {
                        tabs.ready_for_command(cx)?;
                        tabs.select_view(pane, w, cx);
                        w.activate_window();
                    }
                    Ok::<_, anyhow::Error>(Some(tabs.host_pane(&name, pane, cx)))
                })??;
                if let Some(pane) = open {
                    return Ok(pane);
                }
            }
            let quiet = Quiet {
                origin: Some(LaunchOrigin {
                    route,
                    instance: Some(instance),
                    parent: None,
                }),
                attach,
                argv: terminal.argv,
                cwd: terminal.cwd,
                ..Default::default()
            };
            let (route, session) = tabs
                .update_in(cx, |tabs, w, cx| tabs.start_quietly(quiet, w, cx))?
                .await?;
            tabs.update_in(cx, |tabs, w, cx| {
                let pane = tabs.insert_quietly(route, session, w, cx);
                tabs.add_tab_quietly(Group::new(pane), None, focus, w, cx);
                tabs.host_pane(&name, pane, cx)
            })
        });
        Answer::later(Self::settle(work, cx), cx)
    }

    fn host_pane(&self, host: &str, pane: u64, cx: &App) -> HostPane {
        HostPane {
            host: host.into(),
            pane,
            tab: self.tab_with(pane).unwrap() + 1,
            session: self.terminal_in(pane).unwrap().read(cx).view.id,
        }
    }
}

/// Connect and read the sessions, with what Sessions shows about them or without.
fn load(route: Route, shown: bool, cx: &App) -> gpui::Task<std::io::Result<SessionList>> {
    cx.background_executor().spawn(async move {
        route.ensure().await?;
        if shown {
            SessionList::shown(route.path(), true).await
        } else {
            SessionList::brief(route.path()).await
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use gladterm_control::commands::Code;

    #[test]
    fn attaching_and_starting_exclude_each_other() {
        let check = |attach, watch, cwd: Option<&str>, argv: &[&str]| {
            Terminal {
                attach,
                watch,
                cwd: cwd.map(Into::into),
                argv: argv.iter().map(|&s| s.into()).collect(),
            }
            .check()
            .map_err(|failure| failure.code)
        };
        assert_eq!(check(None, false, Some("/srv"), &["make"]), Ok(()));
        assert_eq!(check(Some(1), true, None, &[]), Ok(()));
        for wrong in [
            check(Some(1), false, Some("/srv"), &[]),
            check(Some(1), false, None, &["make"]),
            check(None, true, None, &[]),
            check(None, false, Some("src"), &[]),
        ] {
            assert_eq!(wrong, Err(Code::Usage));
        }
    }

    #[test]
    fn a_draft_stops_the_disconnect() {
        let error = keep_drafts("lab", 2, false).unwrap_err();
        assert_eq!(error.code, Code::Denied);
        assert!(error.message.contains("--discard-drafts"), "{error}");
        assert!(keep_drafts("lab", 2, true).is_ok());
        assert!(keep_drafts("lab", 0, false).is_ok());
    }

    #[test]
    fn a_new_host_passes_the_check_of_the_interface() {
        assert!(new_host("me@lab".into(), None).is_ok());
        assert!(new_host("lab".into(), Some("/run/gt/control".into())).is_ok());
        for (target, socket) in [("-oProxyCommand=x", None), ("lab", Some("control"))] {
            let error = new_host(target.into(), socket.map(Into::into)).unwrap_err();
            assert_eq!(error.code, Code::Usage, "{target}");
        }
    }
}
