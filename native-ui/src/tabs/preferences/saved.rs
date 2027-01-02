//! Change what Settings saved without its window, for commands. An open
//! Settings window takes over the change and keeps its other unsaved edits.
use super::{outside::values, *};
use crate::{tabs::Tabs, theme::Loaded};
use anyhow::Result;
use gladterm_control::commands::{Code, Failure};
use serde_json::{Map, Value};

/// Everything that one Save in Settings writes.
pub(in crate::tabs) struct Saved {
    pub options: Preferences,
    pub library: Library,
    pub icons: IconLibrary,
}

/// Write new themes, then the settings that name them, then delete old themes.
pub(super) fn store(
    options: &Preferences,
    library: &mut Library,
    icons: &mut IconLibrary,
    turn: &Turn,
) -> Result<()> {
    icons.write()?;
    library.save(options, turn)?;
    icons.retire()
}

/// The settings that belong to the themes. Their edits depend on each other.
const LOOK: [&str; 5] = [
    "appearance",
    "color_scheme",
    "terminal_theme",
    "editor_theme",
    "file_icons",
];

/// The settings that differ, with their new values.
fn difference(old: &Preferences, new: &Preferences) -> Map<String, Value> {
    let old = values(old);
    let mut new = values(new);
    new.retain(|key, value| old.get(key) != Some(value));
    new
}

/// Set these values. The colors stay as they are.
fn merge(options: &mut Preferences, changes: &Map<String, Value>) {
    let paint = options.paint;
    let kept = std::mem::take(&mut options.kept);
    let mut all = values(options);
    all.extend(changes.clone());
    *options = serde_json::from_value(Value::Object(all)).unwrap();
    options.paint = paint;
    options.kept = kept;
}

/// The change of a command, for an open Settings window.
struct Change {
    settings: Map<String, Value>,
    /// Themes, their files or the color mode changed.
    look: bool,
}

impl Editor {
    /// The settings that the form would change.
    fn edits(&self) -> Map<String, Value> {
        difference(&self.opened, &self.options)
    }

    fn themes_edited(&self, cx: &App) -> bool {
        let mut parts = self.options.raw();
        let color = *self.layer.slot(&mut parts, self.selected).1;
        self.library.changed()
            || self.icon_library.changed()
            || Layer::ALL.into_iter().any(|l| self.modified(l))
            || Color::try_from(self.hex.read(cx).text().trim().to_owned()) != Ok(color)
    }

    /// A font name that is not complete is not an option yet.
    fn fonts_edited(&self, cx: &App) -> bool {
        let mut options = self.options.clone();
        let names = self.face.unwrap_or(Face::Terminal).fields(&mut options);
        let mut fields = self.font.iter().zip(names);
        fields.any(|(field, name)| field.read(cx).text().trim() != name.as_str())
    }

    /// Whether anything here differs from what is saved. Closing Settings, the
    /// end of the program and a logout all ask this.
    pub(in crate::tabs) fn edited(&self, cx: &App) -> bool {
        self.composing(cx)
            || self.source.as_ref().is_some_and(|source| source.edited(cx))
            || self.themes_edited(cx)
            || self.fonts_edited(cx)
            || self.opened.kept != self.options.kept
            || !self.edits().is_empty()
            || self.agents.as_ref().is_some_and(|form| form.edited(cx))
            || self.dialog.as_ref().is_some_and(|dialog| dialog.edited(cx))
    }

    /// What the form holds, to notice another edit.
    pub(in crate::tabs) fn contents(&self, cx: &App) -> String {
        let agent = self.agents.iter().flat_map(|form| &form.fields);
        let dialog = self.dialog.iter().map(|dialog| &dialog.input);
        let fields = self
            .font
            .iter()
            .chain([&self.hex])
            .chain(agent)
            .chain(dialog);
        let texts: Vec<_> = fields.map(|f| f.read(cx).text()).collect();
        let source = self.source.as_ref().map(|s| s.field.read(cx).file());
        let options = serde_json::to_string(&self.options).unwrap();
        format!("{options}{texts:?}{:?}", source.map(ToString::to_string))
    }

