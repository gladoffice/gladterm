//! File coloring runs off the UI thread, on UTF-8 bytes before GPUI shapes them.
use super::Row;
use crate::worker::rich::{Ink, syntax};
use regex::Regex;
use std::{ops::Range, sync::LazyLock};
use syntect::{
    easy::ScopeRangeIterator,
    parsing::{ParseState, Scope, ScopeStack, SyntaxSet},
};

const KEYWORD: u32 = 0xd4adff;
const FUNCTION: u32 = 0x88c8ff;
const TYPE: u32 = 0x72e0ce;
const STRING: u32 = 0xb9df91;
const NUMBER: u32 = 0xffc18c;
const COMMENT: u32 = 0x91a3ba;
const PROPERTY: u32 = 0xffdd9d;
pub(crate) const PLAIN: &str = "Plain Text";

static SYNTAXES: LazyLock<SyntaxSet> = LazyLock::new(two_face::syntax::extra_newlines);

pub(crate) fn languages() -> &'static [&'static str] {
    static NAMES: LazyLock<Vec<&str>> = LazyLock::new(|| {
        let mut names: Vec<_> = SYNTAXES
            .syntaxes()
            .iter()
            .filter(|s| !s.hidden && s.name != PLAIN)
            .map(|s| s.name.as_str())
            .chain(["JSONC", "PowerShell"])
            .collect();
        names.sort_unstable_by_key(|s| s.to_ascii_lowercase());
        names
    });
    &NAMES
}

pub(crate) fn detect(filename: &str, text: &str) -> &'static str {
    let name = filename.to_ascii_lowercase();
    let ext = name.rsplit('.').next().unwrap();
    // A script can have an arbitrary name. Check its interpreter first.
    if let Some(first) = text.strip_prefix("#!") {
        for word in first.lines().next().unwrap_or("").split_ascii_whitespace() {
            match word.rsplit('/').next().unwrap() {
                "python" | "python3" => return "Python",
                "node" | "nodejs" => return "JavaScript",
                "ruby" => return "Ruby",
                "sh" | "bash" | "zsh" => return "Bourne Again Shell (bash)",
                "fish" => return "Fish",
                _ => continue,
            }
        }
        if let Some(s) = SYNTAXES.find_syntax_by_first_line(text.lines().next().unwrap()) {
            return &s.name;
        }
    }
    if name.starts_with(".env.") {
        return "DotENV";
    }
    if name.starts_with("dockerfile.") {
        return "Dockerfile";
    }
    match ext {
        "mjs" | "cjs" | "jsx" | "javascript" => "JavaScript",
        "python" => "Python",
        "rust" => "Rust",
        "ps1" | "psm1" | "psd1" => "PowerShell",
        "h" => "C",
        "json5" | "jsonc" => "JSONC",
        "mdx" => "Markdown",
        "astro" => "HTML",
        _ => {
            // Complete names (CMakeLists.txt, Cargo.lock) and compound extensions
            // (foo.html.j2) take precedence over a trailing suffix like "txt".
            let mut suffix = name.as_str();
            loop {
                if let Some(s) = SYNTAXES.find_syntax_by_extension(suffix) {
                    return &s.name;
                }
                let Some((_, rest)) = suffix.split_once('.') else {
                    break;
                };
                suffix = rest;
            }
            if ext == "lock" { "INI" } else { PLAIN }
        }
    }
}

pub(crate) fn spans(filename: &str, text: &str) -> Vec<(Range<usize>, u32)> {
    highlight(detect(filename, text), text)
}

