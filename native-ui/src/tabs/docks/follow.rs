//! Follow a local PTY by service instance and session number, independently of its tabs.
use super::{Item, Kind, Panel, Tabs, Views, tr};
use crate::{Client, Foreground, Mode, grid, platform, views::Follow};
use gpui::{Context, Entity, KeyDownEvent, Task, Window, prelude::*};
use std::{io::Write, path::Path, time::Duration};

pub(super) struct Subscription {
    source: Follow,
    _task: Task<()>,
}

impl Tabs {
    // A folder command can only target a visible, previously focused shell.
    fn file_terminal(&self) -> Option<&(u64, Entity<crate::Client>)> {
        let id = self.last_terminal?;
        let group = self.groups.get(self.group)?;
        if !group.tree.visible(id) || self.zoomed.is_some_and(|zoom| zoom != id) {
            return None;
        }
        self.pages.iter().find(|(key, _)| *key == id)
    }

    pub(super) fn sync_follow(
        &mut self,
        item: &Item,
        views: &Entity<Views>,
        cx: &mut Context<Self>,
    ) {
        let mode = &views.read(cx).follow;
        if !self.tool_visible(item) || matches!(mode, Follow::Fixed | Follow::Closed) {
            if let Some(pane) = self.docks.panes.get_mut(item) {
                pane.following = None;
            }
            return;
        }
        let source = if *mode == Follow::Active {
            self.file_terminal()
                .map(|(_, page)| page.read(cx))
                .filter(|page| page.route.host().is_none())
                .map_or(Follow::Active, |page| Follow::session(&page.view))
        } else {
            mode.clone()
        };
        let Some(pane) = self.docks.panes.get_mut(item) else {
            return;
        };
        if pane.following.as_ref().is_some_and(|s| s.source == source) {
            return;
        }
        let socket = views.read(cx).local_service.clone();
        let views = views.clone();
        let selected = source.clone();
        let task = cx.spawn(async move |_, cx| {
            let (Some(socket), Follow::Session { instance, id }) = (socket, selected) else {
                views.update(cx, |v, cx| {
                    let error = tr("Choose a local terminal to follow.");
                    v.follow_directory(Err(error.into()), cx);
                });
                return;
            };
            if let Ok(mut reader) = crate::wire::FolderSource::open(&socket, &instance, id).await {
                let mut last = None;
                while let Ok(group) = reader.group().await {
                    let path = cx
                        .background_spawn(async move {
                            group.and_then(|pid| platform::process::working_directory(pid).ok())
                        })
                        .await;
                    if last.as_ref() != Some(&path) {
                        last = Some(path.clone());
                        views.update(cx, |v, cx| {
                            let unavailable =
                                "Cannot read the working folder. Choose a running local terminal.";
                            v.follow_directory(path.ok_or_else(|| tr(unavailable).into()), cx);
                        });
                    }
                    async_io::Timer::after(Duration::from_secs(1)).await;
                }
            }
            views.update(cx, |v, cx| {
                if matches!(v.follow, Follow::Session { .. }) {
                    v.follow = Follow::Closed;
                }
                v.follow_directory(Err(tr("Choose a local terminal to follow.").into()), cx);
            });
        });
        pane.following = Some(Subscription {
            source,
            _task: task,
        });
    }

    pub(in crate::tabs) fn files_key(
        &mut self,
        e: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(views) = self.docks.panes.iter().find_map(|(item, p)| {
            (matches!(item, Item::Builtin(Kind::Files, _)) && p.focus.contains_focused(w, cx))
                .then(|| p.view.clone())
        }) else {
            return false;
        };
        let key = &e.keystroke.key;
        if views.update(cx, |v, cx| v.files_menu_key(e, w, cx)) {
            w.prevent_default();
            return true;
        }
        if !e.prefer_character_input
            && !views.read(cx).address_composing(cx)
            && let Some(i) = self.tab_shortcut(&e.keystroke, cx)
        {
            self.choose_action(self.group_action(i), w, cx);
            return true;
        }
        if e.keystroke.modifiers.shift
            && e.keystroke.modifiers.secondary(cx)
            && !views.read(cx).address_composing(cx)
            && let Some(cmd) = self.keys.lookup(&e.keystroke)
            && !cmd.is_grid()
        {
            if (!e.is_held || super::super::Action::Run(cmd).repeats())
                && let Err(error) = self.run_command(cmd, w, cx)
            {
                self.present(Panel::ViewError(error.into()), w, cx);
            }
            return true;
        }
        if views.read(cx).address_focused(w, cx) {
            return false;
        }
        if !e.prefer_character_input && views.update(cx, |v, cx| v.tree_key(e, w, cx)) {
            w.prevent_default();
            return true;
        }
        if key == "l" && e.keystroke.modifiers == gpui::Modifiers::secondary_key(cx) {
            views.update(cx, |v, cx| v.focus_address(w, cx));
            return true;
        }
        if key == "escape" {
            self.show(w, cx);
            return true;
        }
        false
    }

