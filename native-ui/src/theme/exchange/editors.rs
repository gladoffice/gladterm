//! Themes of code editors.
use super::{
    package::{Package, vsix},
    palette::{Frame, Half, Rules, Slot, Slots, code, color, window},
    plist,
};
use crate::theme::{Color, library::Parts};
use anyhow::Result;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

const BLACK: Color = Color(0);
const WHITE: Color = Color(0xffffff);
const NAMES: [&str; 8] = [
    "Black", "Red", "Green", "Yellow", "Blue", "Magenta", "Cyan", "White",
];
// What VS Code draws when a theme sets no terminal colors.
const VSCODE_DARK: [u32; 16] = [
    0x000000, 0xcd3131, 0x0dbc79, 0xe5e510, 0x2472c8, 0xbc3fbc, 0x11a8cd, 0xe5e5e5, 0x666666,
    0xf14c4c, 0x23d18b, 0xf5f543, 0x3b8eea, 0xd670d6, 0x29b8db, 0xe5e5e5,
];
const VSCODE_LIGHT: [u32; 16] = [
    0x000000, 0xcd3131, 0x107c10, 0x949800, 0x0451a5, 0xbc05bc, 0x0598bc, 0x555555, 0x666666,
    0xcd3131, 0x14ce14, 0xb5ba00, 0x0451a5, 0xbc05bc, 0x0598bc, 0xa5a5a5,
];

/// Read a theme and the themes it includes. Later rules win.
fn vscode_merge(
    package: Option<&Package>,
    base: &str,
    theme: &Value,
    depth: u8,
    colors: &mut Map<String, Value>,
    tokens: &mut Vec<(String, String)>,
) -> Result<()> {
    if let (Some(package), Some(file), 0..5) = (package, theme["include"].as_str(), depth) {
        let (base, theme) = package.json(base, file)?;
        vscode_merge(Some(package), &base, &theme, depth + 1, colors, tokens)?;
    }
    for (key, value) in theme["colors"].as_object().into_iter().flatten() {
        colors.insert(key.clone(), value.clone());
    }
    for rule in theme["tokenColors"].as_array().into_iter().flatten() {
        let Some(color) = rule["settings"]["foreground"].as_str() else {
            continue;
        };
        let scopes = match &rule["scope"] {
            Value::String(scope) => scope.clone(),
            Value::Array(list) => {
                let list: Vec<_> = list.iter().filter_map(Value::as_str).collect();
                list.join(",")
            }
            _ => continue,
        };
        tokens.push((scopes, color.to_owned()));
    }
    if let (Some(package), Some(file)) = (package, theme["tokenColors"].as_str()) {
        let (_, bytes) = package.read(base, file)?;
        let text = String::from_utf8(bytes)?;
        let document = plist::parse(&text)?;
        tokens.extend(textmate_rules(plist::root(&document)?));
    }
    Ok(())
}

