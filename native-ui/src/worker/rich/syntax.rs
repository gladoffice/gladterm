//! Queries are bundled with each grammar. Compile only the first time a
//! language is displayed. The parser and all source bytes stay in the worker.
use super::{Ink, Line};
use gladterm_plugin::Block;
use std::{ops::Range, sync::OnceLock};
use tree_sitter_highlight::{HighlightConfiguration, HighlightEvent, Highlighter};

const TOKENS: &[(&str, Ink)] = &[
    ("keyword", Ink::Keyword),
    ("function", Ink::Function),
    ("method", Ink::Function),
    ("constructor", Ink::Type),
    ("type", Ink::Type),
    ("string", Ink::String),
    ("number", Ink::Number),
    ("constant", Ink::Number),
    ("boolean", Ink::Number),
    ("comment", Ink::Comment),
    ("property", Ink::Property),
    ("attribute", Ink::Property),
];

fn grammar(label: &str) -> Option<&'static HighlightConfiguration> {
    static GRAMMARS: [OnceLock<HighlightConfiguration>; 4] = [const { OnceLock::new() }; 4];
    // Section titles can also be commands like "cat main.rs".
    let tag = label.rsplit('.').next()?.to_ascii_lowercase();
    let (slot, language, query) = match tag.as_str() {
        "rust" | "rs" => (
            0,
            tree_sitter_rust::LANGUAGE,
            tree_sitter_rust::HIGHLIGHTS_QUERY,
        ),
        "python" | "py" | "pyi" | "pyw" => (
            1,
            tree_sitter_python::LANGUAGE,
            tree_sitter_python::HIGHLIGHTS_QUERY,
        ),
        "javascript" | "js" | "jsx" | "mjs" | "cjs" => (
            2,
            tree_sitter_javascript::LANGUAGE,
            tree_sitter_javascript::HIGHLIGHT_QUERY,
        ),
        "json" => (
            3,
            tree_sitter_json::LANGUAGE,
            tree_sitter_json::HIGHLIGHTS_QUERY,
        ),
        _ => return None,
    };
    Some(GRAMMARS[slot].get_or_init(|| {
        let mut config = HighlightConfiguration::new(language.into(), tag, query, "", "")
            .expect("bundled Tree-sitter query must match its grammar");
        config.configure(&TOKENS.iter().map(|t| t.0).collect::<Vec<_>>());
        config
    }))
}

// Keep only the previous frame, in document order. Compare actual content,
// not a section id (plugins may reuse ids) or just the changed row (multiline
// comments can recolor subsequent rows).
struct Code {
    grammar: &'static HighlightConfiguration,
    source: String,
    spans: Vec<Vec<(std::ops::Range<usize>, Ink)>>,
}

#[derive(Default)]
pub(crate) struct Syntax {
    pub(super) parser: Option<Highlighter>,
    previous: Vec<Code>,
    used: usize,
}

impl Syntax {
    pub(super) fn finish_frame(&mut self) {
        self.previous.truncate(self.used);
        self.used = 0;
    }

    pub(crate) fn paint(&mut self, lang: &str, blocks: &[Block], lines: &mut [Line]) {
        // Limit the optional parse, not the displayed text. Avoid huge queries on
        // generated files and pathological single lines. No language injections.
        let bytes: usize = blocks.iter().map(|b| b.text.len() + 1).sum();
        if bytes > 32768 {
            return;
        }
        if lang.eq_ignore_ascii_case("diff") || lang.eq_ignore_ascii_case("patch") {
            return super::diff::fence(blocks, lines);
        }
        let Some(config) = grammar(lang) else { return };
        let mut text = String::with_capacity(bytes);
        for block in blocks {
            text.push_str(&block.text);
            text.push('\n');
        }
        let index = self.used;
        if let Some(code) = self.previous.get(index)
            && std::ptr::eq(config, code.grammar)
            && code.source == text
        {
            for (line, spans) in lines.iter_mut().zip(&code.spans) {
                line.spans.clone_from(spans);
            }
            self.used += 1;
            return;
        }
        let parser = self.parser.get_or_insert_with(Highlighter::new);
        let (mut row, mut base) = (0, 0);
        let ok = highlight(parser, config, &text, |span, ink| {
            while base < span.end {
                let stop = base + blocks[row].text.len();
                let range = span.start.max(base) - base..span.end.min(stop) - base;
                if !range.is_empty() {
                    lines[row].spans.push((range, ink));
                }
                if span.end <= stop {
                    break;
                }
                base = stop + 1;
                row += 1;
            }
        });
        if !ok {
            for line in lines.iter_mut() {
                line.spans.clear();
            }
            return;
        }
        let code = Code {
            grammar: config,
            source: text,
            spans: lines.iter().map(|line| line.spans.clone()).collect(),
        };
        if index == self.previous.len() {
            self.previous.push(code);
        } else {
            self.previous[index] = code;
        }
        // Text that failed has no entry, so the next one takes this place.
        self.used += 1;
    }
}

// A file editor already has one contiguous UTF-8 buffer. Keep its exact offsets
// and skip the ChatView's reconstruction and frame cache.
pub fn file(lang: &str, text: &str, emit: impl FnMut(Range<usize>, Ink)) -> bool {
    let Some(config) = grammar(lang) else {
        return false;
    };
    highlight(&mut Highlighter::new(), config, text, emit)
}

fn highlight(
    parser: &mut Highlighter,
    config: &HighlightConfiguration,
    text: &str,
    mut emit: impl FnMut(Range<usize>, Ink),
) -> bool {
    let Ok(events) = parser.highlight(config, text.as_bytes(), None, |_| None) else {
        return false;
    };
    let mut stack = Vec::new();
    for event in events {
        match event {
            Ok(HighlightEvent::HighlightStart(token)) => stack.push(TOKENS[token.0].1),
            Ok(HighlightEvent::HighlightEnd) => {
                stack.pop();
            }
            Ok(HighlightEvent::Source { start, end }) => {
                if let Some(&ink) = stack.last() {
                    emit(start..end, ink);
                }
            }
            Err(_) => return false,
        }
    }
    true
}