    /// Whether an unsaved edit concerns the same settings.
    fn conflicts(&self, change: &Change, cx: &App) -> bool {
        let edits = self.edits();
        // An open list of themes or colors refers to the themes as they are.
        let look = || {
            self.dialog.is_some()
                || self.spectrum.is_some()
                || self.themes_edited(cx)
                || LOOK.iter().any(|key| edits.contains_key(*key))
        };
        self.composing(cx)
            || self.source.as_ref().is_some_and(|source| source.draft)
            || change.look && look()
            || change
                .settings
                .iter()
                .any(|(key, value)| edits.get(key).is_some_and(|edit| edit != value))
    }

    fn adopt(&mut self, change: &Change, saved: Saved, cx: &mut Context<SettingsWindow>) {
        let face = self.face.unwrap_or(Face::Terminal);
        let fonts = face.fields(&mut self.options).map(|name| name.clone());
        self.reloaded
            .retain(|key| !change.settings.contains_key(key));
        merge(&mut self.options, &change.settings);
        merge(&mut self.opened, &change.settings);
        if change.look {
            self.options.paint = saved.options.paint;
            self.library = saved.library;
            self.icon_library = saved.icons;
            self.select_icons(self.options.file_icons.clone());
            self.refresh_hex(cx);
        }
        let names = face.fields(&mut self.options).map(|name| name.clone());
        for (i, name) in names.into_iter().enumerate() {
            if name != fonts[i] {
                self.font[i].update(cx, |f, cx| f.set_text(name.to_string(), cx));
            }
        }
    }
}

impl Tabs {
    /// Change saved settings and themes and apply them to every window, like
    /// Save in Settings. Nothing is written if `change` fails or if an open
    /// Settings window has an unsaved edit of the same settings.
    pub(in crate::tabs) fn change_saved<T>(
        &mut self,
        w: &mut Window,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut Saved) -> Result<T>,
    ) -> Result<T> {
        // Another program can have changed the file just before. An open Settings
        // window must learn that apart from this change. If the file is unusable,
        // reading it below says so.
        let _ = self.reload_preferences(Preferences::read(), w, cx);
        let turn = Preferences::turn(&Preferences::path()?)?;
        let before = Preferences::saved_or(|| cx.global::<Preferences>().clone())?;
        let mut saved = Saved {
            options: before.clone(),
            library: Library::load()?,
            icons: IconLibrary::load()?,
        };
        let result = change(&mut saved)?;
        saved.options.validate()?;
        let settings = difference(&before, &saved.options);
        let change = Change {
            look: before.paint != saved.options.paint
                || saved.library.changed()
                || saved.icons.changed()
                || LOOK.iter().any(|key| settings.contains_key(*key)),
            settings,
        };
        if !change.look && change.settings.is_empty() && before.kept == saved.options.kept {
            return Ok(result);
        }
        let open = SettingsWindow::find(cx);
        if let Some(open) = open
            && open.read(cx).is_ok_and(|s| s.editor.conflicts(&change, cx))
        {
            return Err(Failure::new(
                Code::Denied,
                "The open Settings window has an unsaved change of the same settings. Save or cancel it, then try again.",
            )
            .into());
        }
        store(&saved.options, &mut saved.library, &mut saved.icons, &turn)?;
        drop(turn);
        self.apply_preferences(saved.options.clone(), w, cx);
        if let Some(open) = open {
            // It can only fail if the window closed. Then it needs no update.
            let _ = open.update(cx, |s, _, cx| {
                s.editor.adopt(&change, saved, cx);
                cx.notify();
            });
        }
        Ok(result)
    }

    /// Apply settings.json and the themes in use after another program changed
    /// them. The values in use stay if the file or a new theme is unusable. The
    /// next save reads the file again, so it never overwrites it unnoticed.
    pub(in crate::tabs) fn reload_preferences(
        &mut self,
        read: Result<Option<Loaded>>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        // An editor can remove the file just before it writes the new one.
        let Some((mut options, problem, error)) = read? else {
            return Ok(());
        };
        let current = cx.global::<Preferences>().clone();
        options.check_new(&current, error)?;
        let problem = keep_colors(&current, &mut options, problem)?;
        if options.file_icons != current.file_icons {
            crate::theme::file_icons::Set::load(&options.file_icons)?;
        }
        if options.kept != current.kept || current.temporary {
            let in_use = cx.global_mut::<Preferences>();
            in_use.kept = options.kept.clone();
            in_use.temporary = false;
        }
        let settings = difference(&current, &options);
        let change = Change {
            look: current.paint != options.paint
                || LOOK.iter().any(|key| settings.contains_key(*key)),
            settings,
        };
        if change.look || !change.settings.is_empty() {
            self.apply_preferences(options.clone(), w, cx);
            if let Some(open) = SettingsWindow::find(cx) {
                let themes = Library::load().and_then(|lib| Ok((lib, IconLibrary::load()?)));
                let _ = open.update(cx, |s, _, cx| {
                    match themes {
                        Ok((library, icons)) if !s.editor.conflicts(&change, cx) => {
                            let saved = Saved {
                                options,
                                library,
                                icons,
                            };
                            s.editor.adopt(&change, saved, cx);
                        }
                        // Its unsaved edits stay. Save refuses to overwrite the file.
                        _ if !change.settings.is_empty() => {
                            s.editor.reloaded.extend(change.settings.keys().cloned());
                            s.editor.error = Some(source::changed("settings.json"));
                        }
                        // Only colors changed. The last save of them counts.
                        _ => {}
                    }
                    cx.notify();
                });
            }
        }
        problem.map_or(Ok(()), |text| Err(anyhow::Error::msg(text)))
    }
}