    pub(super) fn change_terminal_directory(
        &mut self,
        path: &Path,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let error = tr("Switch to a local Bash or Zsh prompt to change folders.");
        let Some(command) = cd_command(path) else {
            return self.present(
                Panel::ViewError(tr("Use a UTF-8 path without control characters.").into()),
                w,
                cx,
            );
        };
        if self.current.is_none()
            && let Some(&(id, _)) = self.file_terminal()
        {
            self.select_view(id, w, cx);
        }
        let Some((key, page)) = self.active_page() else {
            return self.present(Panel::ViewError(error.into()), w, cx);
        };
        let key = *key;
        let client = page.read(cx);
        if self.launchers.is_none()
            || client.route.host().is_some()
            || !client.accepts_input()
            || client.composing(cx)
        {
            return self.present(Panel::ViewError(error.into()), w, cx);
        }
        let seq = client.frame.seq;
        let path = path.to_owned();
        let Ok(request) = client.view.foreground() else {
            return self.present(Panel::ViewError(error.into()), w, cx);
        };
        cx.spawn_in(w, async move |this, cx| {
            let target = request
                .recv()
                .await
                .ok()
                .and_then(Result::ok)
                .and_then(|r| r.target);
            let _ = this.update_in(cx, |tabs, w, cx| {
                if tabs.panel.is_some() || tabs.active_page().is_none_or(|(id, _)| *id != key) {
                    return;
                }
                let Some(shell) = target.filter(|t| matches!(t.program.as_str(), "bash" | "zsh"))
                else {
                    return tabs.present(Panel::ViewError(error.into()), w, cx);
                };
                tabs.terminal().1.update(cx, |page, cx| {
                    if !page.accepts_input() || page.composing(cx) {
                        return page.status(error, cx);
                    }
                    if page.frame.seq != seq {
                        return page.status("Screen changed. Review the new prompt.", cx);
                    }
                    if platform::process::gladterm_shell(shell.group) {
                        if !page.frame.mode("bracketed") {
                            return page.status(error, cx);
                        }
                        return page.change_folder(&path, shell, w, cx);
                    }
                    match grid::paste(&command, page.frame.mode("bracketed")) {
                        Ok(data) => {
                            page.preview(page.frame.seq, command, data, w, cx);
                            if let Mode::Review { target, .. } = &mut page.mode {
                                *target = Some(shell);
                            }
                        }
                        Err(message) => page.status(message, cx),
                    }
                });
            });
        })
        .detach();
    }
}

impl Client {
    fn change_folder(
        &mut self,
        path: &Path,
        shell: Foreground,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let request = match self
            .view
            .guarded(folder_key(path), self.frame.seq, Some(shell))
        {
            Ok(rx) => rx,
            Err(error) => return self.pause(&error, w, cx),
        };
        let reply = cx.spawn_in(w, async move |this, cx| {
            let result = request.recv().await;
            let _ = this.update_in(cx, |page, w, cx| match result {
                Ok(Ok(_)) => {
                    page.switch(Mode::Terminal, w, cx);
                    page.status(page.terminal_help(), cx);
                }
                Ok(Err(error)) => page.pause(&error, w, cx),
                Err(_) => page.pause(
                    "Switch to a local Bash or Zsh prompt to change folders.",
                    w,
                    cx,
                ),
            });
        });
        self.switch(Mode::Sending { _reply: reply }, w, cx);
    }
}

// _gladterm_cd reads the data directly from the tty. No literal path bytes
// can act as a key, a delimiter or shell syntax.
fn folder_key(path: &Path) -> Vec<u8> {
    let mut key = b"\x1b[998~".to_vec();
    for byte in path.as_os_str().as_encoded_bytes() {
        write!(&mut key, "\\x{byte:02x}").unwrap();
    }
    key.push(b'~');
    key
}

fn cd_command(path: &Path) -> Option<String> {
    let path = path.to_str()?;
    (!path.chars().any(char::is_control))
        .then(|| format!("cd -- '{}'", path.replace('\'', "'\\''")))
}

#[test]
fn cd_quotes_shell_syntax_as_a_single_path() {
    let path = Path::new("/work/a'b $(date)");
    assert_eq!(cd_command(path).unwrap(), r"cd -- '/work/a'\''b $(date)'");
    assert!(cd_command(Path::new("/work/x\ny")).is_none());
}
