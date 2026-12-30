//! Local Lua views never receive terminal data. Only the host can copy visible text.
use crate::{
    button::button,
    i18n::tr,
    plugins::paths,
    speech::Spoken,
    worker::{caption, lua::script::Script, valid_id},
};
use anyhow::Context as _;
use gpui::{
    ClipboardItem, Context, FontWeight, MouseButton, SharedString, Task, Window, div, prelude::*,
    rgb,
};
use mlua::{Error, LuaString, Result, Table};
use std::{
    fs, io,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
};

pub(crate) fn discover() -> anyhow::Result<Vec<(String, PathBuf)>> {
    let dir = paths::config_dir()?.join("views");
    let entries = match fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(vec![]),
        Err(e) => return Err(e).with_context(|| format!("Cannot list {}", dir.display())),
    };
    let mut views = Vec::new();
    for entry in entries {
        let entry = entry?;
        let file = entry.file_name();
        if let Some(name) = file.to_str().and_then(|n| n.strip_suffix(".lua"))
            && paths::valid_name(name)
            && entry.file_type()?.is_file()
        {
            views.push((name.to_owned(), entry.path()));
        }
    }
    views.sort_unstable();
    Ok(views)
}

#[derive(Debug)]
pub(crate) enum Row {
    Heading(SharedString),
    Text(SharedString),
    Button { text: SharedString, id: String },
    Copy(SharedString),
}

fn project(script: &Script, root: &str, click: Option<String>) -> Result<Vec<Row>> {
    let event = script.lua.create_table()?;
    event.raw_set("root", root)?;
    event.raw_set("kind", if click.is_some() { "click" } else { "open" })?;
    event.raw_set("id", click)?;
    let rows = script.call(event)?;
    if !(1..=64).contains(&rows.raw_len()) {
        return Err(Error::runtime("Return an array of 1–64 view rows."));
    }
    let mut page = Vec::with_capacity(rows.raw_len());
    for i in 1..=rows.raw_len() {
        let row: Table = rows.raw_get(i)?;
        // Validate before copying. A Lua table can repeat a large string.
        let text: LuaString = row.raw_get("text")?;
        if text.as_bytes().len() > 4096 || !caption(text.to_str()?.as_ref(), 1024) {
            return Err(Error::runtime("Use 1–1024 printable characters per row."));
        }
        let text = SharedString::new(text.to_str()?);
        let kind: LuaString = row.raw_get("kind")?;
        let item = match kind.to_str()?.as_ref() {
            "heading" => Row::Heading(text),
            "text" => Row::Text(text),
            "copy" => Row::Copy(text),
            "button" => {
                let key: LuaString = row.raw_get("id")?;
                let id = key.to_str()?;
                if !valid_id(&id)
                    || page
                        .iter()
                        .any(|r| matches!(r, Row::Button { id: other, .. } if other == id.as_ref()))
                {
                    return Err(Error::runtime(
                        "Give buttons distinct IDs of 1–32 ASCII letters, digits, - or _.",
                    ));
                }
                Row::Button {
                    text,
                    id: id.to_owned(),
                }
            }
            _ => return Err(Error::runtime("Use heading, text, copy or button rows.")),
        };
        page.push(item);
    }
    Ok(page)
}

type Update = std::result::Result<Vec<Row>, String>;

fn run(
    path: &Path,
    root: &Path,
    stopped: Arc<AtomicBool>,
    clicks: mpsc::Receiver<String>,
    updates: &async_channel::Sender<Update>,
) -> Result<()> {
    if !path.symlink_metadata()?.is_file() {
        return Err(Error::runtime("Install a regular Lua file in views."));
    }
    let path = path
        .to_str()
        .ok_or_else(|| Error::runtime("Use a UTF-8 config path."))?;
    let root = root
        .to_str()
        .ok_or_else(|| Error::runtime("Use a UTF-8 local project path."))?;
    let (script, _) = Script::load(path, "view", stopped)?;
    for click in std::iter::once(None).chain(clicks.into_iter().map(Some)) {
        let page = project(&script, root, click)?;
        if updates.send_blocking(Ok(page)).is_err() {
            break;
        }
    }
    Ok(())
}

