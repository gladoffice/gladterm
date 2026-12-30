//! The bundled catalog owns layout, search terms and form constraints.
//! Each value binding names a preference or a dedicated editor's data source.
use super::{Control, Page};
use serde::Deserialize;
use std::{collections::HashMap, sync::LazyLock};

pub(in crate::tabs) static CATALOG: LazyLock<Catalog> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../../settings.json")).expect("invalid settings catalog")
});

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Catalog {
    pub sidebar: Sidebar,
    pub pages: Vec<Section>,
    pub fields: HashMap<Control, Field>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sidebar {
    pub width: f32,
    pub compact_width: f32,
    pub compact_below: f32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Section {
    pub id: Page,
    pub title: String,
    pub icon: Icon,
    pub rows: Vec<Row>,
}

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "snake_case")]
pub enum Icon {
    Palette,
    Languages,
    Type,
    Bot,
    Server,
    Plug,
    Keyboard,
    Terminal,
    Search,
    Wrench,
    Shield,
    Info,
}

#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct Row {
    pub items: Vec<Control>,
    pub heading: String,
    pub top: f32,
    pub wrap: bool,
    pub spread: bool,
    pub divider: bool,
    pub preview: bool,
}

#[derive(Deserialize, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum Widget {
    Colors,
    Icons,
    Dropdown,
    Language,
    Toggle,
    Checkbox,
    Button,
    Choice,
    Stepper,
    Font,
    Glyphs,
    Acp,
    Hosts,
    Plugins,
    Shortcuts,
    Indexes,
    Permissions,
    About,
}

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "snake_case")]
pub enum AgentPart {
    Id,
    Name,
    Program,
    Args,
    Svg,
    Preview,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Field {
    pub title: String,
    pub description: String,
    #[serde(rename = "type")]
    pub widget: Widget,
    pub value: String,
    pub keywords: String,
    #[serde(default)]
    pub range: Option<[u8; 2]>,
    #[serde(default)]
    pub step: Option<u8>,
    #[serde(default)]
    pub options: Vec<String>,
    #[serde(default)]
    pub parts: Vec<String>,
    #[serde(default)]
    pub form: Vec<Vec<AgentPart>>,
}

impl Control {
    pub(in crate::tabs) fn spec(self) -> &'static Field {
        &CATALOG.fields[&self]
    }
}

impl Section {
    pub fn fields(&self) -> impl Iterator<Item = (Control, usize)> + '_ {
        self.rows
            .iter()
            .enumerate()
            .flat_map(|(i, row)| row.items.iter().map(move |&id| (id, i)))
    }
    /// The heading of a row, or the one with a line to itself above it.
    pub fn heading(&self, row: usize) -> &str {
        let above = self.rows[..=row].iter().enumerate().rev();
        above
            .take_while(|(_, r)| !r.divider)
            .find(|(i, r)| !r.heading.is_empty() && (*i == row || r.items.is_empty()))
            .map_or("", |(_, r)| &r.heading)
    }

    pub fn editor(&self) -> Option<Widget> {
        let (id, _) = self.fields().next()?;
        match id.spec().widget {
            kind @ (Widget::Acp
            | Widget::Hosts
            | Widget::Plugins
            | Widget::Shortcuts
            | Widget::Indexes) => Some(kind),
            _ => None,
        }
    }

    pub fn tab_order(&self) -> Vec<(Control, usize)> {
        use Control::*;
        let mut order = Vec::new();
        for (c, i) in self.fields() {
            match c {
                EditorTheme => order
                    .extend([EditorTheme, Target, Spectrum, Hex, ThemeActions].map(|id| (id, i))),
                Font => {
                    order.push((Face, i));
                    for (field, button) in Control::FIELDS.into_iter().zip(Control::LISTS) {
                        order.extend([(field, i), (button, i)]);
                    }
                }
                About => {}
                FileIcons => order.extend([FileIcons, IconActions].map(|id| (id, i))),
                ScreenshotFolder => {
                    order.extend([ScreenshotFolder, ScreenshotReset].map(|id| (id, i)))
                }
                NotificationSound => order.extend([NotificationSound, PlaySound].map(|id| (id, i))),
                _ => order.push((c, i)),
            }
        }
        let last = self.rows.len() - 1;
        order.extend([Reset, Cancel, Save].map(|id| (id, last)));
        order
    }
}

impl Page {
    pub(in crate::tabs) fn section(self) -> &'static Section {
        CATALOG.pages.iter().find(|p| p.id == self).unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    #[test]
    fn glyph_labels_follow_the_saved_region_order() {
        let options = &Control::Cjk.spec().options;
        let regions = crate::fonts::Cjk::ALL.map(|region| serde_json::to_value(region).unwrap());
        assert_eq!(options.len(), regions.len());
        for (label, region) in options.iter().zip(regions) {
            assert_eq!(label.to_ascii_lowercase(), region.as_str().unwrap());
        }
    }

    #[test]
    fn a_heading_covers_the_rows_up_to_the_next_divider() {
        let heading = |page: Page, control| {
            let section = page.section();
            let (_, row) = section.fields().find(|(id, _)| *id == control).unwrap();
            section.heading(row)
        };
        // These headings are the names of their controls.
        for control in [
            Control::TerminalEngine,
            Control::WheelLines,
            Control::CursorShape,
        ] {
            assert_eq!(heading(Page::Terminal, control), control.spec().title);
        }
        assert_eq!(heading(Page::Terminal, Control::ResetLayout), "Startup");
        assert_eq!(heading(Page::Appearance, Control::Blur), "Pane backgrounds");
        assert_eq!(heading(Page::Appearance, Control::Scrollbars), "");
        assert_eq!(heading(Page::About, Control::CheckNow), "");
    }

    #[test]
    fn layout_covers_every_preference_once() {
        let mut seen = HashSet::new();
        let mut keys = HashSet::new();
        for page in &CATALOG.pages {
            for (id, _) in page.fields() {
                assert!(seen.insert(id), "{id:?}");
                let field = id.spec();
                assert!(!field.description.is_empty());
                if page.editor().is_none() {
                    for key in field.value.split_whitespace() {
                        assert!(keys.insert(key), "{key}");
                    }
                } else {
                    assert_eq!(page.fields().count(), 1);
                }
            }
        }
        assert_eq!(seen.len(), CATALOG.fields.len());
        // Files has its own menus for its look, and each plugin its switch.
        keys.extend([
            "files",
            "enabled_plugins",
            "plugin_parts",
            "plugin_programs",
        ]);
        let prefs = serde_json::to_value(crate::theme::Preferences::default()).unwrap();
        assert_eq!(
            keys,
            prefs
                .as_object()
                .unwrap()
                .keys()
                .map(String::as_str)
                .collect()
        );
    }
}
