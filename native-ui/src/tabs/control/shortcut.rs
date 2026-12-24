//! `gladterm shortcut`
use super::{
    Answer, Order,
    settings::{export, import},
};
use crate::tabs::{
    Tabs,
    palette::{Bindings, Change, dashed},
    settings_window::SettingsWindow,
};
use anyhow::{Result, ensure};
use gladterm_control::{
    Action,
    commands::{
        Failure,
        shortcut::{Conflict, Conflicts, InWindow, KeyUse, Shortcut, ShortcutList},
    },
};
use gpui::{AppContext as _, Context, Window};

fn action(id: &str) -> Result<Action, Failure> {
    Action::named(id)
        .ok_or_else(|| Failure::missing(format!("No action {id:?}. See gladterm shortcut list.")))
}

fn shortcut(keys: &Bindings, action: Action) -> Shortcut {
    let spec = action.spec();
    Shortcut {
        action: action.id().into(),
        title: spec.title.into(),
        section: spec.group.into(),
        keys: keys.keys(action).to_vec(),
        default: keys.defaults(spec),
        custom: keys.is_custom(action),
    }
}

fn matches(shortcut: &Shortcut, text: &str) -> bool {
    let all = format!(
        "{} {} {} {}",
        shortcut.action,
        shortcut.title,
        shortcut.section,
        shortcut.keys.join(" ")
    )
    .to_lowercase();
    let text = text.to_lowercase();
    text.split_whitespace()
        .all(|word| all.contains(word) || all.contains(&dashed(word)))
}

impl Tabs {
    pub(super) fn shortcut_command(
        &mut self,
        request: InWindow,
        _order: &Order,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Answer> {
        match request {
            InWindow::List { text, custom } => {
                let mut list = self.shortcuts(|_| true);
                list.shortcuts.retain(|s| {
                    (!custom || s.custom) && text.as_ref().is_none_or(|text| matches(s, text))
                });
                Answer::now(list)
            }
            InWindow::Find { key } => {
                let key = self.typed_key(&key)?;
                let (action, reserved) = self.keys.usage(&key);
                Answer::now(KeyUse {
                    key,
                    action: action.map(|action| action.id().into()),
                    reserved,
                })
            }
            InWindow::Set { action, keys } => {
                let keys = self.typed_keys(&keys, "Name a key or use shortcut remove.")?;
                self.change_action(&action, Change::Set(keys), w, cx)
            }
            InWindow::Add { action, keys } => {
                let keys = self.typed_keys(&keys, "Name a key.")?;
                self.change_action(&action, Change::Add(keys), w, cx)
            }
            InWindow::Remove { action, keys } => {
                let change = if keys.is_empty() {
                    Change::Set(vec![])
                } else {
                    Change::Remove(self.typed_keys(&keys, "")?)
                };
                self.change_action(&action, change, w, cx)
            }
            InWindow::Reset { actions, all } => {
                if all != actions.is_empty() {
                    return Err(Failure::usage("Name actions or use --all.").into());
                }
                let actions = actions
                    .iter()
                    .map(|id| action(id))
                    .collect::<Result<Vec<_>, _>>()?;
                if all {
                    self.edit_keys(Bindings::reset, w, cx)?;
                } else {
                    self.edit_keys(|keys| keys.save(&actions, Change::Reset), w, cx)?;
                }
                Answer::now(self.shortcuts(|action| all || actions.contains(&action)))
            }
            InWindow::Conflicts {} => {
                let conflicts = self.keys.conflicts().into_iter();
                Answer::now(Conflicts {
                    conflicts: conflicts
                        .map(|(key, action, other)| Conflict {
                            key,
                            action: action.id().into(),
                            used_by: other.id().into(),
                        })
                        .collect(),
                    problem: self.keys.problem(),
                })
            }
            InWindow::Export { file, replace } => {
                let content = self.keys.source();
                Answer::background(async move { export(content, file, replace) }, cx)
            }
            InWindow::Import { file } => {
                let text = cx.background_spawn(async move { import(file) });
                let task = cx.spawn_in(w, async move |tabs, cx| {
                    let text = text.await?;
                    tabs.update_in(cx, |tabs, w, cx| {
                        tabs.edit_keys(|keys| keys.save_source(&text), w, cx)?;
                        let keys = tabs.keys.clone();
                        anyhow::Ok(tabs.shortcuts(|action| keys.is_custom(action)))
                    })?
                });
                Answer::later(task, cx)
            }
        }
    }

    fn typed_key(&self, key: &str) -> Result<String, Failure> {
        self.keys
            .normal(key)
            .map_err(|e| Failure::usage(e.to_string()))
    }

    fn typed_keys(&self, keys: &[String], none: &str) -> Result<Vec<String>, Failure> {
        if keys.is_empty() {
            return Err(Failure::usage(none));
        }
        keys.iter().map(|key| self.typed_key(key)).collect()
    }

    fn change_action(
        &mut self,
        id: &str,
        change: Change,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Answer> {
        let action = action(id)?;
        self.edit_keys(|keys| keys.save(&[action], change), w, cx)?;
        Answer::now(shortcut(&self.keys, action))
    }

    fn shortcuts(&self, wanted: impl Fn(Action) -> bool) -> ShortcutList {
        let actions = Action::ALL.iter().map(|spec| spec.action);
        ShortcutList {
            shortcuts: actions
                .filter(|action| wanted(*action))
                .map(|action| shortcut(&self.keys, action))
                .collect(),
        }
    }

    fn edit_keys(
        &mut self,
        change: impl FnOnce(&mut Bindings) -> Result<()>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        let editing = SettingsWindow::find(cx)
            .and_then(|s| s.read(cx).ok())
            .is_some_and(|s| s.source_open(crate::tabs::settings_window::Page::Keys));
        ensure!(
            !editing,
            "Settings shows keys.json in its editor. Save or cancel it there first."
        );
        self.change_keys(change, cx)?;
        self.share_keys(w, cx);
        Ok(())
    }
}