/// `light` is the mode the extension declares, if there is one.
pub fn vscode(
    package: Option<&Package>,
    base: &str,
    theme: &Value,
    name: &str,
    light: Option<bool>,
) -> Result<Half> {
    let (mut colors, mut tokens) = (Map::new(), Vec::new());
    vscode_merge(package, base, theme, 0, &mut colors, &mut tokens)?;
    let over = |key: &str, under| color(colors.get(key)?.as_str()?, under);
    let light = match theme["type"].as_str() {
        Some(kind) => matches!(kind, "light" | "hcLight"),
        None => {
            light.unwrap_or_else(|| over("editor.background", BLACK).is_some_and(Color::is_light))
        }
    };
    let (default_bg, default_fg, ansi) = if light {
        (WHITE, Color(0x3b3b3b), VSCODE_LIGHT)
    } else {
        (Color(0x1e1e1e), Color(0xcccccc), VSCODE_DARK)
    };
    let background = over("editor.background", default_bg).unwrap_or(default_bg);
    let get = |key: &str| over(key, background);
    let mut rules = Rules::default();
    for (scopes, value) in &tokens {
        if let Some(color) = color(value, background) {
            rules.add(scopes, color);
        }
    }
    let foreground = get("editor.foreground")
        .or(get("foreground"))
        .unwrap_or(default_fg);
    let frame = Frame {
        cursor: get("editorCursor.foreground"),
        selection: get("editor.selectionBackground"),
        selected_text: get("editor.selectionForeground"),
        line_number: get("editorLineNumber.foreground"),
        active_line_number: get("editorLineNumber.activeForeground"),
        current_line: get("editor.lineHighlightBackground"),
    };
    let terminal = Slots(|slot, under| {
        let key = match slot {
            Slot::Background => {
                let own = over("terminal.background", background);
                return own.or(get("panel.background")).or(Some(background));
            }
            Slot::Foreground => return get("terminal.foreground").or(Some(foreground)),
            Slot::Cursor => "terminalCursor.foreground".to_owned(),
            Slot::CursorText => "terminalCursor.background".to_owned(),
            Slot::Selection => {
                let own = over("terminal.selectionBackground", under);
                return own.or(over("editor.selectionBackground", under));
            }
            Slot::SelectedText => "terminal.selectionForeground".to_owned(),
            Slot::Ansi(i) => {
                return over(&ansi_key(i), under).or(Some(Color(ansi[i])));
            }
        };
        over(&key, under)
    })
    .terminal();
    // Themes without an accent use the blue of VS Code.
    let accent = |key: &str| get(key).or((key == "button.background").then_some(Color(ansi[4])));
    let ui = window(
        background,
        get("foreground").unwrap_or(foreground),
        accent,
        [
            &["textLink.foreground", "focusBorder", "button.background"],
            &[
                "menu.background",
                "dropdown.background",
                "titleBar.activeBackground",
            ],
            &["tab.inactiveBackground", "editorGroupHeader.tabsBackground"],
            &["sideBar.background", "activityBar.background"],
            &[
                "list.inactiveSelectionBackground",
                "editorWidget.background",
            ],
            &["sideBar.background", "panel.background"],
            &["input.background"],
        ],
    );
    // An export of only the terminal colors says nothing about the rest.
    let only_terminal = !colors.is_empty()
        && tokens.is_empty()
        && colors.keys().all(|key| key.starts_with("terminal"));
    let code = || code(background, foreground, frame, |role| rules.ink(role));
    Ok(Half::new(
        name,
        Parts {
            ui: (!only_terminal).then_some(ui),
            terminal,
            editor: (!only_terminal).then(code),
        },
    ))
}

fn ansi_key(i: usize) -> String {
    let bright = if i > 7 { "Bright" } else { "" };
    format!("terminal.ansi{bright}{}", NAMES[i % 8])
}

pub fn vscode_themes(package: &Package) -> Result<Vec<Half>> {
    let read = |name: &str, path: &str, style: &str| {
        if path.to_lowercase().ends_with(".tmtheme") {
            let (_, bytes) = package.read("", path)?;
            return textmate(&String::from_utf8(bytes)?, name);
        }
        let (base, theme) = package.json("", path)?;
        let light = matches!(style, "vs" | "hc-light");
        Ok(vec![vscode(
            Some(package),
            &base,
            &theme,
            name,
            Some(light),
        )?])
    };
    let mut halves = Vec::new();
    let mut error = None;
    for (name, path, style) in package.themes("themes")? {
        // One damaged theme does not hide the others.
        match read(&name, &path, &style) {
            Ok(found) => halves.extend(found),
            Err(e) => {
                error.get_or_insert(e);
            }
        }
    }
    match error {
        Some(error) if halves.is_empty() => Err(error),
        _ => Ok(halves),
    }
}

fn vscode_theme(name: &str, light: bool, parts: &Parts) -> Value {
    let mut colors = Map::new();
    let mut set = |key: &str, color: Color| {
        colors.insert(key.into(), String::from(color).into());
    };
    let mut tokens = Vec::new();
    if let Some(t) = parts.terminal {
        for (key, color) in [
            ("terminal.background", t.background),
            ("terminal.foreground", t.foreground),
            ("terminalCursor.foreground", t.cursor),
            ("terminalCursor.background", t.cursor_text),
            ("terminal.selectionBackground", t.selection),
            ("terminal.selectionForeground", t.selected_text),
        ] {
            set(key, color);
        }
        for (i, color) in t.ansi.into_iter().enumerate() {
            set(&ansi_key(i), color);
        }
    }
    if let Some(t) = parts.editor {
        for (key, color) in [
            ("editor.background", t.background),
            ("editor.foreground", t.foreground),
            ("editorCursor.foreground", t.cursor),
            ("editor.selectionBackground", t.selection),
            ("editor.selectionForeground", t.selected_text),
            ("editorLineNumber.foreground", t.line_number),
            ("editorLineNumber.activeForeground", t.active_line_number),
            ("editor.lineHighlightBackground", t.current_line),
        ] {
            set(key, color);
        }
        let s = t.syntax;
        for (scopes, color) in [
            (&["keyword", "storage"][..], s.keyword),
            (&["entity.name.function", "support.function"], s.function),
            (
                &[
                    "entity.name.type",
                    "entity.name.class",
                    "support.type",
                    "support.class",
                ],
                s.r#type,
            ),
            (&["string"], s.string),
            (&["constant"], s.number),
            (&["comment"], s.comment),
            (
                &[
                    "variable.other.property",
                    "variable.other.member",
                    "support.type.property-name",
                ],
                s.property,
            ),
        ] {
            let color = String::from(color);
            tokens.push(json!({ "scope": scopes, "settings": { "foreground": color } }));
        }
    }
    json!({
        "name": name, "type": if light { "light" } else { "dark" },
        "colors": colors, "tokenColors": tokens,
    })
}

