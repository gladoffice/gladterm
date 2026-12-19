//! Reset only the two preference files owned by this profile.
use super::{
    super::dialog::{Dialog, Outcome, Prompt},
    SettingsWindow,
};
use crate::{
    i18n::{msg, tr},
    theme::Preferences,
};
use gpui::{Context, Window};

impl SettingsWindow {
    pub(super) fn ask_reset(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.editor.composing(cx) || self.hosts.composing(cx) || !self.shortcuts.can_navigate(cx)
        {
            return;
        }
        let parent = cx.weak_entity();
        Dialog::open(
            tr("Reset all settings?"),
            tr(
                "This resets all preferences and keyboard shortcuts. Hosts, custom ACP agents, installed plugins and sessions will be kept.",
            ),
            Prompt::Confirm {
                action: tr("Reset all"),
                warning: Some(tr("Changes you haven’t saved will be discarded.").into()),
            },
            w,
            cx,
            move |_, _, w, cx| {
                parent.update(cx, |s, cx| s.finish_reset(w, cx))??;
                Ok(Outcome::Done)
            },
        );
    }
    fn finish_reset(&self, w: &mut Window, cx: &mut Context<Self>) -> anyhow::Result<()> {
        self.main.update(cx, |tabs, w, cx| -> anyhow::Result<()> {
            let previous = Preferences::load()?;
            let defaults = Preferences::default();
            defaults.save().map_err(|e| {
                anyhow::anyhow!(msg(
                    "Check write access to gladterm/settings.json. {}",
                    &[&e]
                ))
            })?;
            if let Err(e) = tabs.keys.reset() {
                previous.save()?;
                return Err(e);
            }
            tabs.apply_preferences(defaults, w, cx);
            Ok(())
        })??;

        self.close(w, cx);
        Ok(())
    }
}
