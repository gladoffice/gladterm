//! Settings by name, for commands and events.
use super::*;
use crate::tabs::Tabs;
use anyhow::Result;
use gpui::TextSystem;
use serde_json::{Map, Value};

/// Settings by their names in settings.json.
pub(in crate::tabs) fn values(options: &Preferences) -> Map<String, Value> {
    match serde_json::to_value(options) {
        Ok(Value::Object(map)) => map,
        _ => unreachable!("preferences are an object"),
    }
}

pub(in crate::tabs) fn changed(old: &Preferences, new: &Preferences) -> Vec<String> {
    let old = values(old);
    let new = values(new).into_iter();
    new.filter(|(key, value)| old.get(key) != Some(value))
        .map(|(key, _)| key)
        .collect()
}

impl Tabs {
    /// Change settings by their names in settings.json. `fonts` also requires
    /// installed fonts, like the font fields. The file editor does not.
    /// `agent` tells who asks.
    pub(in crate::tabs) fn set_preferences(
        &mut self,
        changes: Map<String, Value>,
        fonts: bool,
        agent: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<[Preferences; 2]> {
        let families = cx.text_system().clone();
        self.change_saved(w, cx, |saved: &mut Saved| {
            let old = saved.options.clone();
            let mut all = values(&old);
            let names: Vec<_> = changes.keys().cloned().collect();
            all.extend(changes);
            let mut new: Preferences = serde_json::from_value(all.into())?;
            new.paint = old.paint;
            new.kept = old.kept.clone();
            names.iter().for_each(|name| new.choose(name, agent));
            source::select_themes(&mut new, &old, &saved.library)?;
            if new.file_icons != old.file_icons {
                saved.icons.get(&new.file_icons)?;
            }
            if fonts {
                check_fonts(&old, &new, &families)?;
            }
            saved.options = new.clone();
            Ok([old, new])
        })
    }
}

fn check_fonts(old: &Preferences, new: &Preferences, text: &TextSystem) -> Result<()> {
    let mut families = None;
    let (mut old, mut new) = (old.clone(), new.clone());
    for face in Face::ALL {
        let before = face.fields(&mut old);
        for (i, (before, name)) in before.into_iter().zip(face.fields(&mut new)).enumerate() {
            if before != name {
                let families = families.get_or_insert_with(|| text.all_font_names());
                check_family(face, i, name, families, text)
                    .map_err(|e| anyhow::anyhow!("{name:?}: {e}"))?;
            }
        }
    }
    Ok(())
}

impl SettingsWindow {
    /// Whether the file editor shows the file of this page.
    pub(in crate::tabs) fn source_open(&self, page: Page) -> bool {
        let name = |page: Page| super::source::source_name(page, self.editor.kind);
        self.editor.source.is_some() && name(self.page) == name(page)
    }
}
