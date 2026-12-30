//! `gladterm icons`
use super::{
    Answer, Order,
    settings::found,
    theme::{choose, confirm, export_target, own},
};
use crate::{
    tabs::{Tabs, preferences::Saved},
    theme::{
        Preferences, exchange,
        file_icons::{DEFAULT, Library, Set},
    },
};
use anyhow::Result;
use gladterm_control::commands::{
    Failure, Nothing,
    icons::{IconInfo, IconList, InWindow},
    theme::{Exported, Source},
};
use gpui::{AppContext, Context, Window};
use std::path::Path;

fn list(library: &Library, active: &str) -> Vec<IconInfo> {
    let mut themes: Vec<_> = library
        .list()
        .map(|(id, name)| IconInfo {
            name: name.to_owned(),
            source: if id.starts_with("user:") {
                Source::User
            } else {
                Source::Builtin
            },
            active: id == active,
            theme: id,
        })
        .collect();
    if themes.iter().all(|theme| !theme.active) {
        themes.push(IconInfo {
            theme: active.to_owned(),
            name: active.strip_prefix("user:").unwrap_or(active).to_owned(),
            source: Source::Missing,
            active: true,
        });
    }
    themes
}

fn find(library: &Library, theme: &str) -> Result<String, Failure> {
    let by_name = || library.list().find(|(_, name)| *name == theme);
    library
        .list()
        .find(|(id, _)| id == theme)
        .or_else(by_name)
        .map(|(id, _)| id)
        .ok_or_else(|| Failure::missing(format!("No icon theme {theme:?}. See icons list.")))
}

/// The theme in use after a change.
fn state(saved: &Saved, id: &str) -> IconInfo {
    let mut themes = list(&saved.icons, &saved.options.file_icons).into_iter();
    themes.find(|theme| theme.theme == id).unwrap()
}

impl Tabs {
    pub(super) fn icons_command(
        &mut self,
        request: InWindow,
        _order: &Order,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Answer> {
        let active = &cx.global::<Preferences>().file_icons;
        match request {
            InWindow::List {} => {
                let active = active.clone();
                Answer::background(
                    async move {
                        Ok(IconList {
                            themes: list(&Library::load()?, &active),
                        })
                    },
                    cx,
                )
            }
            InWindow::Use { theme } => Answer::now(self.change_saved(w, cx, |saved| {
                let id = find(&saved.icons, &theme)?;
                // Keep the current icons if the file cannot be read.
                saved.icons.get(&id)?;
                saved.options.file_icons.clone_from(&id);
                Ok(state(saved, &id))
            })?),
            InWindow::Rename { theme, name } => Answer::now(self.change_saved(w, cx, |saved| {
                let old = own(&find(&saved.icons, &theme)?)?;
                let id = saved.icons.rename(&old, &name)?;
                if saved.options.file_icons == old {
                    saved.options.file_icons.clone_from(&id);
                }
                Ok(state(saved, &id))
            })?),
            InWindow::Delete { theme, yes } => {
                self.change_saved(w, cx, |saved| {
                    let id = own(&find(&saved.icons, &theme)?)?;
                    confirm(yes, &theme)?;
                    saved.icons.remove(&id);
                    if saved.options.file_icons == id {
                        saved.options.file_icons = DEFAULT.into();
                    }
                    Ok(())
                })?;
                Answer::now(Nothing)
            }
            InWindow::Import { file, theme, name } => {
                let read = cx.background_spawn(async move {
                    found(&file.0)?;
                    exchange::read_icons(Path::new(&file.0)).map_err(|e| anyhow::anyhow!("{e:#}"))
                });
                let work = cx.spawn_in(w, async move |tabs, cx| {
                    let set = choose(read.await?, theme.as_deref(), |set: &Set| &set.name)?;
                    tabs.update_in(cx, |tabs, w, cx| {
                        tabs.change_saved(w, cx, |saved| {
                            let id = saved.icons.import(&set, name)?;
                            saved.options.file_icons.clone_from(&id);
                            Ok(state(saved, &id))
                        })
                    })?
                });
                Answer::later(work, cx)
            }
            InWindow::Export {
                file,
                theme,
                replace,
            } => {
                let active = active.clone();
                Answer::background(
                    async move {
                        let library = Library::load()?;
                        let id = theme.map_or(Ok(active), |theme| find(&library, &theme))?;
                        let path = Path::new(&file.0);
                        export_target(path, replace)?;
                        let bytes = exchange::export_icons(&library.get(&id)?, path)?;
                        crate::theme::write(path, &bytes, replace)?;
                        Ok(Exported { file: file.0 })
                    },
                    cx,
                )
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn themes_have_an_id_and_a_name_and_a_missing_one_stays_visible() {
        let library = Library::default();
        assert_eq!(find(&library, "seti").unwrap(), "seti");
        let name = library.list().next().unwrap().1.to_owned();
        assert_eq!(find(&library, &name).unwrap(), DEFAULT);
        assert!(find(&library, "nothing").is_err());
        let themes = list(&library, "user:Gone");
        let last = themes.last().unwrap();
        assert_eq!((last.name.as_str(), last.source), ("Gone", Source::Missing));
        assert_eq!(themes.iter().filter(|theme| theme.active).count(), 1);
    }
}