pub(crate) fn highlight(language: &str, text: &str) -> Vec<(Range<usize>, u32)> {
    let mut result = Vec::new();
    if language == PLAIN {
        return result;
    }
    if syntax::file(language, text, |range, ink| {
        let color = match ink {
            Ink::Keyword => KEYWORD,
            Ink::Function => FUNCTION,
            Ink::Type => TYPE,
            Ink::String => STRING,
            Ink::Number => NUMBER,
            Ink::Comment => COMMENT,
            Ink::Property => PROPERTY,
            _ => return,
        };
        result.push((range, color));
    }) {
        return result;
    }
    result.clear();
    if let Some(rules) = rules(language) {
        for token in rules.pattern.captures_iter(text) {
            let group = token.iter().skip(1).position(|m| m.is_some()).unwrap();
            result.push((token.get(0).unwrap().range(), rules.colors[group]));
        }
        return result;
    }
    let Some(syntax) = SYNTAXES.find_syntax_by_name(language) else {
        return result;
    };
    let mut parser = ParseState::new(syntax);
    let mut stack = ScopeStack::new();
    let mut base = 0;
    for line in text.split_inclusive('\n') {
        // Avoid feeding minified single-line files to backtracking grammars.
        if line.len() <= super::WIDTH
            && let Ok(ops) = parser.parse_line(line, &SYNTAXES)
        {
            for (range, op) in ScopeRangeIterator::new(&ops, line) {
                if stack.apply(op).is_err() {
                    return result;
                }
                if !range.is_empty()
                    && let Some(color) = color(stack.as_slice())
                {
                    let start = base + range.start;
                    let end = base + range.end;
                    // Delimiters often have their own scopes inside a comment or string.
                    if let Some((last, ink)) = result.last_mut()
                        && *ink == color
                        && last.end == start
                    {
                        last.end = end;
                    } else {
                        result.push((start..end, color));
                    }
                }
            }
        }
        base += line.len();
    }
    result
}

fn color(scopes: &[Scope]) -> Option<u32> {
    static COLORS: LazyLock<Vec<(Scope, u32)>> = LazyLock::new(|| {
        [
            ("comment", COMMENT),
            ("string", STRING),
            ("constant", NUMBER),
            ("keyword", KEYWORD),
            ("storage", KEYWORD),
            ("markup.heading", KEYWORD),
            ("entity.name.function", FUNCTION),
            ("support.function", FUNCTION),
            ("variable.function", FUNCTION),
            ("entity.name", TYPE),
            ("support.type", TYPE),
            ("support.class", TYPE),
            ("entity.other", PROPERTY),
            ("variable", PROPERTY),
            ("support", PROPERTY),
            ("meta.mapping.key", PROPERTY),
            ("markup.raw", STRING),
            ("markup.inserted", STRING),
            ("markup.deleted", 0xff9494),
        ]
        .into_iter()
        .map(|(name, ink)| (Scope::new(name).unwrap(), ink))
        .collect()
    });
    scopes.iter().rev().find_map(|&scope| {
        COLORS
            .iter()
            .find(|(prefix, _)| prefix.is_prefix_of(scope))
            .map(|&(_, ink)| ink)
    })
}

// Compile only the first time a family is opened. One ordered alternation keeps
// strings and comments intact, with no overlapping spans.
struct Rules {
    pattern: Regex,
    colors: &'static [u32],
}

macro_rules! tokens {
    ($($pattern:expr => $color:expr),+ $(,)?) => {{
        static RULES: LazyLock<Rules> = LazyLock::new(|| {
            let pattern = [$(format!("({})", $pattern)),+].join("|");
            let colors: &[u32] = &[$($color),+];
            let pattern = Regex::new(&pattern).unwrap();
            debug_assert_eq!(pattern.captures_len(), colors.len() + 1);
            Rules { pattern, colors }
        });
        &*RULES
    }};
}

const QUOTED: &str = r#""(?:[^"\\\n]|\\.)*"|'(?:[^'\\\n]|\\.)*'|`[^`]*`"#;
const NUMERIC: &str = r"\b(?:0x[\dA-Fa-f]+|\d[\d_]*(?:\.\d+)?|true|false|null|nil|None)\b";
const BLOCK: &str = r"(?s:/\*.*?(?:\*/|\z))";
const BINDING: &str = r"[\w.-]+[ \t]*[:=]";
const KEYWORDS: &str = concat!(
    r"\b(?:abstract|as|async|await|break|case|catch|class|const|continue|default|defer|delete|do|",
    r"else|enum|export|extends|final|for|from|func|fun|function|go|if|implements|import|in|inline|",
    r"interface|is|let|match|namespace|new|of|package|private|protected|public|return|static|struct|",
    r"switch|template|this|throw|throws|try|type|typedef|typeof|union|using|val|var|while|yield)\b"
);

