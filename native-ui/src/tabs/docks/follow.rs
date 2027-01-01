//! Follow a local PTY by service instance and session number, independently of its tabs.
use super::{Item, Kind, Panel, Tabs, Views, tr};
use crate::{
    Client, Foreground, Mode, grid, platform,
    views::{
        Follow,
        project::{Choice, Link},
    },
};
use gpui::{Context, Entity, KeyDownEvent, Task, Window, prelude::*};
use std::{
    io::Write,
    path::{Path, PathBuf},
    time::Duration,
};

pub(super) enum Subscription {
    /// A folder that does not change by itself.
    Folder(PathBuf),
    Terminal {
        source: Follow,
        _task: Task<()>,
    },
    Files {
        id: u64,
        _watch: gpui::Subscription,
        _closed: gpui::Subscription,
    },
}

impl Tabs {
    // A folder command can only target a visible, previously focused shell.
    pub(in crate::tabs) fn file_terminal(&self) -> Option<&(u64, Entity<crate::Client>)> {
        let id = self.last_terminal?;
        let group = self.groups.get(self.group)?;
        if !group.tree.visible(id) || self.zoomed.is_some_and(|zoom| zoom != id) {
            return None;
        }
        self.pages.iter().find(|(key, _)| *key == id)
    }

    pub(super) fn sync_folder_sources(&mut self, cx: &mut Context<Self>) {
        let linked: Vec<_> = self
            .docks
            .panes
            .iter()
            .filter(|(item, p)| {
                // Files may have to follow for a visible Git pane.
                matches!(item, Item::Builtin(Kind::Files, _))
                    || matches!(p.view.read(cx).follow, Follow::Auto | Follow::Active)
            })
            .map(|(item, p)| (item.clone(), p.view.clone()))
            .collect();
        for (item, view) in linked {
            self.sync_follow(&item, &view, cx);
        }
        self.link_projects(cx);
    }

    /// Tell each pane whether it shows the project of the window.
    pub(super) fn link_projects(&self, cx: &mut Context<Self>) {
        let lead = self.existing(Kind::Files);
        let project = match lead.as_ref().and_then(|lead| self.docks.panes.get(lead)) {
            Some(files) => files.view.read(cx).follow.clone(),
            None if self.docks.chosen.is_none() => Follow::Active,
            None => Follow::Fixed,
        };
        for (item, pane) in &self.docks.panes {
            let own = match item {
                Item::Builtin(Kind::Files, _) => lead.as_ref().is_some_and(|lead| lead != item),
                Item::Builtin(Kind::Git, _) => pane.view.read(cx).follow != Follow::Auto,
                _ => continue,
            };
            let project = project.clone();
            pane.view
                .update(cx, |v, cx| v.set_link(Link { own, project }, cx));
        }
    }

    /// Files leads and Git follows it. Other panes with a folder of their own
    /// stay there.
    pub(super) fn choose_project(
        &mut self,
        item: &Item,
        view: &Entity<Views>,
        choice: Choice,
        cx: &mut Context<Self>,
    ) {
        let mut git = matches!(item, Item::Builtin(Kind::Git, _));
        let shown = view.read(cx);
        let (root, own) = (shown.root().to_owned(), shown.follow != Follow::Auto);
        let files = if git {
            self.existing(Kind::Files)
                .and_then(|item| self.docks.panes.get(&item))
                .map(|pane| pane.view.clone())
        } else {
            Some(view.clone())
        };
        match (files, choice) {
            // Only this pane returns to the project.
            (_, Choice::Follow(Follow::Auto)) => {}
            // These stay in the folder of this pane.
            (_, Choice::Follow(Follow::Fixed)) if git && own => {
                git = false;
                view.update(cx, |v, cx| v.follow_source(Follow::Fixed, cx));
            }
            (None, Choice::Follow(source @ Follow::Session { .. })) => {
                git = false;
                view.update(cx, |v, cx| v.follow_source(source, cx));
            }
            (Some(files), Choice::Folder(path)) => {
                files.update(cx, |v, cx| {
                    // A terminal that is still followed would cancel the choice.
                    v.pin_directory(cx);
                    v.navigate(path, cx);
                });
            }
            (Some(files), Choice::Follow(source)) => {
                files.update(cx, |v, cx| v.follow_source(source, cx));
            }
            (None, Choice::Follow(Follow::Active)) => self.docks.chosen = None,
            (None, choice @ (Choice::Folder(_) | Choice::Follow(_))) => {
                let path = match choice {
                    Choice::Folder(path) => path,
                    _ => root,
                };
                // Files opens here next, not where it was closed before.
                self.docks.closed = None;
                self.docks.project.clone_from(&path);
                self.docks.chosen = Some(path);
            }
            // The others belong to Search or have become a folder.
            (_, Choice::All | Choice::Conversation | Choice::Pick | Choice::Bookmark(..)) => {}
        }
        if git {
            view.update(cx, |v, cx| v.follow_source(Follow::Auto, cx));
        }
        self.sync_folder_sources(cx);
        cx.notify();
    }

    /// A hidden Files pane still leads the Git panes that show its project.
    fn leads_git(&self, item: &Item, cx: &gpui::App) -> bool {
        matches!(item, Item::Builtin(Kind::Files, _))
            && self.docks.panes.iter().any(|(other, pane)| {
                matches!(other, Item::Builtin(Kind::Git, _))
                    && match pane.view.read(cx).follow {
                        Follow::Auto => self.existing(Kind::Files).as_ref() == Some(item),
                        Follow::Files(id) => id == item.id(),
                        _ => false,
                    }
                    && self.tool_visible(other)
            })
    }

