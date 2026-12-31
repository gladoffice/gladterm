//! Use the file editor for the same draft as the visual controls.
use super::*;
use crate::{agents::Kind, tabs::remote};
use std::io::ErrorKind;

pub(in crate::tabs) struct Source {
    pub(super) field: Entity<Draft>,
    // Independent files have no shared form draft to keep edits on navigation.
    original: Option<String>,
    /// The revision of the field before any edit. Undo returns to it.
    opened: u64,
}

impl Source {
    pub(super) fn edited(&self, cx: &App) -> bool {
        self.field.read(cx).revision() != self.opened
    }

    /// Whether this is the draft of the form and not a file of its own.
    pub(super) fn is_draft(&self) -> bool {
        self.original.is_none()
    }
}

impl Page {
    pub(in crate::tabs) fn source_name(self, kind: Kind) -> &'static str {
        match self {
            Self::Keys => "keys.json",
            Self::Hosts => "hosts.json",
            Self::Acp => kind.file(),
            Self::Plugins => "plugins/",
            _ => "settings.json",
        }
    }

    // A file that does not exist yet reads as an empty one.
    fn read_file(self, kind: Kind) -> anyhow::Result<String> {
        let name = self.source_name(kind);
        let file = crate::plugin_paths::config_dir()
            .and_then(|dir| std::fs::read_to_string(dir.join(name)));
        match file {
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(match self {
                Self::Hosts | Self::Acp => "[]",
                _ => "{}",
            }
            .into()),
            file => file.map_err(|e| {
                anyhow::anyhow!("{} · {e}", msg("Check permissions for {}", &[&name]))
            }),
        }
    }
}

// A theme whose file is missing keeps its ID and the default colors, as at
// startup. Refuse one only if this edit introduced it.
pub(super) fn select_themes(
    options: &mut Preferences,
    draft: &Preferences,
    library: &Library,
) -> anyhow::Result<()> {
    for layer in Layer::ALL {
        let id = options.id(layer).to_owned();
        if let Err(e) = options.select_family(layer, &id, library)
            && draft.id(layer) != id
        {
            return Err(e);
        }
    }
    Ok(())
}

pub(super) fn on_disk() -> anyhow::Result<Preferences> {
    let text = Page::Appearance.read_file(Kind::default())?;
    Ok(Preferences::parse(text.as_bytes(), "settings.json")?.0)
}

pub(super) fn unreadable(error: &anyhow::Error) -> String {
    format!(
        "{error:#} · {}",
        tr("Fix the file, then reopen Settings before saving.")
    )
}

pub(super) fn changed(file: &str) -> String {
    msg(
        "{} changed on disk. Copy the edits you need, then reopen Settings.",
        &[&file],
    )
}

impl Editor {
    /// What Save would write now.
    fn staged(&self) -> (Preferences, Library) {
        let (mut options, mut library) = (self.options.clone(), self.library.clone());
        library.stage(&mut options);
        (options, library)
    }

    pub(super) fn read_edits(&mut self, cx: &App) -> anyhow::Result<()> {
        if let Some(source) = &self.source {
            let text = source.field.read(cx).file().to_string();
            let (shown, library) = self.staged();
            let mut options = shown.parse_edit(&text)?;
            select_themes(&mut options, &shown, &library)?;
            // Until Save, edited colors still belong to the theme they come from.
            for l in Layer::ALL {
                let id = self.options.id(l);
                if options.id(l) == shown.id(l) && id != shown.id(l) {
                    options.set_id(l, id.to_owned());
                }
            }
            if options.file_icons != self.options.file_icons {
                let id = &options.file_icons;
                self.icons = Icons::new(id, self.icon_library.get(id)?);
            }
            self.options = options;
            self.error = None;
            Ok(())
        } else {
            self.sync(cx)?;
            self.options.validate()
        }
    }

