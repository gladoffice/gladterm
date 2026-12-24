//! `gladterm guide` prints parts of `docs/`, and the JSON Schemas of the settings
//! folder. Both belong to this version and only read.
use super::commands::program;
use gladterm_control::{
    Action,
    commands::{
        Code, Failure,
        guide::{Guide, InLauncher, Topic},
        settings::{self, Schema},
        shortcut,
    },
};
use serde_json::{Map, Value, json};
use std::fmt::Write;

/// A file of the repository and the sections to print, or all of it.
struct Part {
    file: &'static str,
    text: &'static str,
    sections: &'static [&'static str],
}

macro_rules! part {
    ($file:literal $($section:literal),*) => {
        Part {
            file: $file,
            text: include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/", $file)),
            sections: &[$($section),*],
        }
    };
}

const TOPICS: [(Topic, &str, &[Part]); 8] = [
    (
        Topic::Settings,
        "Change fonts, appearance, startup, closing and permissions",
        &[
            part!("docs/cli.md" "Settings, shortcuts and themes"),
            part!("docs/guide/configuration.md"),
        ],
    ),
    (
        Topic::Shortcuts,
        "Change keyboard shortcuts, with the IDs of all actions",
        &[
            part!("docs/guide/configuration.md" "Keyboard shortcuts"),
            part!("docs/actions.md"),
        ],
    ),
    (
        Topic::Themes,
        "Choose, edit and import color themes and file icons",
        &[part!("docs/theme.md")],
    ),
    (
        Topic::Lua,
        "Write startup.lua, window.lua and scripts for gladterm lua",
        &[
            part!("docs/startup.md" "Lua script", "How startup runs", "Errors and recovery"),
            part!("docs/cli.md" "Trusted Lua scripts"),
        ],
    ),
    (
        Topic::Plugins,
        "Write and install dock views and other extensions",
        &[part!("docs/worker.md"), part!("docs/extensions/README.md")],
    ),
    (
        Topic::Chat,
        "Write adapters and hooks for Chat",
        &[part!("docs/extensions/chat.md")],
    ),
    (
        Topic::Agents,
        "Start and continue agents, and what they may do",
        &[
            part!("docs/cli.md" "Permissions of agents"),
            part!("docs/agents.md" "Open Chat from your shell", "Continuing after a restart",
                "Launching Codex in one step", "Launching Claude Code in one step"),
        ],
    ),
    (
        Topic::Commands,
        "Control windows, terminals, files and more from a shell",
        &[part!("docs/cli.md")],
    ),
];

pub fn run(request: InLauncher) -> Result<Value, Failure> {
    let InLauncher::Guide { topic } = request;
    let text = match topic {
        Some(topic) => print(topic),
        None => list(&program()),
    };
    reply(Guide { topic, text })
}

fn reply(value: impl serde::Serialize) -> Result<Value, Failure> {
    serde_json::to_value(value).map_err(|e| Failure::new(Code::Failed, e.to_string()))
}

fn name(topic: Topic) -> String {
    json!(topic).as_str().unwrap_or_default().to_owned()
}

fn list(program: &str) -> String {
    let mut out = format!("Usage: {program} guide TOPIC\n\n");
    for (topic, about, _) in TOPICS {
        writeln!(out, "  {:<10} {about}", name(topic)).unwrap();
    }
    write!(
        out,
        "\nThe guides write gladterm for {program}. Every command has --help."
    )
    .unwrap();
    out
}

fn print(topic: Topic) -> String {
    let (.., parts) = TOPICS.iter().find(|(other, ..)| *other == topic).unwrap();
    let mut out = String::new();
    for part in *parts {
        if part.sections.is_empty() {
            links(&mut out, part.text, part.file, topic);
        }
        for title in part.sections {
            let text = section(part.text, title).unwrap_or_default();
            links(&mut out, &text, part.file, topic);
        }
    }
    out
}

/// Call `line` with every line and whether it belongs to a code block.
fn lines(text: &str, mut line: impl FnMut(&str, bool)) {
    let mut code = false;
    for text in text.lines() {
        let fence = text.trim_start().starts_with("```");
        code ^= fence;
        line(text, code || fence);
    }
}