    pub(super) fn sync_follow(
        &mut self,
        item: &Item,
        views: &Entity<Views>,
        cx: &mut Context<Self>,
    ) {
        // A new choice starts over, even with the terminal it followed before.
        let asked = views.update(cx, |v, _| std::mem::take(&mut v.follow_asked));
        if asked && let Some(pane) = self.docks.panes.get_mut(item) {
            pane.following = None;
        }
        let mode = &views.read(cx).follow;
        let used = self.tool_visible(item) || self.leads_git(item, cx);
        if !used || matches!(mode, Follow::Fixed | Follow::Closed) {
            if let Some(pane) = self.docks.panes.get_mut(item) {
                pane.following = None;
            }
            return;
        }
        if *mode == Follow::Auto
            && let Some(path) = self.docks.chosen.clone()
        {
            let Some(pane) = self.docks.panes.get_mut(item) else {
                return;
            };
            if !matches!(&pane.following, Some(Subscription::Folder(shown)) if *shown == path) {
                pane.following = Some(Subscription::Folder(path.clone()));
                views.update(cx, |v, cx| v.follow_directory(Ok(path), cx));
            }
            return;
        }
        let source = match mode {
            Follow::Auto => self
                .existing(Kind::Files)
                .map_or(Follow::Active, |item| Follow::Files(item.id())),
            value => value.clone(),
        };
        let source = if source == Follow::Active {
            self.file_terminal()
                .map(|(_, page)| page.read(cx))
                .filter(|page| {
                    page.route.host().is_none() && views.read(cx).local_service.is_some()
                })
                .map_or(Follow::Active, |page| Follow::session(&page.view))
        } else {
            source
        };
        let Some(pane) = self.docks.panes.get_mut(item) else {
            return;
        };
        if let Follow::Files(id) = source {
            if matches!(&pane.following, Some(Subscription::Files {id: watched, ..}) if id == *watched)
            {
                return;
            }
            let Some(files) = crate::views::instances::files(id, cx) else {
                pane.following = None;
                views.update(cx, |v, cx| v.files_closed(cx));
                return;
            };
            let mut last = files.read(cx).root().to_owned();
            let sub = views.update(cx, |v, cx| {
                v.follow_files(last.clone(), cx);
                let watch = cx.observe(&files, move |v, files, cx| {
                    let path = files.read(cx).root();
                    if path != last {
                        last = path.to_owned();
                        v.follow_files(last.clone(), cx);
                    }
                });
                let closed = cx.observe_release(&files, |v, _, cx| v.files_closed(cx));
                Subscription::Files {
                    id,
                    _watch: watch,
                    _closed: closed,
                }
            });
            pane.following = Some(sub);
            return;
        }
        let source = if source == Follow::Active {
            // A tab without a local terminal stays with the last one. Only who
            // has just chosen this hears that there is none.
            if *mode == Follow::Auto {
                pane.following = None;
                return;
            }
            if asked {
                pane.last_followed = None;
                views.update(cx, |v, cx| {
                    let error = tr("Choose a local terminal to follow.");
                    v.follow_directory(Err(error.into()), cx);
                });
            }
            match pane.last_followed.clone() {
                Some(last) => last,
                None => return,
            }
        } else {
            if *mode == Follow::Active {
                pane.last_followed = Some(source.clone());
            }
            source
        };
        if matches!(&pane.following, Some(Subscription::Terminal { source: watched, .. }) if *watched == source)
        {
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
                match v.follow {
                    // The window goes on to another terminal, if there is one.
                    Follow::Active => return,
                    Follow::Session { .. } => v.follow = Follow::Closed,
                    _ => {}
                }
                v.follow_directory(Err(tr("Choose a local terminal to follow.").into()), cx);
            });
        });
        pane.following = Some(Subscription::Terminal {
            source,
            _task: task,
        });
    }

    pub(in crate::tabs) fn folder_key(
        &mut self,
        e: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let key = &e.keystroke.key;
        let leaves = key == "escape" && !cx.has_active_drag();
        let Some((item, views)) = self.docks.panes.iter().find_map(|(item, p)| {
            (matches!(item, Item::Builtin(Kind::Files | Kind::Git, _))
                && p.focus.contains_focused(w, cx))
            .then(|| (item, p.view.clone()))
        }) else {
            return false;
        };
        if views.update(cx, |v, cx| v.files_menu_key(e, w, cx)) {
            // The choice can give the keyboard back to a terminal.
            self.swallow_held = key == "enter";
            w.prevent_default();
            return true;
        }
        if matches!(item, Item::Builtin(Kind::Git, _)) {
            if key == "l"
                && e.keystroke.modifiers == gpui::Modifiers::secondary_key(cx)
                && !views.read(cx).address_composing(cx)
            {
                views.update(cx, |v, cx| v.open_folders(w, cx));
                return true;
            }
            // A field keeps this key.
            if leaves && self.docks.panes[item].focus.is_focused(w) {
                self.show(w, cx);
                self.swallow_held = true;
                return true;
            }
            let used = views.update(cx, |v, cx| v.git_key(e, w, cx));
            if used {
                w.prevent_default();
            }
            return used;
        }
        if views.read(cx).writing(w, cx) {
            return false;
        }
        if !e.prefer_character_input && views.update(cx, |v, cx| v.tree_key(e, w, cx)) {
            w.prevent_default();
            return true;
        }
        if key == "l" && e.keystroke.modifiers == gpui::Modifiers::secondary_key(cx) {
            views.update(cx, |v, cx| v.open_folders(w, cx));
            return true;
        }
        if key == "escape" {
            self.show(w, cx);
            self.swallow_held = true;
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
        let sending = Mode::Sending {
            _reply: reply,
            message: None,
        };
        self.switch(sending, w, cx);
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
