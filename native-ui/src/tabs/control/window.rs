//! `gladterm window`
use super::{
    Answer, Order, Reply,
    tab::{Doomed, Terms, new_title, tool_item},
};
use crate::{
    platform::window::minimum_size,
    tabs::{
        Tabs,
        control::Launch,
        search_window::Request,
        settings_window,
        windows::{Desktop, Open},
    },
};
use anyhow::{Result, ensure};
use gladterm_control::{
    Action as Cmd,
    commands::{
        Failure, FilePath, Nothing,
        window::{InWindow, Page, Section, Switch, WindowState},
    },
    permission::Level,
};
use gpui::{AppContext, Context, Window, px};
use serde_json::json;

/// Whether a window with this state has to change.
fn changes(state: Option<Switch>, on: bool) -> bool {
    match state.unwrap_or(Switch::On) {
        Switch::On => !on,
        Switch::Off => on,
        Switch::Toggle => true,
    }
}

fn page_of(page: Page) -> settings_window::Page {
    use settings_window::Page as To;
    match page {
        Page::Appearance => To::Appearance,
        Page::Language => To::Language,
        Page::Fonts => To::Fonts,
        Page::Acp => To::Acp,
        Page::Hosts => To::Hosts,
        Page::Plugins => To::Plugins,
        Page::Keys => To::Keys,
        Page::Terminal => To::Terminal,
        Page::Search => To::Search,
        Page::Tools => To::Tools,
        Page::About => To::About,
    }
}

fn section_of(section: Option<Section>) -> Cmd {
    match section.unwrap_or(Section::Terminals) {
        Section::Terminals => Cmd::Search,
        Section::Files => Cmd::FileSearch,
        Section::Conversations => Cmd::HistorySearch,
        Section::Commands => Cmd::Palette,
        Section::Help => Cmd::Help,
    }
}

