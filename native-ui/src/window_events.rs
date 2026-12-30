//! Optional, window-local formatting. Lua runs off the desktop thread and
//! receives only changes to the active local pane's presentation metadata.
use super::{Tabs, titles::Header};
use crate::worker::{caption, lua::script::Script};
use async_channel::{Receiver, Sender, bounded};
use gpui::{App, Context, Task, Window};
use mlua::{Error, LuaString, Result};
use std::{
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};

#[derive(Default, PartialEq)]
struct State {
    pane: u64,
    session: u64,
    tab: usize,
    tabs: usize,
    panes: usize,
    width: u32,
    height: u32,
    focused: bool,
    watching: bool,
    title: Option<String>,
    tab_title: String,
}

impl State {
    fn change(&self, old: &Self) -> &'static str {
        if self.tab != old.tab {
            "tab-changed"
        } else if self.pane != old.pane {
            "pane-changed"
        } else if self.focused != old.focused {
            "window-focus-changed"
        } else if self.watching != old.watching {
            "access-changed"
        } else if self.width != old.width || self.height != old.height {
            "window-resized"
        } else if self.tabs != old.tabs || self.panes != old.panes {
            "layout-changed"
        } else {
            "title-changed"
        }
    }

    fn format(&self, script: &Script, kind: &str) -> Result<Labels> {
        let event = script.lua.create_table()?;
        event.raw_set("kind", kind)?;
        event.raw_set("pane", self.pane)?;
        event.raw_set("session", self.session)?;
        event.raw_set("tab", self.tab)?;
        event.raw_set("tabs", self.tabs)?;
        event.raw_set("panes", self.panes)?;
        event.raw_set("width", self.width)?;
        event.raw_set("height", self.height)?;
        event.raw_set("focused", self.focused)?;
        event.raw_set("watching", self.watching)?;
        event.raw_set("title", self.title.as_deref())?;
        event.raw_set("tab_title", self.tab_title.as_str())?;
        let labels = script.call(event)?;
        let text = |key| -> Result<Option<String>> {
            let Some(s) = labels.raw_get::<Option<LuaString>>(key)? else {
                return Ok(None);
            };
            let s = s.to_str()?;
            if !caption(&s, 80) {
                return Err(Error::runtime(format!(
                    "Use 1–80 printable characters for {key}."
                )));
            }
            Ok(Some(s.to_owned()))
        };
        Ok(Labels {
            title: text("title")?,
            tab_title: text("tab_title")?,
            status: text("status")?,
        })
    }
}

#[derive(Default)]
pub(super) struct Labels {
    pub(super) title: Option<String>,
    pub(super) tab_title: Option<String>,
    pub(super) status: Option<String>,
}

type Update = std::result::Result<(Arc<State>, Labels), String>;

fn run(
    path: &Path,
    initial: &'static str,
    stopped: Arc<AtomicBool>,
    requests: Receiver<Arc<State>>,
    replies: &Sender<Update>,
) -> Result<()> {
    let path = path
        .to_str()
        .ok_or_else(|| Error::runtime("Use a UTF-8 config path."))?;
    let Ok(mut state) = requests.recv_blocking() else {
        return Ok(());
    };
    let (script, _) = Script::load(path, "window", stopped)?;
    let mut kind = initial;
    loop {
        let labels = state.format(&script, kind)?;
        if replies.send_blocking(Ok((state.clone(), labels))).is_err() {
            break;
        }
        let Ok(next) = requests.recv_blocking() else {
            break;
        };
        kind = next.change(&state);
        state = next;
    }
    Ok(())
}

pub(super) struct Events {
    pub(super) labels: Labels,
    /// Why the script stopped. It stays off until the next reload.
    pub(super) error: Option<String>,
    last: Option<Arc<State>>,
    requests: Sender<Arc<State>>,
    stopped: Arc<AtomicBool>,
    _reader: Task<()>,
}

impl Drop for Events {
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::Relaxed);
    }
}

impl Tabs {
    pub(super) fn load_window_events(
        &mut self,
        initial: &'static str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.install_window_events(initial, Self::window_script(), w, cx);
    }

    pub(super) fn window_script() -> Option<std::path::PathBuf> {
        let path = crate::plugin_paths::config_dir()
            .ok()?
            .join("window-events.lua");
        path.is_file().then_some(path)
    }