/// `modes` holds the dark palette, then the light one.
pub fn write_vscode(name: &str, modes: &[Parts; 2]) -> Result<Vec<u8>> {
    let mut files = BTreeMap::new();
    let mut themes = Vec::new();
    for (light, parts) in [false, true].into_iter().zip(modes) {
        let mode = if light { "Light" } else { "Dark" };
        let label = format!("{name} {mode}");
        let path = format!("{}-color-theme.json", mode.to_lowercase());
        themes.push(json!({
            "label": label, "path": format!("./{path}"),
            "uiTheme": if light { "vs" } else { "vs-dark" },
        }));
        let theme = vscode_theme(&label, light, parts);
        files.insert(path, serde_json::to_string_pretty(&theme)?);
    }
    vsix(name, "colors", json!({ "themes": themes }), &files)
}

pub fn zed(file: &Value) -> Vec<Half> {
    let read = |theme: &Value| {
        let style = &theme["style"];
        let light = theme["appearance"] == "light";
        let base = if light { WHITE } else { BLACK };
        let over = |key: &str, under| color(style[key].as_str()?, under);
        let editor = over("editor.background", base).or(over("background", base));
        let terminal_background = over("terminal.background", editor.unwrap_or(base));
        let background = editor.or(terminal_background)?;
        let get = |key: &str| over(key, background);
        let text = get("text").unwrap_or(if light { BLACK } else { WHITE });
        let foreground = get("editor.foreground").unwrap_or(text);
        let player = |key: &str| color(style["players"][0][key].as_str()?, background);
        let frame = Frame {
            cursor: player("cursor"),
            selection: player("selection"),
            selected_text: None,
            line_number: get("editor.line_number"),
            active_line_number: get("editor.active_line_number"),
            current_line: get("editor.active_line.background"),
        };
        let terminal = Slots(|slot, under| match slot {
            Slot::Background => terminal_background.or(editor),
            Slot::Foreground => get("terminal.foreground").or(Some(foreground)),
            Slot::Cursor => player("cursor"),
            Slot::Selection => player("selection"),
            Slot::CursorText | Slot::SelectedText => None,
            Slot::Ansi(i) => over(&zed_ansi(i), under),
        })
        .terminal();
        let ui = window(
            background,
            text,
            get,
            [
                &["text.accent", "border.focused", "icon.accent"],
                &["elevated_surface.background", "title_bar.background"],
                &["tab.inactive_background", "tab_bar.background"],
                &["panel.background", "status_bar.background"],
                &["element.background", "surface.background"],
                &["surface.background", "panel.background"],
                &["editor.background"],
            ],
        );
        let ink = |role: &str| color(style["syntax"][role]["color"].as_str()?, background);
        let parts = Parts {
            ui: editor.map(|_| ui),
            terminal,
            editor: editor.map(|bg| code(bg, foreground, frame, ink)),
        };
        if parts == Parts::default() {
            return None;
        }
        Some(Half::new(theme["name"].as_str().unwrap_or("Theme"), parts))
    };
    let themes = file["themes"].as_array();
    themes.into_iter().flatten().filter_map(read).collect()
}

fn zed_ansi(i: usize) -> String {
    let bright = if i > 7 { "bright_" } else { "" };
    format!("terminal.ansi.{bright}{}", NAMES[i % 8].to_lowercase())
}

