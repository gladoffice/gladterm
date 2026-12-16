//! Review one local file. Inspecting it never starts a Reader or a launcher.
use super::{Kind, Mode, Panel, Picker, Tabs, button, plugins};
use crate::i18n::{msg, tr};
use gpui::{
    Context, Div, FontWeight, ListHorizontalSizingBehavior, PathPromptOptions, Window, div,
    prelude::*, px, rgb, uniform_list,
};

pub(super) struct Preview {
    plan: plugins::Review,
    lines: Vec<String>,
    removed: usize,
    widest: Option<usize>,
}

impl Preview {
    fn new(plan: plugins::Review) -> Self {
        // A single replacement range is enough to show all edits without a
        // diff dependency. Keep the line terminators to expose EOF changes.
        let old = plan
            .previous
            .as_deref()
            .unwrap_or("")
            .split_inclusive('\n')
            .collect::<Vec<_>>();
        let new = plan.next.split_inclusive('\n').collect::<Vec<_>>();
        let first = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
        let tail = old[first..]
            .iter()
            .rev()
            .zip(new[first..].iter().rev())
            .take_while(|(a, b)| a == b)
            .count();
        let mut lines = Vec::new();
        for (marker, group) in [('-', &old), ('+', &new)] {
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
        let removed = old.len() - first - tail;
        let widest = lines
            .iter()
            .enumerate()
            .max_by_key(|(_, s)| s.len())
            .map(|(i, _)| i);
        Self {
            plan,
            lines,
            removed,
            widest,
        }
    }

    pub(super) fn render(&self, card: Div, cx: &Context<Tabs>) -> Div {
        let ui = crate::theme::Theme::get(cx).ui();
        let plan = &self.plan;
        let update = plan.previous.is_some();
        let permission = match plan.kind {
            Kind::Rules => "Rules can style matching text, offer copy actions and pause sending.",
            Kind::Adapter => {
                "This adapter can launch programs with your full user permissions. Only install it if you trust its source."
            }
            _ if plan.source.ends_with(".auto.lua") => {
                "Auto can load this Lua plugin when you open Reader. It can read screen text and transform drafts."
            }
            _ => "This Lua plugin can read the screen and transform drafts you submit to it.",
        };
        let row = |label: &'static str, text: String| {
            div()
                .flex()
                .gap_2()
                .text_size(px(13.))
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
            cx.processor(|tabs, range: std::ops::Range<usize>, _, _| {
                let Some(Panel::Plugins(p)) = &tabs.panel else {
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
                        div()
                            .px_2()
                            .h(px(22.))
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
        .font_family(crate::MONO)
        .text_size(px(13.));
        card.max_w(px(792.))
            .h(px(230. + 22. * self.lines.len().clamp(4, 22) as f32))
            .gap_2()
            .p_4()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(21.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(if update {
                                tr("Update plugin")
                            } else {
                                tr("Install plugin")
                            }),
                    )
                    .child(div().text_size(px(13.)).text_color(rgb(ui.link)).child(msg(
                        "{}   ·   {} bytes",
                        &[&tr(plan.kind.label()), &plan.next.len()],
                    )))
                    .child(Tabs::panel_close(cx)),
            )
            .child(
                div()
                    .child(row("From", plan.source.clone()))
                    .child(row("To", plan.dest.display().to_string())),
            )
            .child(
                div()
                    .text_size(px(14.))
                    .text_color(rgb(ui.warning))
                    .child(tr(permission)),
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
                            .text_size(px(13.))
                            .text_color(rgb(ui.muted))
                            .child(if update {
                                tr("Replaces this copy for all tabs.    Y   Confirm")
                            } else {
                                tr("Available to all tabs.    Y   Confirm")
                            }),
                    )
                    .child(
                        super::control(ui, "back")
                            .role(gpui::Role::Button)
                            .aria_label(tr("Back"))
                            .flex()
                            .items_center()
                            .justify_center()
                            .h(px(30.))
                            .child(crate::icon!("arrow-left", 16.))
                            .tooltip(super::super::toolbar::tip(tr("Back")))
                            .on_click(cx.listener(|tabs, _, _, cx| {
                                if let Some(Panel::Plugins(p)) = &mut tabs.panel {
                                    p.preview = None;
                                    cx.notify();
                                }
                            })),
                    )
                    .child(
                        button(ui, if update { "Update" } else { "Install" })
                            .bg(rgb(ui.accent))
                            .text_color(rgb(ui.on_accent))
                            .hover(|s| s.bg(rgb(ui.accent_hover)))
                            .on_click(cx.listener(|tabs, _, w, cx| tabs.confirm_install(w, cx))),
                    ),
            )
    }
}

impl Tabs {
    pub(super) fn choose_plugin(&mut self, paste: bool, w: &mut Window, cx: &mut Context<Self>) {
        let Some(Panel::Plugins(p)) = &mut self.panel else {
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
                    .background_spawn(async move { plugins::Review::open(path).map(Preview::new) })
                    .await
                    .map(Some),
                Ok(None) => Ok(None),
                Err(e) => Err(anyhow::anyhow!(msg(
                    "File picker unavailable. Use Paste path instead. {}",
                    &[&e],
                ))),
            };
            let _ = tabs.update_in(cx, |tabs, _, cx| {
                if let Some(Panel::Plugins(p)) = &mut tabs.panel {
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

    pub(super) fn confirm_install(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(Panel::Plugins(mut current)) = self.panel.take() else {
            return;
        };
        let plan = current.preview.take().unwrap().plan;
        self.present(Panel::Busy, w, cx);
        let work = cx.background_spawn(async move {
            let result = plan.save();
            (plan, result, plugins::installed())
        });
        cx.spawn_in(w, async move |tabs, cx| {
            let (plan, result, files) = work.await;
            let _ = tabs.update_in(cx, |tabs, w, cx| {
                let mut picker = Picker::new(
                    current.choice,
                    current.event_label,
                    files,
                    tabs.launchers.is_some()
                        && tabs.pages[tabs.current].1.read(cx).route.host().is_none(),
                );
                if let Err(e) = result {
                    picker.notice = Some(format!("{e:#}"));
                } else {
                    let file = plan.dest.to_string_lossy();
                    let name = plan.dest.file_name().unwrap().to_string_lossy();
                    if let Some(i) = picker.files.iter().position(|(_, f)| f == &file) {
                        picker.cursor = i;
                        picker.scroll.scroll_to_item(i);
                    }
                    let hint = if plan.kind == Kind::Adapter {
                        let id = name
                            .strip_suffix(".chat.lua")
                            .or_else(|| name.strip_suffix(".adapter.lua"))
                            .unwrap();
                        msg("F5 reloads views. Launch with gladterm run {}.", &[&id])
                    } else {
                        tr("Select and Apply here, or press F5 in Reader to reload.").to_owned()
                    };
                    picker.notice.get_or_insert_with(|| {
                        if plan.previous.is_some() {
                            msg("Updated {}. {}", &[&name, &hint])
                        } else {
                            msg("Installed {}. {}", &[&name, &hint])
                        }
                    });

                    // Visible Readers stay behind the dialog. Never resume
                    // a newly installed script just because the user hit Esc.
                    for (_, page) in &tabs.pages {
                        page.update(cx, |page, cx| {
                            if matches!(page.mode, Mode::Sleeping | Mode::Reader(_))
                                && page.plugins.as_ref().is_some_and(|s| {
                                    s.plugin == file
                                        || s.rules.iter().any(|r| r == &file)
                                        || s.plugin == "auto" && name.ends_with(".auto.lua")
                                        || s.plugin == "events"
                                            && page.feed.as_ref().is_some_and(|f| f.plugin == file)
                                })
                            {
                                page.pause(tr("Plugin changed. Press F6 to load it."), w, cx);
                            }
                        });
                    }
                }
                tabs.finish_pending(Some(Panel::Plugins(picker)), w, cx);
            });
        })
        .detach();
    }
}
