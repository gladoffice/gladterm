//! Every action, setting and menu command of the desktop needs a command here
//! or a reason why there is none. The lists in `exceptions/` have one file per
//! group. Each line is `name = reason`. `pending` means that a command follows.
use super::GROUPS;
use crate::Action;
use std::{collections::BTreeMap, fs, path::Path};

/// The enums behind the context menus: prefix, file and name.
const MENUS: &[(&str, &str, &str)] = &[
    ("terminal", "context_menu.rs", "Command"),
    ("text", "editor.rs", "TextEdit"),
    ("tab", "tabs.rs", "Action"),
    ("close", "tabs.rs", "Close"),
    ("files", "views/browser.rs", "Action"),
    ("editor", "views/edit/context.rs", "Command"),
    ("folder", "views/project.rs", "Choice"),
    ("filter", "tabs/project/filters.rs", "Choice"),
];

fn source(file: &str) -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../native-ui");
    fs::read_to_string(root.join(file)).unwrap()
}

/// The names of the variants. They are the lines indented by four spaces.
fn variants(text: &str, name: &str) -> Vec<String> {
    let start = text
        .find(&format!("enum {name} {{\n"))
        .unwrap_or_else(|| panic!("enum {name} has moved"));
    text[start..]
        .lines()
        .skip(1)
        .take_while(|line| *line != "}")
        .filter_map(|line| line.strip_prefix("    "))
        .filter(|line| line.starts_with(|c: char| c.is_ascii_uppercase()))
        .map(|line| {
            line.chars()
                .take_while(char::is_ascii_alphanumeric)
                .collect()
        })
        .collect()
}

fn functions() -> Vec<String> {
    let mut names: Vec<_> = Action::ALL
        .iter()
        .map(|spec| spec.action.id().to_owned())
        .collect();
    let settings: serde_json::Value =
        serde_json::from_str(&source("settings.json")).expect("settings catalog");
    names.extend(
        settings["fields"]
            .as_object()
            .unwrap()
            .keys()
            .map(|key| format!("setting.{key}")),
    );
    for (prefix, file, name) in MENUS {
        names.extend(
            variants(&source(&format!("src/{file}")), name)
                .into_iter()
                .map(|variant| format!("menu.{prefix}.{variant}")),
        );
    }
    names
}

/// `setting.*` stands for every setting.
fn matches(pattern: &str, name: &str) -> bool {
    match pattern.strip_suffix('*') {
        Some(prefix) => name.starts_with(prefix),
        None => pattern == name,
    }
}

#[test]
fn every_function_of_the_desktop_has_a_command_or_a_reason() {
    let functions = functions();
    let mut answers: BTreeMap<&str, String> = BTreeMap::new();
    let commands = GROUPS.iter().flat_map(|group| group.commands());
    for spec in commands {
        for name in spec.covers {
            answers.insert(name, spec.name());
        }
    }
    for group in GROUPS {
        let file = group.name;
        for line in group.exceptions.lines().filter(|line| !line.is_empty()) {
            let (name, reason) = line
                .split_once(" = ")
                .unwrap_or_else(|| panic!("{file}.txt: use NAME = REASON, not {line:?}"));
            assert!(!reason.trim().is_empty(), "{file}.txt: {name}");
            let other = answers.insert(name, format!("{file}.txt"));
            assert_eq!(other, None, "{name} is in {file}.txt and elsewhere");
        }
    }
    for (pattern, place) in &answers {
        assert!(
            functions.iter().any(|name| matches(pattern, name)),
            "{place}: {pattern} does not exist in the desktop"
        );
    }
    let missing: Vec<_> = functions
        .iter()
        .filter(|name| !answers.keys().any(|pattern| matches(pattern, name)))
        .collect();
    assert!(missing.is_empty(), "No command and no reason: {missing:?}");
}

#[test]
fn every_menu_is_in_the_list() {
    fn visit(dir: &Path, found: &mut Vec<String>) {
        for entry in fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                visit(&path, found);
            } else if path.extension().is_some_and(|ext| ext == "rs") {
                let text = fs::read_to_string(&path).unwrap();
                for (at, _) in text.match_indices(" Actions<") {
                    let name = text[at + 9..].split('>').next().unwrap();
                    let name = name.rsplit("::").next().unwrap();
                    found.push(name.to_owned());
                }
            }
        }
    }
    let mut found = Vec::new();
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../native-ui/src");
    visit(&src, &mut found);
    assert!(found.len() >= 5, "{found:?}");
    for name in found {
        // Handoff wraps the tab actions. C is the menu itself, _ a test's.
        assert!(
            matches!(name.as_str(), "C" | "_" | "Handoff")
                || MENUS.iter().any(|(.., menu)| *menu == name),
            "Add the menu of {name} to MENUS"
        );
    }
}
