//! Review a local file or folder. Inspecting it never starts a ChatView or a launcher.
use super::{Picker, SettingsWindow, page_button, plugins};
use crate::i18n::{msg, tr};
use crate::packages::{self, installer};
use crate::speech::Spoken;
use gpui::{
    Context, Div, FontWeight, ListHorizontalSizingBehavior, PathPromptOptions, Window, div,
    prelude::*, px, rgb, uniform_list,
};
use unicode_width::UnicodeWidthStr;

enum Plan {
    Adapter(plugins::Review),
    Folder(installer::Review),
}

pub(super) struct Preview {
    plan: Plan,
    lines: Vec<String>,
    removed: usize,
    widest: Option<usize>,
}

/// The line that decides how far the list scrolls.
fn widest(lines: &[String]) -> Option<usize> {
    let lines = lines.iter().enumerate();
    lines.max_by_key(|(_, s)| s.width()).map(|(i, _)| i)
}

impl Preview {
    fn open(path: String) -> anyhow::Result<Self> {
        let mut lines = Vec::new();
        let mut added = Vec::new();
        let plan = if std::path::Path::new(&path).is_dir() {
            let plan = installer::Review::open(path, &crate::plugin_paths::directory()?)?;
            let old = plan.previous.as_ref();
            let names = plan
                .next
                .keys()
                .chain(old.into_iter().flat_map(|p| p.keys()));
            for name in names.collect::<std::collections::BTreeSet<_>>() {
                let before = old.and_then(|p| p.get(name));
                let after = plan.next.get(name);
                if before == after {
                    continue;
                }
                let text = |bytes: Option<&Vec<u8>>| {
                    let bytes = bytes?;
                    if (name == "main.lua"
                        || name == "plugin.toml"
                        || (bytes.len() <= 64 * 1024
                            && !bytes.contains(&0)
                            && bytes.split(|&b| b == b'\n').take(1025).count() <= 1024))
                        && let Ok(text) = std::str::from_utf8(bytes)
                    {
                        return Some(text.to_owned());
                    }
                    use sha2::{Digest, Sha256};
                    let hash = crate::checksums::hex(&Sha256::digest(bytes));
                    Some(format!("{} B  SHA-256 {hash}", bytes.len()))
                };
                if before.is_some() {
                    lines.push(format!("--- {name}"));
                }
                if after.is_some() {
                    added.push(format!("+++ {name}"));
                }
                Self::changes(
                    text(before).as_deref().unwrap_or_default(),
                    text(after).as_deref().unwrap_or_default(),
                    &mut lines,
                    &mut added,
                );
            }
            Plan::Folder(plan)
        } else {
            let plan = plugins::Review::open(path)?;
            Self::changes(
                plan.previous.as_deref().unwrap_or_default(),
                &plan.next,
                &mut lines,
                &mut added,
            );
            Plan::Adapter(plan)
        };
        let removed = lines.len();
        lines.extend(added);
        let widest = widest(&lines);
        Ok(Self {
            plan,
            lines,
            removed,
            widest,
        })
    }

    fn changes(previous: &str, next: &str, removed: &mut Vec<String>, added: &mut Vec<String>) {
        // A single replacement range is enough to show all edits without a
        // diff dependency. Keep the line terminators to expose EOF changes.
        let old = previous.split_inclusive('\n').collect::<Vec<_>>();
        let new = next.split_inclusive('\n').collect::<Vec<_>>();
        let first = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
        let tail = old[first..]
            .iter()
            .rev()
            .zip(new[first..].iter().rev())
            .take_while(|(a, b)| a == b)
            .count();
        for (marker, group, lines) in [('-', &old, removed), ('+', &new, added)] {
            for (i, line) in group[first..group.len() - tail].iter().enumerate() {
                let body = line.strip_suffix('\n').unwrap_or(line);
                let mut row = format!("{:>5}  {marker}  ", first + i + 1);
                for c in body.chars() {
                    match c {
                        ' ' | '\'' | '"' | '\\' => row.push(c),
                        _ => row.extend(c.escape_debug()),
                    }
                }
                if !line.ends_with('\n') {
                    row.push_str(tr("   ⟨no newline⟩"));
                }
                lines.push(row);
            }
        }
    }