fn rules(tag: &str) -> Option<&'static Rules> {
    Some(match tag {
        "JSONC" => tokens![
            r"//[^\n]*" => COMMENT,
            BLOCK => COMMENT,
            QUOTED => STRING,
            NUMERIC => NUMBER,
        ],
        "Makefile" | "PowerShell" => tokens![
            r"#[^\n]*" => COMMENT,
            QUOTED => STRING,
            r"\$\{?\w+\}?|[\w.-]+[:=]" => PROPERTY,
            NUMERIC => NUMBER,
            r"\b(?:case|def|done|echo|elif|else|end|esac|export|fi|for|function|if|in|local|printf|require|return|then|until|while)\b" => KEYWORD,
            r"(?m)^[ \t]*[\w./-]+" => FUNCTION,
        ],
        "YAML" | "TOML" | "DotENV" => tokens![
            r"[#;][^\n]*" => COMMENT,
            QUOTED => STRING,
            r"(?m)^\[.+\]" => TYPE,
            BINDING => PROPERTY,
            NUMERIC => NUMBER,
        ],
        "HTML" | "CSS" => tokens![
            r"(?s:<!--.*?(?:-->|\z))" => COMMENT,
            BLOCK => COMMENT,
            QUOTED => STRING,
            r"</?[\w:.-]+|[.#][\w-]+" => TYPE,
            BINDING => PROPERTY,
            KEYWORDS => KEYWORD,
            NUMERIC => NUMBER,
        ],
        "Markdown" => tokens![
            r"(?m)^#{1,6}[ \t]+.*" => KEYWORD,
            r"(?m)^```.*|`[^`\n]+`" => STRING,
            r"\[[^\]\n]+\]\([^)\n]*\)" => FUNCTION,
            r"\*\*[^*\n]+\*\*" => PROPERTY,
        ],
        "Diff" => {
            tokens![r"(?m)^\+.*" => STRING, r"(?m)^-.*" => 0xff9494, r"(?m)^@@.*" => FUNCTION]
        }
        _ => return None,
    })
}

pub(super) fn preview(filename: &str, rows: &mut [Row]) {
    let text = rows
        .iter()
        .map(|row| row.text.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    let (mut row, mut base) = (0, 0);
    for (span, color) in spans(filename, &text) {
        while base < span.end {
            let line = &mut rows[row];
            let stop = base + line.text.len();
            let range = span.start.max(base) - base..span.end.min(stop) - base;
            if !range.is_empty() {
                line.spans.push((range, color));
            }
            if span.end <= stop {
                break;
            }
            base = stop + 1;
            row += 1;
        }
    }
}

#[test]
fn language_detection_distinguishes_filenames_compound_extensions_and_scripts() {
    for (name, language) in [
        ("CMakeLists.txt", "CMake"),
        ("Cargo.lock", "TOML"),
        ("view.html.j2", "HTML (Jinja2)"),
        ("Jenkinsfile", "Groovy"),
        ("core.F90", "Fortran (Modern)"),
        ("module.nix", "Nix"),
        ("contract.sol", "Solidity"),
        ("README.txt", PLAIN),
    ] {
        assert_eq!(detect(name, ""), language);
    }
    assert_eq!(detect("script", "#!/usr/bin/env fish\n"), "Fish");
}

#[test]
fn a_language_override_colors_an_unknown_file_without_splitting_utf8() {
    let source = "# 雪\r\ndefmodule Demo do\n  def value, do: 42\nend";
    assert!(spans("program.unknown", source).is_empty());
    let highlighted = highlight("Elixir", source);
    assert!(
        highlighted
            .iter()
            .any(|(range, color)| { *color == COMMENT && source[range.clone()].contains('雪') })
    );
    assert!(
        highlighted
            .iter()
            .any(|(range, color)| { *color == NUMBER && &source[range.clone()] == "42" })
    );
    assert!(
        highlighted
            .windows(2)
            .all(|pair| pair[0].0.end <= pair[1].0.start)
    );
    assert!(highlight(PLAIN, source).is_empty());
}