fn heading(line: &str) -> Option<(usize, &str)> {
    let title = line.trim_start_matches('#');
    let level = line.len() - title.len();
    let title = title.strip_prefix(' ')?;
    (level > 0).then_some((level, title))
}

/// A heading of the second level with everything below it.
fn section(text: &str, title: &str) -> Option<String> {
    let (mut inside, mut out) = (false, String::new());
    lines(text, |line, code| {
        if !code && let Some((level, found)) = heading(line).filter(|(level, _)| *level <= 2) {
            inside = level == 2 && found == title;
        }
        if inside {
            out.push_str(line);
            out.push('\n');
        }
    });
    (!out.is_empty()).then_some(out)
}

/// Copy a text. Its links name a guide, a command or a page on GitHub, because
/// the reader has no repository.
fn links(out: &mut String, text: &str, file: &str, topic: Topic) {
    if !out.is_empty() {
        out.push('\n');
    }
    lines(text, |line, code| {
        let mut rest = line;
        while !code
            && let Some(middle) = rest.find("](")
            && let Some(start) = rest[..middle].rfind('[')
            && let Some(length) = rest[middle..].find(')')
        {
            let (label, target) = (&rest[start + 1..middle], &rest[middle + 2..middle + length]);
            out.push_str(&rest[..start]);
            out.push_str(&match resolve(file, target, topic) {
                Link::Here => label.to_owned(),
                Link::Run(command) => format!("{label} (`gladterm {command}`)"),
                Link::Page(url) => format!("[{label}]({url})"),
            });
            rest = &rest[middle + length + 1..];
        }
        out.push_str(rest);
        out.push('\n');
    });
}

#[derive(Debug, PartialEq)]
enum Link {
    /// In the same guide.
    Here,
    Run(String),
    Page(String),
}

/// The path of a link in the repository.
fn path(file: &str, target: &str) -> String {
    let mut parts: Vec<_> = file.split('/').collect();
    parts.pop();
    for part in target.split('/') {
        if part == ".." {
            parts.pop();
        } else {
            parts.push(part);
        }
    }
    parts.join("/")
}

fn resolve(file: &str, target: &str, topic: Topic) -> Link {
    if target.contains("://") {
        return Link::Page(target.into());
    }
    let (page, anchor) = target.split_once('#').unwrap_or((target, ""));
    let path = if page.is_empty() {
        file.to_owned()
    } else {
        path(file, page)
    };
    match path.as_str() {
        "docs/commands.md" => return Link::Run("commands --markdown".into()),
        "docs/actions.md" => return Link::Run("actions --markdown".into()),
        _ => {}
    }
    let holds = |parts: &[Part]| {
        parts.iter().any(|part| {
            part.file == path
                && (part.sections.is_empty()
                    || part.sections.iter().any(|title| {
                        section(part.text, title).is_some_and(|text| has_anchor(&text, anchor))
                    }))
        })
    };
    let topics = || TOPICS.iter().filter(|(.., parts)| holds(parts));
    if topics().any(|(other, ..)| *other == topic) {
        return Link::Here;
    }
    if let Some((other, ..)) = topics().next() {
        return Link::Run(format!("guide {}", name(*other)));
    }
    let anchor = if anchor.is_empty() {
        String::new()
    } else {
        format!("#{anchor}")
    };
    Link::Page(format!(
        "https://github.com/gladoffice/gladterm/blob/v{}/{path}{anchor}",
        env!("CARGO_PKG_VERSION")
    ))
}

/// Whether a heading has this anchor on GitHub.
fn has_anchor(text: &str, anchor: &str) -> bool {
    let mut found = false;
    lines(text, |line, code| {
        if !code && let Some((_, title)) = heading(line) {
            let slug: String = title
                .to_lowercase()
                .replace(' ', "-")
                .chars()
                .filter(|c| c.is_alphanumeric() || "-_".contains(*c))
                .collect();
            found |= slug == anchor;
        }
    });
    found
}

/// The desktop owns the settings. Its test `the_schema_file_is_current` writes
/// the file.
pub fn settings(request: settings::InLauncher) -> Result<Value, Failure> {
    let settings::InLauncher::Schema {} = request;
    let schema = serde_json::from_str(include_str!("settings.schema.json"))
        .map_err(|e| Failure::new(Code::Failed, e.to_string()))?;
    reply(Schema { schema })
}