    pub(super) fn render(&self, card: Div, cx: &Context<SettingsWindow>) -> Div {
        let ui = crate::theme::Theme::get(cx).ui();
        let (source, dest, update, kind, size, permission) = match &self.plan {
            Plan::Adapter(p) => (
                &p.source,
                &p.dest,
                p.previous.is_some(),
                p.kind.label(),
                p.next.len(),
                "This adapter can launch programs with your full user permissions. Only install it if you trust its source.",
            ),
            Plan::Folder(p) => (
                &p.source,
                &p.dest,
                p.previous.is_some(),
                "Plugin",
                p.next.values().map(Vec::len).sum(),
                "New plugins stay off. Updating an enabled plugin reloads it.",
            ),
        };
        let row = |label: &'static str, text: String| {
            div()
                .id((gpui::ElementId::from("row"), label))
                .spoken(format!("{}: {text}", tr(label)))
                .flex()
                .gap_2()
                .text_size(crate::theme::ui_text(cx))
                .child(div().w(px(60.)).text_color(rgb(ui.muted)).child(tr(label)))
                .child(
                    div()
                        .id(label)
                        .flex_1()
                        .min_w_0()
                        .overflow_x_scroll()
                        .whitespace_nowrap()
                        .child(text),
                )
        };
        let list = uniform_list(
            "source-changes",
            self.lines.len(),
            cx.processor(|tabs, range: std::ops::Range<usize>, w, cx| {
                let reading = w.is_a11y_active();
                let Some(p) = &tabs.plugins else {
                    return vec![];
                };
                let Some(preview) = &p.preview else {
                    return vec![];
                };
                range
                    .map(|i| {
                        let (bg, fg) = if i < preview.removed {
                            (0x38212b, 0xffb5c2)
                        } else {
                            (0x122e30, 0xade2cd)
                        };
                        let sign = if i < preview.removed { "-" } else { "+" };
                        div()
                            .id(("change", i))
                            .when(reading, |d| {
                                d.spoken(format!("{sign} {}", preview.lines[i]))
                            })
                            .px_2()
                            .h(crate::theme::terminal_text(cx) + px(6.))
                            .whitespace_nowrap()
                            .bg(rgb(bg))
                            .text_color(rgb(fg))
                            .child(preview.lines[i].clone())
                    })
                    .collect()
            }),
        )
        .with_width_from_item(self.widest)
        .with_horizontal_sizing_behavior(ListHorizontalSizingBehavior::Unconstrained)
        .flex_1()
        .min_h_0()
        .bg(rgb(ui.field))
        .font(crate::fonts::Face::Terminal.current(cx))
        .text_size(crate::theme::terminal_text(cx))
        .line_height(crate::theme::terminal_text(cx) + px(5.));
        card.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(crate::theme::ui_text(cx))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(if update {
                            tr("Update plugin")
                        } else {
                            tr("Install plugin")
                        }),
                )
                .child(
                    div()
                        .text_size(crate::theme::ui_text(cx))
                        .text_color(rgb(ui.link))
                        .child(crate::speech::text(msg(
                            "{}   ·   {} bytes",
                            &[&tr(kind), &size],
                        ))),
                ),
        )
        .child(
            div()
                .child(row("From", source.clone()))
                .child(row("To", dest.display().to_string())),
        )
        .child(
            div()
                .text_size(crate::theme::ui_text(cx))
                .text_color(rgb(ui.warning))
                .child(crate::speech::text(tr(permission))),
        )
        .child(list)
        .child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_size(crate::theme::ui_text(cx))
                        .text_color(rgb(ui.muted))
                        .child(if update {
                            tr("Replaces this copy for all tabs.    Y   Confirm")
                        } else {
                            tr("Available to all tabs.    Y   Confirm")
                        }),
                )
                .child(
                    super::control(ui, "back", tr("Back"))
                        .on_mouse_down(gpui::MouseButton::Left, |_, w, _| w.prevent_default())
                        .flex()
                        .items_center()
                        .justify_center()
                        .min_h(px(30.))
                        .child(crate::icon!("arrow-left", 16.))
                        .tooltip(super::super::toolbar::tip(tr("Back")))
                        .on_click(cx.listener(|tabs, _, _, cx| {
                            if let Some(p) = &mut tabs.plugins {
                                p.preview = None;
                                cx.notify();
                            }
                        })),
                )
                .child(
                    page_button(ui, if update { "Update" } else { "Install" }, true)
                        .on_click(cx.listener(|tabs, _, _, cx| tabs.confirm_install(cx))),
                ),
        )
    }
}