pub(crate) struct PluginView {
    path: PathBuf,
    root: PathBuf,
    page: std::result::Result<Rc<Vec<Row>>, String>,
    copied: Option<usize>,
    busy: bool,
    clicks: mpsc::SyncSender<String>,
    stopped: Arc<AtomicBool>,
    _updates: Task<()>,
}

impl PluginView {
    pub(crate) fn new(path: PathBuf, root: PathBuf, cx: &mut Context<Self>) -> Self {
        let (clicks, requests) = mpsc::sync_channel(1);
        let (updates, replies) = async_channel::bounded(1);
        let stopped = Arc::new(AtomicBool::new(false));
        let (file, project, stop) = (path.clone(), root.clone(), stopped.clone());
        let start = thread::Builder::new()
            .name("gladterm-view".into())
            .spawn(move || {
                if let Err(e) = run(&file, &project, stop, requests, &updates) {
                    let error = e.to_string().chars().take(512).collect();
                    let _ = updates.send_blocking(Err(error));
                }
            });
        let task = cx.spawn(async move |this, cx| {
            if let Err(e) = start {
                let _ = this.update(cx, |view, cx| {
                    view.busy = false;
                    view.page = Err(format!("Cannot start view: {e}"));
                    cx.notify();
                });
                return;
            }
            loop {
                let page = replies
                    .recv()
                    .await
                    .unwrap_or_else(|_| Err("View stopped.".into()));
                let failed = page.is_err();
                let result = this.update(cx, |view, cx| {
                    view.busy = false;
                    view.page = page.map(Rc::new);
                    cx.notify();
                });
                if failed || result.is_err() {
                    break;
                }
            }
        });
        Self {
            path,
            root,
            clicks,
            stopped,
            _updates: task,
            page: Ok(Rc::default()),
            busy: true,
            copied: None,
        }
    }

    /// The rows or the error, `None` while Lua runs.
    pub(crate) fn page(&self) -> Option<std::result::Result<&[Row], &str>> {
        (!self.busy).then(|| match &self.page {
            Ok(rows) => Ok(rows.as_slice()),
            Err(error) => Err(error.as_str()),
        })
    }

    pub(crate) fn press(&mut self, id: String, cx: &mut Context<Self>) {
        self.copied = None;
        if self.clicks.try_send(id).is_ok() {
            self.busy = true;
        } else {
            self.page = Err("View stopped.".into());
        }
        cx.notify();
    }

    pub(crate) fn reload(&mut self, cx: &mut Context<Self>) {
        *self = Self::new(self.path.clone(), self.root.clone(), cx);
        cx.notify();
    }
}

impl Drop for PluginView {
    fn drop(&mut self) {
        // Dropping clicks wakes an idle thread. The hook stops active Lua code.
        self.stopped.store(true, Ordering::Relaxed);
    }
}

