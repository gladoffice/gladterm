//! Change what Settings saved without its window, for commands. An open
//! Settings window takes over the change and keeps its other unsaved edits.
use super::*;
use crate::tabs::Tabs;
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
) -> Result<()> {
    icons.write()?;
    library.save(options)?;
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

fn values(options: &Preferences) -> Map<String, Value> {
    match serde_json::to_value(options) {
        Ok(Value::Object(map)) => map,
        _ => unreachable!("preferences are a JSON object"),
    }
}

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
    let mut all = values(options);
    all.extend(changes.clone());
    *options = serde_json::from_value(Value::Object(all)).unwrap();
    options.paint = paint;
}

/// The change of a command, for an open Settings window.
struct Change {
    settings: Map<String, Value>,
    /// Themes, their files or the color mode changed.
    look: bool,
}

impl Editor {
    fn looks_edited(&self, cx: &App) -> bool {
        let mut parts = self.options.raw();
        let color = *self.layer.slot(&mut parts, self.selected).1;
        self.dialog.is_some()
            || self.spectrum.is_some()
            || self.library.changed()
            || self.icon_library.changed()
            || Layer::ALL.into_iter().any(|l| self.modified(l))
            || self.hex.read(cx).text().trim() != String::from(color)
            || self.opened.as_ref().is_ok_and(|opened| {
                let edits = difference(opened, &self.options);
                LOOK.iter().any(|key| edits.contains_key(*key))
            })
    }

    /// Whether an unsaved edit concerns the same settings.
    fn conflicts(&self, change: &Change, cx: &App) -> bool {
        let edits = match &self.opened {
            Ok(opened) => difference(opened, &self.options),
            Err(_) => Map::new(),
        };
        self.composing(cx)
            || self.source.as_ref().is_some_and(|source| source.is_draft())
            || change.look && self.looks_edited(cx)
            || change
                .settings
                .iter()
                .any(|(key, value)| edits.get(key).is_some_and(|edit| edit != value))
    }

    fn adopt(&mut self, change: &Change, saved: Saved, cx: &mut Context<SettingsWindow>) {
        let face = self.face.unwrap_or(Face::Terminal);
        let fonts = face.fields(&mut self.options).map(|name| name.clone());
        merge(&mut self.options, &change.settings);
        if let Ok(opened) = &mut self.opened {
            merge(opened, &change.settings);
        }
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
        let before = Preferences::load()?;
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
        if !change.look && change.settings.is_empty() {
            return Ok(result);
        }
        let open = cx
            .windows()
            .into_iter()
            .find_map(|h| h.downcast::<SettingsWindow>());
        if let Some(open) = open
            && open.read(cx).is_ok_and(|s| s.editor.conflicts(&change, cx))
        {
            return Err(Failure::new(
                Code::Denied,
                "The open Settings window has an unsaved change of the same settings. Save or cancel it, then try again.",
            )
            .into());
        }
        store(&saved.options, &mut saved.library, &mut saved.icons)?;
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
}