pub fn write_zed(name: &str, modes: &[Parts; 2]) -> Result<Vec<u8>> {
    let themes = [false, true].into_iter().zip(modes).map(|(light, parts)| {
        let mut style = Map::new();
        let mut set = |key: &str, color: Color| {
            style.insert(key.into(), String::from(color).into());
        };
        let mut cursor = None;
        if let Some(t) = parts.terminal {
            set("terminal.background", t.background);
            set("terminal.foreground", t.foreground);
            for (i, color) in t.ansi.into_iter().enumerate() {
                set(&zed_ansi(i), color);
            }
            cursor = Some((t.cursor, t.selection));
        }
        if let Some(t) = parts.editor {
            for (key, color) in [
                ("editor.background", t.background),
                ("editor.foreground", t.foreground),
                ("editor.line_number", t.line_number),
                ("editor.active_line_number", t.active_line_number),
                ("editor.active_line.background", t.current_line),
            ] {
                set(key, color);
            }
            cursor = Some((t.cursor, t.selection));
            let s = t.syntax;
            let syntax: Map<_, _> = [
                ("keyword", s.keyword),
                ("function", s.function),
                ("type", s.r#type),
                ("string", s.string),
                ("number", s.number),
                ("comment", s.comment),
                ("property", s.property),
            ]
            .into_iter()
            .map(|(role, color)| (role.to_owned(), json!({ "color": String::from(color) })))
            .collect();
            style.insert("syntax".into(), syntax.into());
        }
        if let Some((cursor, selection)) = cursor {
            let [cursor, selection] = [cursor, selection].map(String::from);
            let player = json!({ "cursor": cursor, "background": cursor, "selection": selection });
            style.insert("players".into(), json!([player]));
        }
        let (mode, appearance) = if light {
            ("Light", "light")
        } else {
            ("Dark", "dark")
        };
        json!({ "name": format!("{name} {mode}"), "appearance": appearance, "style": style })
    });
    let file = json!({
        "$schema": "https://zed.dev/schema/themes/v0.2.0.json",
        "name": name, "author": "GladTerm", "themes": themes.collect::<Vec<_>>(),
    });
    Ok(serde_json::to_vec_pretty(&file)?)
}

fn textmate_rules(root: roxmltree::Node) -> Vec<(String, String)> {
    let list = plist::get(root, "settings").into_iter();
    list.flat_map(|list| list.children())
        .filter_map(|rule| {
            let scope = plist::text(rule, "scope")?;
            let color = plist::text(plist::get(rule, "settings")?, "foreground")?;
            Some((scope.to_owned(), color.to_owned()))
        })
        .collect()
}

pub fn textmate(text: &str, name: &str) -> Result<Vec<Half>> {
    let document = plist::parse(text)?;
    let root = plist::root(&document)?;
    let globals = plist::get(root, "settings").and_then(|list| {
        list.children()
            .filter(|rule| rule.is_element() && plist::get(*rule, "scope").is_none())
            .find_map(|rule| plist::get(rule, "settings"))
    });
    let get = |key: &str| Some(plist::text(globals?, key)?.to_owned());
    let name = plist::text(root, "name").unwrap_or(name);
    let keys = ["lineHighlight", "gutterForeground"];
    Ok(scoped(name, get, keys, textmate_rules(root)))
}

/// Split at spaces outside parentheses.
fn words(text: &str) -> impl Iterator<Item = &str> {
    let mut depth = 0;
    text.split(move |c| {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            _ => {}
        }
        depth == 0 && c == ' '
    })
    .filter(|word| !word.is_empty())
}

/// The opacity that `alpha(0.5)` or `a(0.5)` sets.
fn alpha(word: &str) -> Option<f32> {
    let value = word
        .strip_prefix("alpha(")
        .or_else(|| word.strip_prefix("a("))?;
    let value: f32 = value.strip_suffix(')')?.trim().parse().ok()?;
    Some(value.clamp(0., 1.))
}

