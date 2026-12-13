//! Native version of the default Lens. Reuse the owned viewport strings.
use super::{Block, Reply, Request};
use regex::Regex;
use std::sync::LazyLock;

fn paragraph(text: String, style: &str) -> Block {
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
    Some(Reply::Screen {
        blocks,
        readonly: true,
        actions: vec![],
    })
}

pub(super) fn project(request: Request) -> Reply {
    match request {
        Request::Draft { text, .. } => Reply::Draft {
            text: match text.strip_prefix("/upper ") {
                Some(t) => t.to_uppercase(),
                None => text,
            },
        },
        Request::Screen { lines } => {
            if let Some(picker) = theme_picker(&lines) {
                return picker;
            }
            let mut blocks = Vec::with_capacity(lines.len());
            for mut text in lines {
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
            Reply::Screen {
                blocks,
                readonly: false,
                actions: vec![],
            }
        }
    }
}
