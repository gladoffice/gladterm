//! What the last release offered to scripts, settings files and shortcuts, see
//! docs/compatibility.md. New names need nothing here. If a name has to go, say
//! so in the release notes and take it out of `published.txt` in the same commit.
use super::{Code, GROUPS, Kind, find, parse::common};
use crate::{Action, ELEVATED_CODE};
use serde_json::Value;
use std::{collections::BTreeSet, fmt::Write, fs, path::Path};

/// Options start with `--`, choices contain `=` and JSON fields start with `.`.
fn command(name: &str) -> BTreeSet<String> {
    let Some(spec) = find(name) else {
        return BTreeSet::new();
    };
    let option = |syntax: &str| {
        let word = syntax.split(' ').next().unwrap_or_default();
        // The names of other arguments are only for the help.
        word.starts_with('-').then(|| word.to_owned())
    };
    let mut names = BTreeSet::new();
    for arg in spec.args {
        let word = option(arg.syntax);
        if let Kind::Choice(choices) = arg.kind {
            let word = word.as_deref().unwrap_or_default();
            names.extend(choices.iter().map(|choice| format!("{word}={choice}")));
        }
        names.extend(word);
    }
    names.extend(common(spec).iter().filter_map(|(syntax, _)| option(syntax)));
    names.extend(spec.fields.iter().map(|(field, _)| format!(".{field}")));
    names
}

fn schema() -> Value {
    let file = "../src/bin/gladterm/settings.schema.json";
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join(file);
    serde_json::from_slice(&fs::read(file).unwrap()).unwrap()
}

/// The type of a setting and the values of a choice.
fn setting(rule: &Value) -> BTreeSet<String> {
    let choices = rule["enum"].as_array().into_iter().flatten();
    [&rule["type"]]
        .into_iter()
        .chain(choices)
        .filter_map(|name| name.as_str().map(str::to_owned))
        .collect()
}

fn codes() -> BTreeSet<String> {
    let codes = Code::ALL.iter();
    codes
        .map(|(code, _)| {
            let name = serde_json::to_value(code).unwrap();
            format!("{}={}", name.as_str().unwrap(), *code as u8)
        })
        .chain([format!("elevated={ELEVATED_CODE}")])
        .collect()
}

/// The text of `published.txt` for this version.
fn current() -> String {
    let words = |names: BTreeSet<String>| names.into_iter().collect::<Vec<_>>().join(" ");
    let mut out = format!("exit codes: {}\n", words(codes()));
    for spec in GROUPS.iter().flat_map(|group| group.commands()) {
        let name = spec.name();
        writeln!(out, "command {name}: {}", words(command(&name))).unwrap();
    }
    for (name, rule) in schema()["properties"].as_object().unwrap() {
        if name != "$schema" {
            writeln!(out, "setting {name}: {}", words(setting(rule))).unwrap();
        }
    }
    let actions = Action::ALL.iter().map(|spec| spec.action.id().to_owned());
    writeln!(out, "actions: {}", words(actions.collect())).unwrap();
    out
}

/// `UPDATE_PUBLISHED=1 cargo test --manifest-path control/Cargo.toml published`
/// writes the file after a release.
#[test]
fn nothing_published_disappears() {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/commands/published.txt");
    if std::env::var_os("UPDATE_PUBLISHED").is_some() {
        fs::write(&file, current()).unwrap();
    }
    let schema = schema();
    let mut missing = Vec::new();
    for line in fs::read_to_string(&file).unwrap().lines() {
        let (title, names) = line.split_once(':').unwrap();
        let known = match title.split_once(' ') {
            _ if title == "exit codes" => codes(),
            // An old name still works in saved keys and scripts.
            None => names
                .split_whitespace()
                .filter(|id| Action::named(id).is_some())
                .map(str::to_owned)
                .collect(),
            Some(("command", name)) => command(name),
            Some((_, name)) => setting(&schema["properties"][name]),
        };
        let gone: Vec<_> = names
            .split_whitespace()
            .filter(|name| !known.contains(*name))
            .collect();
        if !gone.is_empty() {
            missing.push(format!("{title}: {}", gone.join(" ")));
        }
    }
    assert!(
        missing.is_empty(),
        "Scripts or files of users can depend on these names. See docs/compatibility.md.\n{}",
        missing.join("\n")
    );
}

#[test]
fn the_guide_lists_every_exit_code() {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/cli.md");
    let text = fs::read_to_string(file).unwrap();
    let table = text.split("\n## Exit codes\n").nth(1).unwrap();
    let table = table.split("\n## ").next().unwrap();
    let codes = Code::ALL.iter().map(|(code, _)| *code as u8);
    for code in codes.chain([0, ELEVATED_CODE]) {
        let row = format!("\n| {code} |");
        assert!(table.contains(&row), "docs/cli.md lacks {code}");
    }
}