/// Sublime Text adds variables and color functions.
pub fn sublime(file: &Value, name: &str) -> Vec<Half> {
    let resolve = |value: &Value| {
        let mut text = value.as_str()?.trim();
        let mut opacity = None;
        for _ in 0..16 {
            if let Some(rest) = text.strip_prefix("color(") {
                // Other adjustments than the opacity keep the base color.
                let mut words = words(rest.strip_suffix(')')?);
                text = words.next()?;
                opacity = opacity.or_else(|| words.find_map(alpha));
            } else if let Some(rest) = text.strip_prefix("var(") {
                text = file["variables"][rest.split(')').next()?.trim()]
                    .as_str()?
                    .trim();
            } else {
                break;
            }
        }
        let Some(opacity) = opacity else {
            return Some(text.to_owned());
        };
        let base = String::from(color(text, BLACK)?);
        // Rounded up, because reading it back rounds down to a percentage.
        Some(format!("{base}{:02x}", (opacity * 255.).ceil() as u8))
    };
    let rules = file["rules"].as_array().into_iter().flatten();
    let rules = rules.filter_map(|rule| {
        Some((
            rule["scope"].as_str()?.to_owned(),
            resolve(&rule["foreground"])?,
        ))
    });
    let name = file["name"].as_str().unwrap_or(name);
    let get = |key: &str| resolve(&file["globals"][key]);
    scoped(
        name,
        get,
        ["line_highlight", "gutter_foreground"],
        rules.collect(),
    )
}

fn scoped(
    name: &str,
    get: impl Fn(&str) -> Option<String>,
    [line, gutter]: [&str; 2],
    tokens: Vec<(String, String)>,
) -> Vec<Half> {
    let Some(background) = get("background").and_then(|c| color(&c, BLACK)) else {
        return Vec::new();
    };
    let get = |key: &str| color(&get(key)?, background);
    let foreground = get("foreground").unwrap_or(if background.is_light() { BLACK } else { WHITE });
    let mut rules = Rules::default();
    for (scopes, value) in tokens {
        if let Some(color) = color(&value, background) {
            rules.add(&scopes, color);
        }
    }
    let frame = Frame {
        cursor: get("caret"),
        selection: get("selection"),
        line_number: get(gutter),
        current_line: get(line),
        ..Default::default()
    };
    let parts = Parts {
        editor: Some(code(background, foreground, frame, |role| rules.ink(role))),
        ..Default::default()
    };
    vec![Half::new(name, parts)]
}

/// What a scheme inherits from Default or Darcula, the parents that all
/// JetBrains IDEs have. The values are in their DefaultColorSchemesManager.xml.
fn jetbrains_parent(scheme: &str, name: &str) -> Option<Color> {
    let (default, darcula) = match name {
        "CARET_COLOR" => (Some(0x000000), Some(0xbbbbbb)),
        "CARET_ROW_COLOR" => (Some(0xfffae3), Some(0x323232)),
        "SELECTION_BACKGROUND" => (Some(0x5974ab), Some(0x214283)),
        "SELECTION_FOREGROUND" => (Some(0xffffff), None),
        "LINE_NUMBERS_COLOR" => (Some(0x999999), Some(0x606366)),
        "LINE_NUMBER_ON_CARET_ROW_COLOR" => (None, Some(0xa4a3a3)),
        "DEFAULT_KEYWORD" => (Some(0x000080), Some(0xcc7832)),
        "DEFAULT_FUNCTION_DECLARATION" => (None, Some(0xffc66d)),
        "DEFAULT_CLASS_REFERENCE" => (None, Some(0x769aa5)),
        "DEFAULT_STRING" => (Some(0x008000), Some(0x6a8759)),
        "DEFAULT_NUMBER" => (Some(0x0000ff), Some(0x6897bb)),
        "DEFAULT_LINE_COMMENT" => (Some(0x808080), Some(0x808080)),
        "DEFAULT_INSTANCE_FIELD" => (Some(0x660e7a), Some(0x9876aa)),
        _ => return None,
    };
    match scheme {
        "Default" => default,
        "Darcula" => darcula,
        _ => None,
    }
    .map(Color)
}