    pub(super) fn install_window_events(
        &mut self,
        initial: &'static str,
        path: Option<std::path::PathBuf>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.events = None;
        if self.launchers.is_none()
            || std::env::var_os("GLADTERM_NO_STARTUP").is_some_and(|s| s == "1")
        {
            return;
        }
        let Some(path) = path else { return };
        let (send, requests) = bounded(1);
        let (replies, receive) = bounded(1);
        let stopped = Arc::new(AtomicBool::new(false));
        let stop = stopped.clone();
        let worker = thread::Builder::new()
            .name("gladterm-window".into())
            .spawn(move || {
                if let Err(e) = run(&path, initial, stop, requests, &replies) {
                    let _ = replies.send_blocking(Err(e.to_string().chars().take(512).collect()));
                }
            });
        let reader = cx.spawn_in(w, async move |this, cx| {
            let error = match worker {
                Err(e) => e.to_string(),
                Ok(_) => loop {
                    let (state, labels) = match receive.recv().await {
                        Ok(Ok(reply)) => reply,
                        Ok(Err(e)) => break e,
                        Err(e) => break e.to_string(),
                    };
                    if this
                        .update_in(cx, |tabs, w, cx| {
                            let Some(events) = &mut tabs.events else {
                                return;
                            };
                            if events
                                .last
                                .as_ref()
                                .is_some_and(|last| Arc::ptr_eq(last, &state))
                            {
                                events.labels = labels;
                                if tabs.panel.is_none() {
                                    tabs.title(w, cx);
                                    cx.notify();
                                }
                            }
                        })
                        .is_err()
                    {
                        return;
                    }
                },
            };
            let _ = this.update_in(cx, |tabs, w, cx| {
                if let Some(events) = &mut tabs.events {
                    events.labels = Labels::default();
                    events.error = Some(error.clone());
                }
                let message = crate::i18n::msg(
                    "Fix window-events.lua and save Settings to reload. {}",
                    &[&error],
                );
                if let Some((_, page)) = tabs.active_page() {
                    page.update(cx, |page, cx| page.status(message, cx));
                } else {
                    eprintln!("{message}");
                }
                if tabs.panel.is_none() {
                    tabs.title(w, cx);
                    cx.notify();
                }
            });
        });
        self.events = Some(Box::new(Events {
            labels: Labels::default(),
            error: None,
            last: None,
            requests: send,
            stopped,
            _reader: reader,
        }));
    }

    pub(super) fn update_window_events(&mut self, w: &Window, cx: &App) {
        let Some(events) = self.events.as_mut().filter(|e| e.error.is_none()) else {
            return;
        };
        if self.panel.is_some() {
            return;
        }
        let Some((pane, page)) = self
            .current
            .map(|i| &self.pages[i])
            .filter(|(_, page)| page.read(cx).route.host().is_none())
        else {
            events.last = None;
            events.labels = Labels::default();
            return;
        };
        let page = page.read(cx);
        let state = State {
            pane: *pane,
            session: page.view.id,
            tab: self.group + 1,
            tabs: self.groups.len(),
            panes: self.pages.len(),
            width: f32::from(w.viewport_size().width) as u32,
            height: f32::from(w.viewport_size().height) as u32,
            focused: w.is_window_active(),
            watching: page.view.watching(),
            title: self.window_title.clone(),
            tab_title: Header::Terminal(page).tab_title(&self.groups[self.group]),
        };
        if events.last.as_deref() == Some(&state) {
            return;
        }
        if events.last.as_ref().is_some_and(|last| last.pane != *pane) {
            events.labels = Labels::default();
        }
        let state = Arc::new(state);
        events.last = Some(state.clone());
        // A slow formatter only needs the most recent visible state.
        let _ = events.requests.force_send(state);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn callbacks_share_state_but_do_not_inherit_their_own_labels() {
        let file = tempfile::NamedTempFile::new().unwrap();
        fs::write(
            file.path(),
            r#"
            local visits = 0
            function window(e)
              assert(not os and not io and not gladterm and not e.lines)
              if e.kind == 'pane-changed' then visits = visits + 1 end
              return {title = e.tab_title .. visits, status = e.kind}
            end
        "#,
        )
        .unwrap();
        let (script, _) =
            Script::load(file.path().to_str().unwrap(), "window", Arc::default()).unwrap();
        let mut state = State {
            pane: 1,
            tab: 1,
            tab_title: "A".into(),
            ..State::default()
        };
        for pane in [2, 3] {
            let old = State {
                pane: pane - 1,
                tab: 1,
                ..State::default()
            };
            state.pane = pane;
            let labels = state.format(&script, state.change(&old)).unwrap();
            assert_eq!(labels.title.unwrap(), format!("A{}", pane - 1));
            assert_eq!(labels.status.as_deref(), Some("pane-changed"));
        }
    }

    #[test]
    fn scripts_cannot_put_control_sequences_in_window_titles() {
        let file = tempfile::NamedTempFile::new().unwrap();
        fs::write(
            file.path(),
            r#"function window() return {title = 'Title\27]'} end"#,
        )
        .unwrap();
        let (script, _) =
            Script::load(file.path().to_str().unwrap(), "window", Arc::default()).unwrap();
        let error = State::default()
            .format(&script, "window-opened")
            .err()
            .unwrap();
        assert!(error.to_string().contains("printable"));
    }
}
