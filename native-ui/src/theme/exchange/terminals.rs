//! Color files of other terminals. Each holds one light or dark palette.
use super::{
    palette::{Half, Slot, Slots, color},
    plist,
};
use crate::theme::{
    Color,
    library::{Parts, Terminal},
};
use anyhow::Result;
use serde_json::Value;
use std::{collections::HashMap, fmt::Write};

const NAMES: [&str; 8] = [
    "black", "red", "green", "yellow", "blue", "magenta", "cyan", "white",
];

fn half(name: &str, terminal: Terminal) -> Half {
    let parts = Parts {
        terminal: Some(terminal),
        ..Default::default()
    };
    Half::new(name, parts)
}

pub fn iterm(text: &str, name: &str) -> Result<Vec<Half>> {
    let document = plist::parse(text)?;
    let root = plist::root(&document)?;
    // iTerm2 can store both modes in one file.
    let modes = ["", " (Dark)", " (Light)"].into_iter().filter_map(|mode| {
        let terminal = Slots(|slot, under| {
            let key = match slot {
                Slot::Background => "Background Color".to_owned(),
                Slot::Foreground => "Foreground Color".to_owned(),
                Slot::Cursor => "Cursor Color".to_owned(),
                Slot::CursorText => "Cursor Text Color".to_owned(),
                Slot::Selection => "Selection Color".to_owned(),
                Slot::SelectedText => "Selected Text Color".to_owned(),
                Slot::Ansi(i) => format!("Ansi {i} Color"),
            };
            plist::channels(plist::get(root, &(key + mode))?, under)
        })
        .terminal()?;
        Some((mode, terminal))
    });
    let mut halves: Vec<_> = modes
        .map(|(mode, terminal)| half(&format!("{name}{mode}"), terminal))
        .collect();
    if halves.len() > 1 {
        halves.retain(|half| half.name != name);
    }
    Ok(halves)
}

/// Ghostty writes `key = value` and Kitty `key value`.
pub fn lines(text: &str, name: &str) -> Vec<Half> {
    let mut values = HashMap::new();
    for line in text.lines().map(str::trim) {
        if line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once(['=', ' ', '\t']) else {
            continue;
        };
        let value = value.trim().trim_start_matches('=').trim();
        match value.split_once('=') {
            Some((index, value)) if key == "palette" => {
                values.insert(format!("color{}", index.trim()), value);
            }
            _ => {
                values.insert(key.to_owned(), value);
            }
        }
    }
    let terminal = Slots(|slot, under| {
        let [ghostty, kitty] = match slot {
            Slot::Background => ["background"; 2],
            Slot::Foreground => ["foreground"; 2],
            Slot::Cursor => ["cursor-color", "cursor"],
            Slot::CursorText => ["cursor-text", "cursor_text_color"],
            Slot::Selection => ["selection-background", "selection_background"],
            Slot::SelectedText => ["selection-foreground", "selection_foreground"],
            Slot::Ansi(i) => return color(values.get(&format!("color{i}"))?, under),
        };
        color(values.get(ghostty).or_else(|| values.get(kitty))?, under)
    })
    .terminal();
    terminal.map(|t| half(name, t)).into_iter().collect()
}

pub fn toml(text: &str, name: &str) -> Result<Vec<Half>> {
    let file: toml::Value = toml::from_str(text)?;
    let get = |path: &[&str]| {
        path.iter()
            .try_fold(&file, |value, key| value.get(key))
            .and_then(|value| value.as_str())
    };
    let indexed = |list: &str, i: usize| file.get("colors")?.get(list)?.get(i)?.as_str();
    let terminal = Slots(|slot, under| {
        // Alacritty, then WezTerm.
        let value = match slot {
            Slot::Background => {
                get(&["colors", "primary", "background"]).or(get(&["colors", "background"]))
            }
            Slot::Foreground => {
                get(&["colors", "primary", "foreground"]).or(get(&["colors", "foreground"]))
            }
            Slot::Cursor => get(&["colors", "cursor", "cursor"]).or(get(&["colors", "cursor_bg"])),
            Slot::CursorText => {
                get(&["colors", "cursor", "text"]).or(get(&["colors", "cursor_fg"]))
            }
            Slot::Selection => {
                get(&["colors", "selection", "background"]).or(get(&["colors", "selection_bg"]))
            }
            Slot::SelectedText => {
                get(&["colors", "selection", "text"]).or(get(&["colors", "selection_fg"]))
            }
            Slot::Ansi(i @ 0..=7) => get(&["colors", "normal", NAMES[i]]).or(indexed("ansi", i)),
            Slot::Ansi(i) => get(&["colors", "bright", NAMES[i - 8]]).or(indexed("brights", i - 8)),
        };
        color(value?, under)
    })
    .terminal();
    let name = get(&["metadata", "name"]).unwrap_or(name);
    Ok(terminal.map(|t| half(name, t)).into_iter().collect())
}

