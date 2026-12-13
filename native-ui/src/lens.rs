//! Native version of the default Lens. Reuse the owned viewport strings.
use super::{Block, Reply, Request, Screen};
use gladterm_plugin::{Composer, Section, SectionKind};
use regex::Regex;
use std::sync::LazyLock;

pub(super) fn paragraph(text: String, style: &str) -> Block {
    let mut links = Vec::new();
    let mut tail = text.as_str();
    let mut scalar = 0;
    while let Some(at) = tail.find("http") {
        scalar += tail[..at].chars().count();
        tail = &tail[at..];
        if !tail.starts_with("https://") && !tail.starts_with("http://") {
            tail = &tail[4..];
            scalar += 4;
            continue;
        }
        let end = tail
            .find(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"' | '\''))
            .unwrap_or(tail.len());
        let url = tail[..end].trim_end_matches(['.', ',', ';', ':', '!', '?', ')']);
        let count = url.chars().count();
        if count > "https://".len() {
            links.push((scalar, scalar + count));
        }
        // Only ASCII punctuation was trimmed, so each discarded byte is one scalar.
        scalar += count + end - url.len();
        tail = &tail[end..];
    }
    Block {
        style: style.into(),
        text,
        links,
    }
}

// Keep the workspace, original prompt, status and warnings in view. Only
// compact the decorative block on the known Codex welcome screen.
fn codex_welcome(doc: &mut Screen) {
    let [title, directory, rest @ ..] = doc.blocks.as_slice() else {
        return;
    };
    let Some(name) = title.text.trim().strip_prefix(">_ ") else {
        return;
    };
    if !name.starts_with("OpenAI Codex (v") || !doc.sections.is_empty() {
        return;
    }
    let art = rest
        .iter()
        .take_while(|block| {
            block
                .text
                .chars()
                .all(|c| matches!(c, ' ' | '\u{2800}'..='\u{28ff}'))
        })
        .count();
    let Some(input) = rest.get(art) else { return };
    if art < 5 || !input.text.trim_start().starts_with("› ") {
        return;
    }
    let header = [
        paragraph(name.into(), "title"),
        paragraph(directory.text.trim().into(), "code"),
        paragraph("Original prompt".into(), "label"),
        paragraph(input.text.trim().into(), "body"),
    ];
    doc.blocks.splice(..3 + art, header);
}

pub(super) fn prompt(program: &str, doc: &mut Screen) {
    if doc.readonly {
        return;
    }
    let name = if program == "codex" {
        codex_welcome(doc);
        "Codex"
    } else {
        "Claude Code"
    };
    doc.composer = Some(Composer {
        label: format!("{name} · Local draft"),
        placeholder: "Write a prompt or quote text above. Enter adds a line.".into(),
        rows: 5,
        monospace: false,
        side: true,
    });
}

fn theme_picker(lines: &[String]) -> Option<Reply> {
    let title = lines
        .iter()
        .find(|line| line.contains("Welcome to Claude Code"))?;
    if !lines
        .iter()
        .any(|line| line.contains("Choose the text style"))
    {
        return None;
    }
    static OPTION: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\b(?:Auto|Light mode|Dark mode)\b").unwrap());
    static DIFF: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*\d+\s+([-+])\s+").unwrap());
    let mut options = vec![];
    let mut diff = vec![];
    for line in lines {
        if OPTION.is_match(line) {
            let style = if line.contains('❯') {
                "accent"
            } else {
                "body"
            };
            options.push(paragraph(line.trim().into(), style));
        }
        if let Some(caps) = DIFF.captures(line) {
            let style = if &caps[1] == "+" { "added" } else { "removed" };
            diff.push(paragraph(line.trim().into(), style));
        }
    }
    if options.is_empty() || diff.is_empty() {
        return None;
    }
    let mut blocks = vec![
        paragraph(title.trim().into(), "title"),
        paragraph("THEME SELECTOR".into(), "label"),
    ];
    blocks.extend(options);
    blocks.push(paragraph("CODE PREVIEW".into(), "label"));
    blocks.extend(diff);
    Some(Reply::Screen(Screen {
        blocks,
        readonly: true,
        ..Screen::default()
    }))
}

// Consume exactly one complete unified hunk. Never include a following
// prompt or unrelated output just because it starts with a space or '+'.
fn hunk(header: &str, lines: &[String]) -> Option<usize> {
    let (ranges, _) = header.strip_prefix("@@ -")?.split_once(" @@")?;
    let (old, new) = ranges.split_once(" +")?;
    let count = |range: &str| {
        let (start, count) = range.split_once(',').unwrap_or((range, "1"));
        start.parse::<usize>().ok()?;
        count.parse::<usize>().ok()
    };
    let (mut old, mut new) = (count(old)?, count(new)?);
    let mut n = 0;
    while old > 0 || new > 0 {
        let text = lines.get(n)?;
        match text.as_bytes().first() {
            Some(b'-') => old = old.checked_sub(1)?,
            Some(b'+') => new = new.checked_sub(1)?,
            Some(b' ') | None => {
                old = old.checked_sub(1)?;
                new = new.checked_sub(1)?;
            }
            _ if text.starts_with("\\ ") && n > 0 => {}
            _ => return None,
        }
        n += 1;
    }
    if lines.get(n).is_some_and(|s| s.starts_with("\\ ")) {
        n += 1;
    }
    (n > 0).then_some(n)
}

pub(super) fn project(request: Request, agent: &mut super::agent::Reader) -> Result<Reply, String> {
    Ok(match request {
        Request::Events { records, .. } => Reply::Screen(agent.update(records)?),
        Request::Draft { text, .. } => Reply::Draft {
            text: match text.strip_prefix("/upper ") {
                Some(t) => t.to_uppercase(),
                None => text,
            },
        },
        Request::Screen { lines } => {
            if let Some(picker) = theme_picker(&lines) {
                return Ok(picker);
            }
            let mut blocks = Vec::with_capacity(lines.len());
            let mut sections = vec![];
            let mut lines = lines.into_iter();
            while let Some(mut text) = lines.next() {
                let start = blocks.len();
                if let Some(lang) = text.strip_prefix("```")
                    && lang.len() <= 32
                    && lang
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"_+.-#".contains(&b))
                    && let Some(n) = lines.as_slice().iter().position(|s| s == "```")
                    && n > 0
                {
                    sections.push(Section {
                        id: format!("code-{}", sections.len()),
                        title: if lang.is_empty() {
                            "Source".into()
                        } else {
                            lang.into()
                        },
                        kind: SectionKind::Code,
                        action: None,
                        start,
                        count: n,
                    });
                    blocks.extend(lines.by_ref().take(n).map(|s| paragraph(s, "code")));
                    lines.next();
                    continue;
                }
                if let Some(n) = hunk(&text, lines.as_slice()) {
                    sections.push(Section {
                        id: format!("diff-{}", sections.len()),
                        title: "Changes".into(),
                        kind: SectionKind::Diff,
                        action: None,
                        start,
                        count: n + 1,
                    });
                    blocks.push(paragraph(text, "code"));
                    for line in lines.by_ref().take(n) {
                        let style = match line.as_bytes().first() {
                            Some(b'+') => "added",
                            Some(b'-') => "removed",
                            _ => "code",
                        };
                        blocks.push(paragraph(line, style));
                    }
                    continue;
                }
                let style = if text.starts_with("# ") {
                    text.drain(..2);
                    "title"
                } else if text.starts_with("## ") {
                    text.drain(..3);
                    "label"
                } else if text.starts_with("+ ") {
                    "added"
                } else if text.starts_with("- ") {
                    "removed"
                } else if text.starts_with("$ ") || text.starts_with(">>> ") {
                    "code"
                } else {
                    "body"
                };
                if !text.trim().is_empty() {
                    blocks.push(paragraph(text, style));
                }
            }
            Reply::Screen(Screen {
                blocks,
                sections,
                ..Screen::default()
            })
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render(lines: &[&str]) -> Screen {
        let Reply::Screen(s) = project(
            Request::Screen {
                lines: lines.iter().map(|s| s.to_string()).collect(),
            },
            &mut Default::default(),
        )
        .unwrap() else {
            panic!()
        };
        s
    }

    #[test]
    fn codex_welcome_keeps_warnings_and_unknown_output() {
        let mut lines = [
            ">_ OpenAI Codex (v0.177.4)",
            "  /example",
            "⣾",
            "⣿",
            "⣤",
            "⣿",
            "⣾",
            "› draft",
            "1 warning",
        ];
        let mut doc = render(&lines);
        prompt("codex", &mut doc);
        assert_eq!(
            doc.blocks
                .iter()
                .map(|b| b.text.as_str())
                .collect::<Vec<_>>(),
            [
                "OpenAI Codex (v0.177.4)",
                "/example",
                "Original prompt",
                "› draft",
                "1 warning"
            ]
        );
        lines[4] = "Check changes";
        let mut unknown = render(&lines);
        let before = unknown.blocks.clone();
        prompt("codex", &mut unknown);
        assert_eq!(unknown.blocks, before);
    }

    #[test]
    fn incomplete_code_and_diff_stay_visible_as_plain_lines() {
        let s = render(&["```rs", "fn hi()", "@@ -1,2 +1,2 @@", "-old", "+new", "$"]);
        assert!(s.sections.is_empty());
        assert_eq!(s.blocks[0].text, "```rs");
        assert_eq!(s.blocks.last().unwrap().text, "$");
    }

    #[test]
    fn diff_stops_at_declared_counts_including_zero_and_implicit_one() {
        let s = render(&[
            "@@ -0,0 +1 @@",
            "+added",
            "+ next command",
            "@@ -3 +3 @@",
            "-old",
            r"\ No newline at end of file",
            "+new",
            "$",
        ]);
        assert_eq!(s.sections.len(), 2);
        assert_eq!((s.sections[0].start, s.sections[0].count), (0, 2));
        assert_eq!(s.blocks[2].text, "+ next command");
        assert_eq!((s.sections[1].start, s.sections[1].count), (3, 4));
        assert_eq!(s.blocks[7].text, "$");
    }

    #[test]
    fn fenced_source_preserves_blank_lines_and_diff_like_literals() {
        let s = render(&[
            "```diff",
            "@@ -1 +1 @@",
            "-foo",
            "+bar",
            "",
            "  x",
            "```",
            "$",
        ]);
        assert_eq!(s.sections.len(), 1);
        assert_eq!(s.sections[0].kind, SectionKind::Code);
        assert_eq!(s.sections[0].count, 5);
        assert_eq!(s.blocks[3].text, "");
        assert_eq!(s.blocks[4].text, "  x");
        assert_eq!(s.blocks[5].text, "$");
    }
}