/// The colors in use stay while a theme file is missing or broken. Refuse a
/// file that chooses such a theme. Returns the problem if it is a new one.
fn keep_colors(
    current: &Preferences,
    options: &mut Preferences,
    problem: Option<String>,
) -> Result<Option<String>> {
    let Some(problem) = problem else {
        return Ok(None);
    };
    anyhow::ensure!(
        Layer::ALL
            .into_iter()
            .all(|l| current.id(l) == options.id(l)),
        problem
    );
    let new = options.paint != current.paint;
    options.paint = current.paint;
    Ok(new.then_some(problem))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_leaves_other_settings_and_the_colors_alone() {
        let before = Preferences::default();
        let mut after = before.clone();
        after.appearance = Appearance::Light;
        after.color_scheme = "sky".into();
        let changes = difference(&before, &after);
        assert_eq!(changes.len(), 2);
        assert!(changes.keys().all(|key| LOOK.contains(&key.as_str())));

        let mut draft = before.clone();
        draft.wheel_lines = 7;
        draft.paint[0].ui.as_mut().unwrap().accent = Color(1);
        let paint = draft.paint;
        merge(&mut draft, &changes);
        assert_eq!(draft.wheel_lines, 7);
        assert_eq!(draft.color_scheme, "sky");
        assert!(draft.is_light() && draft.paint == paint);
        assert!(difference(&draft, &draft).is_empty());
        for key in LOOK {
            assert!(values(&before).contains_key(key), "{key}");
        }
    }

    #[test]
    fn a_setting_changed_back_is_no_difference() {
        let saved = Preferences::default();
        let mut form = saved.clone();
        form.wheel_lines += 1;
        form.choose("wheel_lines", false);
        assert_eq!(
            difference(&saved, &form).keys().collect::<Vec<_>>(),
            ["wheel_lines"]
        );
        form.wheel_lines = saved.wheel_lines;
        assert!(difference(&saved, &form).is_empty() && form.kept == saved.kept);
    }

    #[test]
    fn a_broken_theme_keeps_the_colors_in_use() {
        let mut current = Preferences::default();
        current.set_id(Layer::Ui, "user:Mine".into());
        let mut options = current.clone();
        let problem = Some("Mine is broken".to_owned());
        // It was already missing at startup.
        let kept = keep_colors(&current, &mut options, problem.clone()).unwrap();
        assert_eq!(kept, None);
        // It broke while in use.
        current.paint[0].ui.as_mut().unwrap().accent = Color(1);
        options.wheel_lines = 7;
        let kept = keep_colors(&current, &mut options, problem.clone()).unwrap();
        assert_eq!(kept, problem);
        assert!(options.paint == current.paint && options.wheel_lines == 7);
        // The edit chose it.
        options.set_id(Layer::Terminal, "user:Other".into());
        assert!(keep_colors(&current, &mut options, problem).is_err());
        assert_eq!(keep_colors(&current, &mut options, None).unwrap(), None);
    }
}