/// One Windows Terminal scheme, a list or a whole settings.json.
pub fn windows(file: &Value) -> Vec<Half> {
    let schemes = file["schemes"].as_array().or(file.as_array());
    let schemes = schemes.map_or(std::slice::from_ref(file), Vec::as_slice);
    let scheme = |scheme: &Value| {
        let terminal = Slots(|slot, under| {
            let key = match slot {
                Slot::Background => "background".to_owned(),
                Slot::Foreground => "foreground".to_owned(),
                Slot::Cursor => "cursorColor".to_owned(),
                Slot::Selection => "selectionBackground".to_owned(),
                Slot::CursorText | Slot::SelectedText => return None,
                Slot::Ansi(i) => windows_name(i),
            };
            color(scheme[&key].as_str()?, under)
        })
        .terminal()?;
        Some(half(scheme["name"].as_str().unwrap_or("Theme"), terminal))
    };
    schemes.iter().filter_map(scheme).collect()
}

fn windows_name(i: usize) -> String {
    let name = if i % 8 == 5 { "purple" } else { NAMES[i % 8] };
    match i {
        0..=7 => name.to_owned(),
        _ => format!("bright{}{}", name[..1].to_uppercase(), &name[1..]),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum App {
    Iterm,
    Ghostty,
    Kitty,
    Alacritty,
    Wezterm,
    Windows,
}

fn hex(color: Color) -> String {
    color.into()
}

pub fn write(app: App, name: &str, t: &Terminal) -> String {
    let mut out = String::new();
    let ansi = t.ansi.map(hex);
    let [bg, fg, cursor, cursor_text, selection, selected] = [
        t.background,
        t.foreground,
        t.cursor,
        t.cursor_text,
        t.selection,
        t.selected_text,
    ]
    .map(hex);
    let mut line = |text: String| out.write_str(&(text + "\n")).unwrap();
    match app {
        App::Iterm => {
            line("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\">\n<dict>".into());
            let named = [
                ("Background Color", t.background),
                ("Foreground Color", t.foreground),
                ("Bold Color", t.foreground),
                ("Cursor Color", t.cursor),
                ("Cursor Text Color", t.cursor_text),
                ("Selection Color", t.selection),
                ("Selected Text Color", t.selected_text),
            ]
            .map(|(name, color)| (name.to_owned(), color));
            let ansi = t.ansi.into_iter().enumerate();
            let ansi = ansi.map(|(i, color)| (format!("Ansi {i} Color"), color));
            for (name, Color(rgb)) in named.into_iter().chain(ansi) {
                let [r, g, b] = [16, 8, 0].map(|s| f64::from((rgb >> s) & 255) / 255.);
                line(format!(
                    "\t<key>{name}</key>\n\t<dict>\n\t\t<key>Color Space</key>\n\t\t<string>sRGB</string>\n\t\t<key>Red Component</key>\n\t\t<real>{r}</real>\n\t\t<key>Green Component</key>\n\t\t<real>{g}</real>\n\t\t<key>Blue Component</key>\n\t\t<real>{b}</real>\n\t\t<key>Alpha Component</key>\n\t\t<real>1</real>\n\t</dict>"
                ));
            }
            line("</dict>\n</plist>".into());
        }
        App::Ghostty => {
            for (i, color) in ansi.iter().enumerate() {
                line(format!("palette = {i}={color}"));
            }
            line(format!(
                "background = {bg}\nforeground = {fg}\ncursor-color = {cursor}\ncursor-text = {cursor_text}\nselection-background = {selection}\nselection-foreground = {selected}"
            ));
        }
        App::Kitty => {
            line(format!("## name: {name}"));
            line(format!(
                "background {bg}\nforeground {fg}\ncursor {cursor}\ncursor_text_color {cursor_text}\nselection_background {selection}\nselection_foreground {selected}"
            ));
            for (i, color) in ansi.iter().enumerate() {
                line(format!("color{i} {color}"));
            }
        }
        App::Alacritty => {
            line(format!(
                "[colors.primary]\nbackground = \"{bg}\"\nforeground = \"{fg}\"\n\n[colors.cursor]\ncursor = \"{cursor}\"\ntext = \"{cursor_text}\"\n\n[colors.selection]\nbackground = \"{selection}\"\ntext = \"{selected}\""
            ));
            for (group, colors) in ["normal", "bright"].iter().zip(ansi.chunks(8)) {
                line(format!("\n[colors.{group}]"));
                for (name, color) in NAMES.iter().zip(colors) {
                    line(format!("{name} = \"{color}\""));
                }
            }
        }
        App::Wezterm => {
            line(format!(
                "[colors]\nbackground = \"{bg}\"\nforeground = \"{fg}\"\ncursor_bg = \"{cursor}\"\ncursor_border = \"{cursor}\"\ncursor_fg = \"{cursor_text}\"\nselection_bg = \"{selection}\"\nselection_fg = \"{selected}\""
            ));
            line(format!(
                "ansi = {:?}\nbrights = {:?}",
                &ansi[..8],
                &ansi[8..]
            ));
            let name = toml::Value::from(name);
            line(format!("\n[metadata]\nname = {name}"));
        }
        App::Windows => {
            let mut scheme = serde_json::json!({
                "name": name, "background": bg, "foreground": fg,
                "cursorColor": cursor, "selectionBackground": selection,
            });
            for (i, color) in ansi.iter().enumerate() {
                scheme[windows_name(i)] = color.as_str().into();
            }
            line(serde_json::to_string_pretty(&scheme).unwrap());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exported_palettes_import_unchanged() {
        let mut expected = Terminal {
            background: Color(0x101820),
            foreground: Color(0xe0e8f0),
            cursor: Color(0xffcc00),
            cursor_text: Color(0x000001),
            selection: Color(0x334455),
            selected_text: Color(0xfefefe),
            ansi: std::array::from_fn(|i| Color(0x0a0b0c * (i as u32 + 1))),
        };
        let name = "Quoted \"name\"";
        let read = |app| {
            let text = write(app, name, &expected);
            let halves = match app {
                App::Iterm => iterm(&text, name).unwrap(),
                App::Ghostty | App::Kitty => lines(&text, name),
                App::Alacritty | App::Wezterm => toml(&text, name).unwrap(),
                App::Windows => windows(&serde_json::from_str(&text).unwrap()),
            };
            assert_eq!(halves.len(), 1, "{app:?}\n{text}");
            assert_eq!(halves[0].name, name, "{app:?}");
            assert!(!halves[0].light);
            halves[0].parts.terminal.unwrap()
        };
        for app in [
            App::Iterm,
            App::Ghostty,
            App::Kitty,
            App::Alacritty,
            App::Wezterm,
        ] {
            assert_eq!(read(app), expected, "{app:?}");
        }
        // Windows Terminal picks these two itself.
        let windows = read(App::Windows);
        expected.cursor_text = expected.background;
        expected.selected_text = expected.foreground;
        assert_eq!(windows, expected);
    }

    #[test]
    fn incomplete_palettes_are_refused_and_bright_colors_are_optional() {
        let mut text = "background #000\nforeground #fff\n".to_owned();
        assert!(lines(&text, "a").is_empty());
        for i in 0..8 {
            text += &format!("color{i} #{i}{i}{i}\n");
        }
        let half = lines(&text, "a").remove(0);
        let ansi = half.parts.terminal.unwrap().ansi;
        assert_eq!(ansi[1], Color(0x111111));
        assert_eq!(ansi[..8], ansi[8..]);
    }
}