pub fn jetbrains(text: &str, name: &str) -> Result<Vec<Half>> {
    let document = plist::parse(text)?;
    let scheme = document.root_element();
    let option = |section: &str, name: &str| {
        scheme
            .children()
            .find(|node| node.has_tag_name(section))?
            .children()
            .find(|node| node.attribute("name") == Some(name))
    };
    // The files drop leading zeros. An empty value turns a color off.
    let hex =
        |text: &str, under| (!text.is_empty()).then(|| color(&format!("{text:0>6}"), under))?;
    let parent = scheme.attribute("parent_scheme").unwrap_or_default();
    let (default_bg, default_fg) = if parent == "Darcula" {
        (Color(0x2b2b2b), Color(0xa9b7c6))
    } else {
        (WHITE, BLACK)
    };
    let attribute = |name: &str, field: &str| {
        let value = option("attributes", name)?
            .descendants()
            .find(|node| node.attribute("name") == Some(field))?;
        hex(value.attribute("value")?, default_bg)
    };
    let background = attribute("TEXT", "BACKGROUND").unwrap_or(default_bg);
    let foreground = attribute("TEXT", "FOREGROUND").unwrap_or(default_fg);
    let get = |name: &str| match option("colors", name) {
        Some(own) => hex(own.attribute("value")?, background),
        None => jetbrains_parent(parent, name),
    };
    let frame = Frame {
        cursor: get("CARET_COLOR"),
        selection: get("SELECTION_BACKGROUND"),
        selected_text: get("SELECTION_FOREGROUND"),
        line_number: get("LINE_NUMBERS_COLOR"),
        active_line_number: get("LINE_NUMBER_ON_CARET_ROW_COLOR"),
        current_line: get("CARET_ROW_COLOR"),
    };
    let ink = |role: &str| {
        let names: &[&str] = match role {
            "keyword" => &["DEFAULT_KEYWORD"],
            "function" => &["DEFAULT_FUNCTION_DECLARATION", "DEFAULT_FUNCTION_CALL"],
            "type" => &["DEFAULT_CLASS_NAME", "DEFAULT_CLASS_REFERENCE"],
            "string" => &["DEFAULT_STRING"],
            "number" => &["DEFAULT_NUMBER"],
            "comment" => &["DEFAULT_LINE_COMMENT", "DEFAULT_BLOCK_COMMENT"],
            _ => &["DEFAULT_INSTANCE_FIELD", "DEFAULT_ATTRIBUTE"],
        };
        let own = names.iter().find_map(|name| attribute(name, "FOREGROUND"));
        own.or_else(|| {
            let mut inherited = names.iter().filter(|n| option("attributes", n).is_none());
            inherited.find_map(|name| jetbrains_parent(parent, name))
        })
    };
    let parts = Parts {
        editor: Some(code(background, foreground, frame, ink)),
        ..Default::default()
    };
    let name = scheme.attribute("name").unwrap_or(name);
    Ok(vec![Half::new(name, parts)])
}