impl Render for PluginView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ui = crate::theme::Theme::get(cx).ui();
        let mut content = div()
            .id("view-rows")
            .min_h_0()
            .flex_1()
            .overflow_y_scroll()
            .px_3()
            .py_2();
        match &self.page {
            Err(message) => {
                content = content
                    .child(
                        div()
                            .text_color(rgb(ui.error))
                            .child(crate::speech::news(tr(
                                "Check your Lua file, then click Reload.",
                            ))),
                    )
                    .child(crate::speech::news(message.clone()));
            }
            Ok(rows) => {
                for (i, row) in rows.iter().enumerate() {
                    let source = rows.clone();
                    let active = move |view: &Self| {
                        !view.busy && view.page.as_ref().is_ok_and(|p| Rc::ptr_eq(p, &source))
                    };
                    let action = |label: SharedString| {
                        button(("view-action", i), label)
                            .rounded_md()
                            .px_3()
                            .py_1()
                            .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                    };
                    let item = match row {
                        Row::Heading(text) => div()
                            .pt_1()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(crate::theme::pane_text(cx))
                            .text_color(rgb(ui.text))
                            .child(text.clone()),
                        Row::Text(text) => div().text_color(rgb(ui.muted)).child(text.clone()),
                        Row::Button { text, id } => {
                            let id = id.clone();
                            div().child(
                                action(text.clone())
                                    .bg(rgb(ui.accent))
                                    .text_color(rgb(ui.on_accent))
                                    .hover(move |s| s.bg(rgb(ui.accent_hover)))
                                    .child(text.clone())
                                    .on_click(cx.listener(move |view, _, _, cx| {
                                        if active(view) {
                                            view.press(id.clone(), cx);
                                        }
                                    })),
                            )
                        }
                        Row::Copy(text) => {
                            let value = text.clone();
                            div()
                                .flex()
                                .gap_2()
                                .items_center()
                                .child(
                                    div()
                                        .min_w_0()
                                        .flex_1()
                                        .font(crate::fonts::Face::Terminal.current(cx))
                                        .text_size(crate::theme::terminal_text(cx))
                                        .line_height(crate::theme::terminal_text(cx) + gpui::px(5.))
                                        .child(text.clone()),
                                )
                                .child(
                                    action(format!("{} · {text}", tr("Copy")).into())
                                        .flex_none()
                                        .bg(rgb(ui.selected))
                                        .text_color(rgb(ui.link))
                                        .hover(move |s| s.bg(rgb(ui.hover)))
                                        .child(if self.copied == Some(i) {
                                            tr("Copied")
                                        } else {
                                            tr("Copy")
                                        })
                                        .on_click(cx.listener(move |view, _, _, cx| {
                                            if active(view) {
                                                cx.write_to_clipboard(ClipboardItem::new_string(
                                                    value.to_string(),
                                                ));
                                                view.copied = Some(i);
                                                cx.notify();
                                            }
                                        })),
                                )
                        }
                    };
                    let item = div().id(("view-row", i)).py_1().child(item);
                    content = content.child(match row {
                        Row::Heading(text) | Row::Text(text) => item.spoken(text.clone()),
                        _ => item,
                    });
                }
            }
        }
        div()
            .size_full()
            .min_h_0()
            .flex()
            .flex_col()
            .overflow_hidden()
            .whitespace_normal()
            .text_size(crate::theme::pane_text(cx))
            .line_height(crate::theme::pane_text(cx) + gpui::px(6.))
            .text_color(rgb(ui.text))
            .bg(rgb(ui.field))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_between()
                    .px_3()
                    .pt_2()
                    .child(
                        div()
                            .text_size(crate::theme::pane_text(cx))
                            .text_color(rgb(ui.muted))
                            .child(if self.busy {
                                tr("Loading…")
                            } else {
                                tr("Local Lua view")
                            }),
                    )
                    .child(
                        button("reload-view", tr("Reload"))
                            .px_3()
                            .py_1()
                            .rounded_md()
                            .bg(rgb(ui.control))
                            .hover(move |s| s.bg(rgb(ui.hover)))
                            .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                            .on_click(cx.listener(|view, _, _, cx| view.reload(cx)))
                            .child(tr("Reload")),
                    ),
            )
            .child(crate::scrollbar::Panel(content))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_bad_actions_oversize_rows_and_resource_exhaustion() {
        let file = tempfile::NamedTempFile::new().unwrap();
        for (body, expected) in [
            ("return {{kind='exec', text='echo'}}", "heading"),
            (
                "return {{kind='copy', text='echo a\\necho b'}}",
                "printable",
            ),
            (
                "local a={kind='button', text='A', id='go'}; return {a, a}",
                "distinct",
            ),
            (
                "local t={}; for i=1,65 do t[i]={kind='text', text='x'} end; return t",
                "64",
            ),
            (
                "local a={kind='copy',text=string.rep('x', 500000)}; return {a,a}",
                "printable",
            ),
            (
                "return {{kind='text', text=string.rep('x', 16000000)}}",
                "memory",
            ),
            ("while true do end", "execution limit"),
        ] {
            fs::write(file.path(), format!("function view(event) {body} end")).unwrap();
            let (script, _) =
                Script::load(file.path().to_str().unwrap(), "view", Default::default()).unwrap();
            let error = project(&script, "/home/user", None)
                .unwrap_err()
                .to_string();
            assert!(error.contains(expected), "{error}");
        }
    }
}