    pub(in crate::tabs) fn source_card(
        &self,
        page: Page,
        card: Div,
        cx: &Context<SettingsWindow>,
    ) -> Div {
        let ui = Theme::get(cx).ui();
        let source = self.source.as_ref().unwrap();
        let error = if source.original.is_some() {
            self.error.as_ref()
        } else {
            self.failure()
        };
        let buttons = row()
            .justify_end()
            .child(
                button(cx, ui, tr("Cancel"))
                    .tooltip(tip(crate::i18n::shortcut("Esc")))
                    .on_click(cx.listener(|s, _, w, cx| {
                        s.leave_source(false, w, cx);
                    })),
            )
            .child(
                button(cx, ui, tr("Save"))
                    .tooltip(tip(crate::i18n::shortcut("Ctrl+S")))
                    .bg(rgb(ui.accent))
                    .text_color(rgb(ui.on_accent))
                    .on_click(cx.listener(|s, _, w, cx| s.save_source(w, cx))),
            );
        card.child(
            row()
                .child(crate::icon!("code-xml", 18.))
                .child(crate::speech::text(page.source_name(self.kind))),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .bg(rgb(cx.global::<Preferences>().code().background.0))
                .child(source.field.clone()),
        )
        .when_some(error.cloned(), |d, message| {
            d.child(
                div()
                    .text_size(crate::theme::ui_text(cx))
                    .text_color(rgb(ui.error))
                    .child(crate::speech::news(message)),
            )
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
        let page = self.page;
        if page == Page::Plugins {
            return self.open_plugins_folder(cx);
        }
        if page == Page::Hosts && !self.hosts.can_leave(cx) {
            return;
        }
        if page == Page::Acp
            && let Some(form) = &mut self.editor.agents
            && !form.can_leave(cx)
        {
            return;
        }
        let editor = &mut self.editor;
        let independent = matches!(page, Page::Keys | Page::Hosts | Page::Acp);
        let text = if independent {
            match page.read_file(editor.kind) {
                Ok(text) => text,
                // An empty field would look like an empty file.
                Err(e) => return self.unreadable_source(e, cx),
            }
        } else {
            if let Err(e) = editor.sync(cx) {
                editor.error = Some(e.to_string());
                cx.notify();
                return;
            }
            editor.staged().0.to_json().unwrap()
        };
        if page == Page::Hosts {
            self.hosts.stop_pairing(cx);
        }
        let focus = cx.focus_handle();
        let name = page.source_name(editor.kind);
        let original = independent.then(|| text.clone());
        let field = cx.new(|cx| Draft::code(text.into(), name.into(), focus.clone(), cx));
        editor.source = Some(Source {
            original,
            opened: field.read(cx).revision(),
            field,
        });
        editor.error = None;
        w.focus(&focus, cx);
        cx.notify();
    }

    /// Say on the page of this file why its text cannot be shown.
    fn unreadable_source(&mut self, error: anyhow::Error, cx: &mut Context<Self>) {
        match (self.page, &mut self.editor.agents) {
            (Page::Keys, _) => self.shortcuts.feedback = Some(Err(error.to_string())),
            (Page::Acp, Some(form)) => form.report(Err(error)),
            _ => self.hosts.error = Some(error.to_string()),
        }
        cx.notify();
    }

    pub(in crate::tabs) fn save_source(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.editor.composing(cx) {
            return;
        }
        let source = self.editor.source.as_ref().unwrap();
        let text = source.field.read(cx).file().to_string();
        let kind = self.editor.kind;
        let name = self.page.source_name(kind);
        if let Some(original) = &source.original {
            let error = match self.page.read_file(kind) {
                Ok(disk) if disk == *original => None,
                Ok(_) => Some(changed(name)),
                Err(e) => Some(e.to_string()),
            };
            if error.is_some() {
                self.editor.error = error;
                cx.notify();
                return;
            }
        }
        let result: anyhow::Result<()> = match self.page {
            Page::Keys => self
                .main
                .update(cx, |tabs, _, cx| {
                    tabs.change_keys(|keys| keys.save_source(&text), cx)
                })
                .and_then(|r| r),
            Page::Hosts => remote::save_source(&text).map_err(Into::into),
            Page::Acp => kind.save_source(&text),
            _ => return self.finish_preferences(true, w, cx),
        };
        if let Err(e) = result {
            self.editor.error = Some(format!("{name} · {e}"));
            cx.notify();
            return;
        }
        match self.page {
            Page::Keys => {
                self.sync_keys(cx);
                self.shortcuts = Self::shortcuts(&self.keys, cx);
            }
            Page::Hosts => self.hosts = remote::Hosts::new(cx),
            Page::Acp => self.editor.agents = None,
            _ => unreachable!(),
        }
        self.leave_source(false, w, cx);
        self.select(self.page, w, cx);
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
        let source = p.source.as_ref().unwrap();
        let draft = source.is_draft();
        if let Some(original) = &source.original {
            if apply && original != &source.field.read(cx).file().to_string() {
                p.error = Some(tr("Save or discard your edits first.").into());
                cx.notify();
                return false;
            }
        } else if apply && let Err(e) = p.read_edits(cx) {
            p.error = Some(e.to_string());
            cx.notify();
            return false;
        }
        p.source = None;
        p.error = None;
        match self.page {
            // Other pages save the draft too. The fields must show its new text.
            _ if draft => {
                p.selected = 0;
                p.refresh_hex(cx);
                p.select_face(p.face, w, cx);
                if p.face.is_none() {
                    w.focus(&self.focus, cx);
                }
            }
            Page::Keys => self.focus_shortcuts(w, cx),
            Page::Hosts => self.hosts.focus(w, cx),
            _ => w.focus(&self.focus, cx),
        }
        cx.notify();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_edits_keep_a_missing_theme_but_cannot_choose_one() {
        let library = Library::default();
        let mut draft = Preferences::default();
        draft.set_id(Layer::Terminal, "user:Gone".into());
        let mut options = draft.clone();
        options.wheel_lines = 7;
        select_themes(&mut options, &draft, &library).unwrap();
        assert_eq!(options.id(Layer::Terminal), "user:Gone");
        assert!(options.paint == draft.paint);
        options.set_id(Layer::Ui, "user:Other".into());
        assert!(select_themes(&mut options, &draft, &library).is_err());
    }
}