impl SettingsWindow {
    pub(super) fn choose_plugin(&mut self, paste: bool, w: &mut Window, cx: &mut Context<Self>) {
        let Some(p) = &mut self.plugins else {
            return;
        };
        let path = paste.then(|| {
            cx.read_from_clipboard()
                .and_then(|item| item.text())
                .unwrap_or_default()
        });
        let dialog = (!paste).then(|| {
            cx.prompt_for_paths(PathPromptOptions {
                files: true,
                directories: false,
                multiple: false,
                prompt: Some(tr("Review").into()),
            })
        });
        p.notice = None;
        p.inspect = Some(cx.spawn_in(w, async move |tabs, cx| {
            let selected = async {
                if let Some(path) = path {
                    return Ok(Some(path.trim_end_matches(['\n', '\r']).to_owned()));
                }
                let Some(files) = dialog.unwrap().await?? else {
                    return Ok(None);
                };
                let file = files
                    .into_iter()
                    .next()
                    .ok_or_else(|| anyhow::anyhow!(tr("Choose a local file.")))?;
                file.into_os_string()
                    .into_string()
                    .map(Some)
                    .map_err(|_| anyhow::anyhow!(tr("Use a UTF-8 path.")))
            }
            .await;
            let result = match selected {
                Ok(Some(path)) => cx
                    .background_spawn(async move { Preview::open(path) })
                    .await
                    .map(Some),
                Ok(None) => Ok(None),
                Err(e) => Err(anyhow::anyhow!(msg(
                    "File picker unavailable. Use Paste path instead. {}",
                    &[&e],
                ))),
            };
            let _ = tabs.update_in(cx, |tabs, _, cx| {
                if let Some(p) = &mut tabs.plugins {
                    p.inspect = None;
                    match result {
                        Ok(plan) => p.preview = plan.map(Box::new),
                        Err(e) => p.notice = Some(format!("{e:#}")),
                    }
                    cx.notify();
                }
            });
        }));
        cx.notify();
    }

    pub(super) fn confirm_install(&mut self, cx: &mut Context<Self>) {
        let Some(mut current) = self.plugins.take() else {
            return;
        };
        let plan = current.preview.take().unwrap().plan;
        cx.notify();
        // Windows cannot replace the folder that a program of it works in.
        if let Plan::Folder(folder) = &plan
            && folder.previous.is_some()
        {
            packages::stop(Some(&folder.id), cx);
        }
        let work = cx.background_spawn(async move {
            let result = match &plan {
                Plan::Adapter(p) => p.save(),
                Plan::Folder(p) => p.save(),
            };
            let packages = packages::discover().unwrap_or_default();
            (plan, result, plugins::installed(), packages)
        });
        cx.spawn(async move |tabs, cx| {
            let (plan, result, files, packages) = work.await;
            // Settings can be closed by now. The plugin has new files anyway.
            if let Plan::Folder(folder) = &plan {
                cx.update(|cx| match &result {
                    Ok(()) => packages::installed(folder, cx),
                    Err(_) => packages::sync(cx),
                });
            }
            let _ = tabs.update(cx, |tabs, cx| {
                let mut picker = Picker::new(files, packages, tabs.local(cx));
                if let Err(e) = result {
                    picker.notice = Some(format!("{e:#}"));
                } else if let Plan::Folder(folder) = plan {
                    tabs.editor.replace_plugin(&folder.id, folder.turns_off);
                } else if let Plan::Adapter(plan) = plan {
                    let file = plan.dest.to_string_lossy();
                    let name = plan.dest.file_name().unwrap().to_string_lossy();
                    if let Some(i) = picker.files.iter().position(|(_, f)| f == &file) {
                        picker.cursor = i;
                        picker.scroll.scroll_to_item(i);
                    }
                    let hint = msg(
                        "F5 reloads views. Launch with gladterm run {}.",
                        &[&name.strip_suffix(".chat.lua").unwrap()],
                    );
                    picker.notice.get_or_insert_with(|| {
                        if plan.previous.is_some() {
                            msg("Updated {}. {}", &[&name, &hint])
                        } else {
                            msg("Installed {}. {}", &[&name, &hint])
                        }
                    });
                }
                tabs.plugins = Some(picker);
                cx.notify();
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_widest_line_is_not_the_one_with_the_most_bytes() {
        let lines = ["字".repeat(100), "a".repeat(250)];
        assert_eq!(super::widest(&lines), Some(1));
    }
}
