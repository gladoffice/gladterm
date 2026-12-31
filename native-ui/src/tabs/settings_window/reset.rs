//! Confirm live window layout changes separately from resetting saved preferences.
use super::{
    super::{
        child_window,
        dialog::{Dialog, Outcome, Prompt},
        palette::Bindings,
    },
    SettingsWindow, Tabs,
};
use crate::{
    i18n::{msg, tr},
    theme::Preferences,
};
use gpui::{Context, Window};
use std::{fs, io::ErrorKind};

impl SettingsWindow {
    pub(in crate::tabs) fn ask_reset_layout(
        &mut self,
        sidebar: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let main = self.main;
        Dialog::open(
            tr("Reset this window’s layout?"),
            tr(
                "Keep one terminal and remove splits and tool panes. Other sessions will keep running and can be reopened from Sessions.",
            ),
            Prompt::Confirm {
                action: tr("Reset layout"),
                warning: None,
            },
            w,
            cx,
            move |_, _, _, cx| {
                main.update(cx, |tabs, w, cx| tabs.reset_layout(sidebar, w, cx))??;
                Ok(Outcome::Done)
            },
        );
    }

    pub(super) fn ask_reset(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.editor.composing(cx) || self.hosts.composing(cx) || !self.shortcuts.can_navigate(cx)
        {
            return;
        }
        let parent = cx.weak_entity();
        Dialog::open(
            tr("Reset all settings?"),
            tr(
                "This resets all preferences and keyboard shortcuts. Hosts, custom ACP agents, installed plugins and sessions will be kept. Plugins will be turned off.",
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
    fn finish_reset(&mut self, w: &mut Window, cx: &mut Context<Self>) -> anyhow::Result<()> {
        self.main
            .update(cx, |tabs, w, cx| tabs.reset_settings(w, cx))??;
        self.sync_keys(cx);
        // The question said that this discards all edits.
        child_window::close(self.main, w, cx);
        Ok(())
    }
}

impl Tabs {
    /// Reset all preferences and keyboard shortcuts.
    pub(in crate::tabs) fn reset_settings(
        &mut self,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<()> {
        // Keep the exact bytes. Reset must also repair a malformed file.
        let path = crate::plugin_paths::config_dir()?.join("settings.json");
        let turn = Preferences::turn(&path)?;
        let previous = match fs::read(&path) {
            Ok(bytes) => Some(bytes),
            Err(e) if e.kind() == ErrorKind::NotFound => None,
            Err(e) => {
                anyhow::bail!(
                    "{} · {e}",
                    msg("Check permissions for {}", &[&path.display()])
                )
            }
        };
        if let Some(bytes) = &previous
            && !matches!(Preferences::parse(bytes, "settings.json"), Ok((_, None)))
        {
            crate::platform::files::backup(&path, bytes)?;
        }
        let defaults = Preferences::default();
        defaults.save(&turn).map_err(|e| {
            anyhow::anyhow!(msg(
                "Check write access to gladterm/settings.json. {}",
                &[&e]
            ))
        })?;
        if let Err(e) = self.change_keys(Bindings::reset, cx) {
            // An editor can have saved something newer meanwhile.
            let written = defaults.to_json()?;
            let ours = || fs::read(&path).map(|now| now == written.as_bytes());
            match previous {
                _ if !ours()? => {}
                Some(bytes) => crate::theme::write_if(&path, &bytes, true, ours)?,
                None => fs::remove_file(&path)?,
            }
            return Err(e);
        }
        drop(turn);
        self.apply_preferences(defaults, w, cx);
        Ok(())
    }
}
