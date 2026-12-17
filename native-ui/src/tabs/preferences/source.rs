//! Use the file editor for the same draft as the visual controls.
use super::*;

impl Editor {
    pub(super) fn read_edits(&mut self, cx: &App) -> anyhow::Result<()> {
        if let Some(source) = &self.source {
            let options: Preferences = serde_json::from_str(source.read(cx).text())
                .map_err(|e| anyhow::anyhow!("{} · {e}", msg("Fix JSON in {}", &[&"ui.json"])))?;
            options.validate()?;
            self.options = options;
            self.error = None;
            Ok(())
        } else {
            self.sync(cx)?;
            self.options.validate()
        }
    }

    pub(in crate::tabs) fn source_card(&self, card: Div, cx: &Context<SettingsWindow>) -> Div {
        let ui = Theme::get(cx).ui();
        let source = self.source.as_ref().unwrap();
        let buttons = row()
            .justify_end()
            .child(
                button(ui, tr("Cancel"))
                    .tooltip(tip("Esc"))
                    .on_click(cx.listener(|s, _, w, cx| {
                        s.leave_source(false, w, cx);
                    })),
            )
            .child(
                button(ui, tr("Save"))
                    .tooltip(tip("Ctrl+S"))
                    .bg(rgb(ui.accent))
                    .text_color(rgb(ui.on_accent))
                    .on_click(cx.listener(|s, _, w, cx| s.finish_preferences(true, w, cx))),
            );
        card.child(row().child(crate::icon!("code-xml", 18.)).child("ui.json"))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .child(source.clone()),
            )
            .when_some(self.error.clone(), |d, message| {
                d.child(label(ui, message).text_color(rgb(ui.error)))
            })
            .child(buttons)
    }
}

impl SettingsWindow {
    pub(in crate::tabs) fn toggle_source(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.editor.composing(cx) || self.hosts.composing(cx) || !self.shortcuts.can_navigate(cx)
        {
            return;
        }
        if self.editor.source.is_some() {
            self.leave_source(true, w, cx);
            return;
        }
        self.select(Page::Appearance, w, cx);
        if self.page != Page::Appearance {
            return;
        }
        let editor = &mut self.editor;
        if let Err(e) = editor.sync(cx) {
            editor.error = Some(e.to_string());
            cx.notify();
            return;
        }
        let text = serde_json::to_string_pretty(&editor.options).unwrap();
        let focus = cx.focus_handle();
        editor.source = Some(cx.new(|cx| Draft::code(text, "ui.json".into(), focus.clone(), cx)));
        w.focus(&focus, cx);
        cx.notify();
    }

    pub(in crate::tabs) fn leave_source(
        &mut self,
        apply: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let p = &mut self.editor;
        if p.composing(cx) {
            return false;
        }
        if apply && let Err(e) = p.read_edits(cx) {
            p.error = Some(e.to_string());
            cx.notify();
            return false;
        }
        p.source = None;
        p.error = None;
        p.selected = 0;
        p.refresh_hex(cx);
        p.select_face(None, w, cx);
        w.focus(&self.focus, cx);
        cx.notify();
        true
    }
}