pub fn shortcuts(request: shortcut::InLauncher) -> Result<Value, Failure> {
    let shortcut::InLauncher::Schema {} = request;
    let action = |spec: &gladterm_control::Spec| {
        let rule = json!({
            "type": ["string", "array"],
            "items": {"type": "string"},
            "title": spec.title,
            "description": spec.detail,
        });
        (spec.action.id().to_owned(), rule)
    };
    let mut properties: Map<_, _> = Action::ALL.iter().map(action).collect();
    properties.insert("$schema".into(), json!({"type": "string"}));
    reply(Schema {
        schema: json!({
            "$schema": "https://json-schema.org/draft/2020-12/schema",
            "title": "GladTerm keys.json",
            "description": "The key of each action, such as ctrl-shift-t, or a list of several keys. A key needs Ctrl or Alt. An empty text or list removes the shortcut. Actions without an entry have their default keys.",
            "type": "object",
            "properties": properties,
            "additionalProperties": false,
        }),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use gladterm_control::commands::{Kind, Value as _};
    use std::path::Path;

    #[test]
    fn every_topic_is_listed_and_has_its_sections() {
        let names = TOPICS.map(|(topic, ..)| name(topic));
        let Kind::Choice(all) = Topic::KIND else {
            panic!("Topic has no names");
        };
        assert_eq!(names.as_slice(), all);
        let list = list("/opt/gladterm");
        assert!(names.iter().all(|name| list.contains(name.as_str())));
        for (topic, _, parts) in &TOPICS {
            for part in *parts {
                for title in part.sections {
                    assert!(section(part.text, title).is_some(), "{topic:?}: {title}");
                }
            }
        }
    }

    #[test]
    fn a_section_ends_at_the_next_one_and_skips_code() {
        let text = "# A\n\n## B\n\n```sh\n# no heading\n```\n\n### C\n\n## D\n";
        assert_eq!(
            section(text, "B").unwrap(),
            "## B\n\n```sh\n# no heading\n```\n\n### C\n\n"
        );
        assert!(section(text, "A").is_none());
    }

    #[test]
    fn links_work_without_the_repository() {
        let link = |target, topic| resolve("docs/guide/configuration.md", target, topic);
        assert_eq!(link("#startup", Topic::Settings), Link::Here);
        assert_eq!(
            link("../theme.md#terminal", Topic::Settings),
            Link::Run("guide themes".into())
        );
        assert_eq!(
            link("../cli.md#on-startup", Topic::Settings),
            Link::Run("guide lua".into())
        );
        let page = format!(
            "https://github.com/gladoffice/gladterm/blob/v{}/docs/guide/index.md#a",
            env!("CARGO_PKG_VERSION")
        );
        assert_eq!(link("index.md#a", Topic::Settings), Link::Page(page));

        for (topic, ..) in &TOPICS {
            lines(&print(*topic), |line, code| {
                for (_, rest) in line
                    .match_indices("](")
                    .map(|(at, _)| line.split_at(at + 2))
                {
                    assert!(code || rest.starts_with("https://"), "{topic:?}: {line}");
                    // Each page of the repository must exist.
                    if let Some((_, page)) = rest.split_once("gladterm/blob/v")
                        && !code
                        && let Some((_, page)) = page.split_once('/')
                    {
                        let page = page.split(['#', ')']).next().unwrap();
                        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
                        assert!(root.join(page).exists(), "{topic:?}: {page}");
                    }
                }
            });
        }
    }

    #[test]
    fn the_schemas_name_settings_and_actions() {
        let value = settings(settings::InLauncher::Schema {}).unwrap();
        assert_eq!(value["schema"]["properties"]["font_size"]["maximum"], 32);
        let value = shortcuts(shortcut::InLauncher::Schema {}).unwrap();
        let known = value["schema"]["properties"].as_object().unwrap();
        assert_eq!(known.len(), Action::ALL.len() + 1);
        assert_eq!(known["tab.new"]["type"], json!(["string", "array"]));
    }
}