impl Tabs {
    pub(super) fn window_command(
        &mut self,
        request: InWindow,
        order: &Order,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Answer> {
        match request {
            InWindow::Get {} => Answer::now(self.window_state(order.window, w, cx)),
            InWindow::New {
                agent,
                tool,
                directory,
                title,
                argv,
            } => {
                let chosen = [agent.is_some(), tool.is_some(), !argv.is_empty()];
                if chosen.into_iter().filter(|set| *set).count() > 1 {
                    return Err(Failure::usage(
                        "Choose one of --agent, --tool and a program after --.",
                    )
                    .into());
                }
                if tool.is_some() && directory.is_some() {
                    return Err(Failure::usage("--directory needs a new terminal.").into());
                }
                let title = title
                    .map(|t| new_title(Some(t), false))
                    .transpose()?
                    .flatten();
                let open = match tool {
                    Some(tool) => Open::Tool(tool_item(tool)),
                    None => Open::Program(
                        None,
                        Launch {
                            origin: Some(self.command_origin(order, cx)?),
                            cwd: directory.map(|FilePath(path)| path),
                            argv,
                            reply: None,
                        },
                    ),
                };
                self.window_with(open, agent, title, order, w, cx)
            }
            InWindow::Close { keep, end, discard } => {
                if self.search_saving(cx) {
                    anyhow::bail!("The search window is replacing text. Try again afterwards.");
                }
                let terms = Terms { keep, end, discard };
                self.close_quietly(Doomed::Window, terms, order, w, cx)
            }
            InWindow::Focus {} => {
                w.activate_window();
                Answer::now(Nothing)
            }
            InWindow::Rename { title, reset } => {
                self.window_title = new_title(title, reset)?;
                if self.panel.is_none() {
                    self.title(w, cx);
                }
                let name = &self.window_title;
                self.changed("window.renamed", || json!({ "name": name }));
                Answer::now(Nothing)
            }
            InWindow::Resize { width, height } => {
                if width.is_none() && height.is_none() {
                    return Err(Failure::usage("Use --width, --height or both.").into());
                }
                ensure!(
                    !w.is_fullscreen() && !w.is_maximized(),
                    "The window is full screen or maximized. Turn that off first."
                );
                let mut size = w.viewport_size();
                let least = minimum_size();
                for (value, side, least) in [
                    (width, &mut size.width, least.width),
                    (height, &mut size.height, least.height),
                ] {
                    let Some(value) = value else { continue };
                    let value = px(value as f32);
                    if value < least || value > px(16384.) {
                        return Err(Failure::usage(format!(
                            "Use {} to 16384 pixels.",
                            f32::from(least)
                        ))
                        .into());
                    }
                    *side = value;
                }
                w.resize(size);
                Answer::now(Nothing)
            }
            InWindow::Minimize {} => {
                w.minimize_window();
                Answer::now(Nothing)
            }
            InWindow::Maximize { state } => {
                if changes(state, w.is_maximized()) {
                    w.zoom_window();
                }
                Answer::now(Nothing)
            }
            InWindow::Fullscreen { state } => {
                if changes(state, w.is_fullscreen()) {
                    w.toggle_fullscreen();
                }
                Answer::now(Nothing)
            }
            InWindow::Settings { page } => {
                self.settings(page.map(page_of), None, order.focus, w, cx);
                Answer::now(Nothing)
            }
            InWindow::Search { section } => {
                self.open_search(Request::Section(section_of(section)), w, cx);
                Answer::now(Nothing)
            }
        }
    }

    fn window_state(&self, number: u64, w: &Window, cx: &Context<Self>) -> WindowState {
        let active = (!self.groups.is_empty()).then_some(self.group);
        let size = w.viewport_size();
        WindowState {
            window: number,
            title: self
                .window_title
                .clone()
                .or_else(|| active.map(|index| self.tab_title(index, cx)))
                .unwrap_or_else(|| "GladTerm".into()),
            name: self.window_title.clone(),
            focused: w.is_window_active(),
            maximized: w.is_maximized(),
            fullscreen: w.is_fullscreen(),
            width: f32::from(size.width).round() as u32,
            height: f32::from(size.height).round() as u32,
            tabs: self.groups.len(),
            tab: active.map(|index| index + 1),
            pane: active.map(|index| self.groups[index].selected),
            project: self.project_root(cx).to_string_lossy().into_owned(),
            blocked: self.check_free(cx).err().map(|e| e.to_string()),
        }
    }

    /// Open a window and wait until its program runs. Without a program there
    /// is no window either.
    fn window_with(
        &mut self,
        open: Open,
        agent: Option<String>,
        title: Option<String>,
        order: &Order,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Answer> {
        let allowed = agent
            .is_some()
            .then(|| self.permit(order, Level::Input, None, w, cx))
            .transpose()?;
        let focus = order.focus;
        let work = cx.spawn_in(w, async move |tabs, cx| {
            if let Some(allowed) = allowed {
                allowed.await?;
            }
            let reader = match agent {
                Some(name) => {
                    let find = async move { crate::tabs::launcher::acp::reader(&name) };
                    Some(cx.background_spawn(find).await?)
                }
                None => None,
            };
            let (tx, rx) = async_channel::bounded::<Reply>(1);
            let (open, program) = match open {
                Open::Program(_, launch) => {
                    let reply = Some(tx);
                    (Open::Program(reader, Launch { reply, ..launch }), true)
                }
                open => (open, false),
            };
            let work = tabs.update_in(cx, |tabs, w, cx| {
                let opened = tabs.new_desktop(open, focus, w, cx);
                let work = cx.spawn(async move |_, cx| {
                    let Desktop { window, .. } = opened
                        .await?
                        .ok_or_else(|| anyhow::anyhow!("The new window closed at once."))?;
                    if program
                        && let Err(e) = rx
                            .recv()
                            .await
                            .unwrap_or_else(|_| Err("The new window was closed.".into()))
                    {
                        let _ = window.update(cx, |_, w, _| w.remove_window());
                        anyhow::bail!(e);
                    }
                    window.update(cx, |dest, w, cx| {
                        if title.is_some() {
                            dest.window_title = title;
                            dest.title(w, cx);
                        }
                        dest.first_place(cx)
                    })?
                });
                Self::settle(work, cx)
            })?;
            work.await
        });
        Answer::later(work, cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_state_that_is_already_there_changes_nothing() {
        assert!(changes(None, false) && !changes(None, true));
        assert!(!changes(Some(Switch::Off), false) && changes(Some(Switch::Off), true));
        assert!(changes(Some(Switch::Toggle), false) && changes(Some(Switch::Toggle), true));
    }
}