/// Exports of one mode have the other apps' names, so tests compare both.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::library::BUILTINS;

    #[test]
    fn bundled_pairs_survive_vscode_and_zed() {
        for (id, family) in BUILTINS.iter() {
            let modes = [family.dark, family.light].map(|mut parts| {
                parts.ui = None;
                parts
            });
            if modes[0].terminal.is_none() {
                continue;
            }
            let file = tempfile::NamedTempFile::new().unwrap();
            std::fs::write(&file, write_vscode(&family.name, &modes).unwrap()).unwrap();
            let package = super::super::package::open(file.path()).unwrap();
            for (half, expected) in vscode_themes(&package).unwrap().iter().zip(&modes) {
                assert_eq!(half.parts.terminal, expected.terminal, "{id}");
                assert_eq!(half.parts.editor, expected.editor, "{id}");
            }
            let text = write_zed(&family.name, &modes).unwrap();
            let halves = zed(&serde_json::from_slice(&text).unwrap());
            for (half, expected) in halves.iter().zip(&modes) {
                let [read, wanted] = [&half.parts, expected].map(|parts| parts.editor.unwrap());
                assert_eq!(read.syntax, wanted.syntax, "{id}");
                assert_eq!(read.background, wanted.background, "{id}");
                let [read, wanted] = [&half.parts, expected].map(|parts| parts.terminal.unwrap());
                assert_eq!(read.ansi, wanted.ansi, "{id}");
            }
        }
    }

    #[test]
    fn vscode_defaults_follow_the_background_and_the_editor_selection() {
        let read = |theme: Value, light| {
            let half = vscode(None, "", &theme, "a", light).unwrap();
            half.parts.terminal.unwrap()
        };
        let theme = |background: &str| {
            json!({ "colors": {
                "editor.background": background, "editor.selectionBackground": "#336699",
            } })
        };
        let light = read(theme("#ffffff"), None);
        assert_eq!(light.ansi[3], Color(VSCODE_LIGHT[3]));
        assert_eq!(light.selection, Color(0x336699));
        assert_eq!(read(theme("#101010"), None).ansi[3], Color(VSCODE_DARK[3]));
        // What the extension or the theme declares comes first.
        let declared = read(theme("#ffffff"), Some(false));
        assert_eq!(declared.ansi[3], Color(VSCODE_DARK[3]));
        let mut own = theme("#ffffff");
        own["colors"]["terminal.selectionBackground"] = "#abcdef".into();
        assert_eq!(read(own, None).selection, Color(0xabcdef));
    }

    #[test]
    fn sublime_opacity_blends_over_the_background() {
        // The form of Catppuccin Mocha.
        let file = json!({
            "variables": { "text": "#cdd6f4", "overlay1": "#7f849c", "base": "#1e1e2e" },
            "globals": {
                "background": "var(base)", "foreground": "var(text)",
                "line_highlight": "color(var(text) alpha(0.07))",
                "selection": "color(var(overlay1) alpha(0.4))",
                "caret": "color(#fff alpha(0.5))",
                "gutter_foreground": "color(hsl(0, 100%, 50%) blend(#000 50%) a(0.2))",
            },
        });
        let editor = sublime(&file, "a").remove(0).parts.editor.unwrap();
        let base = Color(0x1e1e2e);
        assert_eq!(editor.foreground, Color(0xcdd6f4));
        assert_eq!(editor.current_line, base.mix(editor.foreground, 7));
        assert_eq!(editor.selection, base.mix(Color(0x7f849c), 40));
        assert_eq!(editor.cursor, base.mix(WHITE, 50));
        assert_eq!(editor.line_number, base.mix(Color(0xff0000), 20));
    }

    #[test]
    fn sublime_variables_and_jetbrains_short_colors() {
        let file = json!({
            "variables": { "blue": "hsl(210, 50%, 60%)", "link": "var(blue)", "bg": "#102030" },
            "globals": { "background": "var(bg)", "foreground": "#eee", "caret": "color(var(link) alpha(0.5))" },
            "rules": [{ "scope": "keyword - keyword.operator, keyword.control", "foreground": "var(link)" }],
        });
        let half = sublime(&file, "a").remove(0);
        let editor = half.parts.editor.unwrap();
        assert_eq!(editor.background, Color(0x102030));
        assert_eq!(editor.cursor, Color(0x102030).mix(Color(0x6699cc), 50));
        assert_eq!(editor.syntax.keyword, Color(0x6699cc));
        assert_eq!(editor.syntax.string, Color(0xeeeeee));

        let text = r#"<scheme name="B" version="142" parent_scheme="Default"><colors>
            <option name="CARET_COLOR" value="ff"/>
            <option name="CARET_ROW_COLOR" value=""/></colors><attributes>
            <option name="DEFAULT_KEYWORD"><value><option name="FOREGROUND" value="8000"/></value></option>
            </attributes></scheme>"#;
        let half = jetbrains(text, "a").unwrap().remove(0);
        assert!(half.light && half.name == "B");
        let editor = half.parts.editor.unwrap();
        assert_eq!(editor.cursor, Color(0x0000ff));
        assert!(editor.current_line.is_light());
        assert_eq!(editor.syntax.keyword, Color(0x008000));
    }

    #[test]
    fn jetbrains_colors_come_from_a_known_parent() {
        let read = |parent: &str| {
            let text = format!(
                r#"<scheme name="B" parent_scheme="{parent}"><colors>
                <option name="CARET_COLOR" value="ff0000"/>
                <option name="CARET_ROW_COLOR" value=""/></colors><attributes>
                <option name="DEFAULT_STRING"><value/></option></attributes></scheme>"#
            );
            let half = jetbrains(&text, "a").unwrap().remove(0);
            half.parts.editor.unwrap()
        };
        let editor = read("Darcula");
        assert_eq!(editor.syntax.keyword, Color(0xcc7832));
        assert_eq!(editor.syntax.function, Color(0xffc66d));
        assert_eq!(editor.selection, Color(0x214283));
        // The file wins, also where it turns a color off.
        assert_eq!(editor.cursor, Color(0xff0000));
        assert_eq!(editor.syntax.string, editor.foreground);
        let mixed = editor.background.mix(editor.foreground, 7);
        assert_eq!(editor.current_line, mixed);

        assert_eq!(read("Default").syntax.keyword, Color(0x000080));
        let unknown = read("Mine");
        assert_eq!(unknown.syntax.keyword, unknown.foreground);
    }
}
