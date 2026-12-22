//! File coloring runs off the UI thread, on UTF-8 bytes before GPUI shapes them.
use crate::worker::rich::{Ink, syntax};
use regex::Regex;
use std::{ops::Range, sync::LazyLock};
use syntect::{
    easy::ScopeRangeIterator,
    parsing::{ParseState, Scope, ScopeStack, SyntaxSet},
};

use crate::theme::syntax::Ink as Token;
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
    // Keep an extensionless script identifiable after toggling the first line.
    let text = text
        .split_once(' ')
        .and_then(|(marker, rest)| {
            (matches!(marker, "#" | "//" | "--") && rest.starts_with("#!")).then_some(rest)
        })
        .unwrap_or(text);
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

/// The language named after the opening fence of a Markdown code block.
pub(crate) fn fence(tag: &str) -> &'static str {
    let tag = match tag {
        "" | "text" | "txt" | "plain" | "plaintext" => return PLAIN,
        "shell" | "console" | "shell-session" | "zsh" => "sh",
        "golang" => "go",
        "c++" => "cpp",
        "csharp" | "c#" => "cs",
        "docker" => "dockerfile",
        "jsonc" | "json5" => return "JSONC",
        _ => tag,
    };
    match detect(&format!("fence.{tag}"), "") {
        PLAIN => SYNTAXES
            .find_syntax_by_token(tag)
            .map_or(PLAIN, |syntax| syntax.name.as_str()),
        language => language,
    }
}

#[cfg(test)]
pub(crate) fn spans(filename: &str, text: &str) -> Vec<(Range<usize>, Token)> {
    highlight(detect(filename, text), text)
}

pub(crate) fn highlight(language: &str, text: &str) -> Vec<(Range<usize>, Token)> {
    let mut result = Vec::new();
    if language == PLAIN {
        return result;
    }
    if syntax::file(language, text, |range, ink| {
        let color = match ink {
            Ink::Keyword => Token::Keyword,
            Ink::Function => Token::Function,
            Ink::Type => Token::Type,
            Ink::String => Token::String,
            Ink::Number => Token::Number,
            Ink::Comment => Token::Comment,
            Ink::Property => Token::Property,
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

fn color(scopes: &[Scope]) -> Option<Token> {
    static COLORS: LazyLock<Vec<(Scope, Token)>> = LazyLock::new(|| {
        [
            ("comment", Token::Comment),
            ("string", Token::String),
            ("constant", Token::Number),
            ("keyword", Token::Keyword),
            ("storage", Token::Keyword),
            ("markup.heading", Token::Keyword),
            ("entity.name.function", Token::Function),
            ("support.function", Token::Function),
            ("variable.function", Token::Function),
            ("entity.name", Token::Type),
            ("support.type", Token::Type),
            ("support.class", Token::Type),
            ("entity.other", Token::Property),
            ("variable", Token::Property),
            ("support", Token::Property),
            ("meta.mapping.key", Token::Property),
            ("markup.raw", Token::String),
            ("markup.inserted", Token::String),
            ("markup.deleted", Token::Fixed(0xff9494)),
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
    colors: &'static [Token],
}

macro_rules! tokens {
    ($($pattern:expr => $color:expr),+ $(,)?) => {{
        static RULES: LazyLock<Rules> = LazyLock::new(|| {
            let pattern = [$(format!("({})", $pattern)),+].join("|");
            let colors: &[Token] = &[$($color),+];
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
            r"//[^\n]*" => Token::Comment,
            BLOCK => Token::Comment,
            QUOTED => Token::String,
            NUMERIC => Token::Number,
        ],
        "Makefile" | "PowerShell" => tokens![
            r"#[^\n]*" => Token::Comment,
            QUOTED => Token::String,
            r"\$\{?\w+\}?|[\w.-]+[:=]" => Token::Property,
            NUMERIC => Token::Number,
            r"\b(?:case|def|done|echo|elif|else|end|esac|export|fi|for|function|if|in|local|printf|require|return|then|until|while)\b" => Token::Keyword,
            r"(?m)^[ \t]*[\w./-]+" => Token::Function,
        ],
        "YAML" | "TOML" | "DotENV" => tokens![
            r"[#;][^\n]*" => Token::Comment,
            QUOTED => Token::String,
            r"(?m)^\[.+\]" => Token::Type,
            BINDING => Token::Property,
            NUMERIC => Token::Number,
        ],
        "HTML" | "CSS" => tokens![
            r"(?s:<!--.*?(?:-->|\z))" => Token::Comment,
            BLOCK => Token::Comment,
            QUOTED => Token::String,
            r"</?[\w:.-]+|[.#][\w-]+" => Token::Type,
            BINDING => Token::Property,
            KEYWORDS => Token::Keyword,
            NUMERIC => Token::Number,
        ],
        "Markdown" => tokens![
            r"(?m)^#{1,6}[ \t]+.*" => Token::Keyword,
            r"(?m)^```.*|`[^`\n]+`" => Token::String,
            r"\[[^\]\n]+\]\([^)\n]*\)" => Token::Function,
            r"\*\*[^*\n]+\*\*" => Token::Property,
        ],
        "Diff" => {
            tokens![r"(?m)^\+.*" => Token::String, r"(?m)^-.*" => Token::Fixed(0xff9494), r"(?m)^@@.*" => Token::Function]
        }
        _ => return None,
    })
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
    assert!(highlighted.iter().any(|(range, color)| {
        *color == Token::Comment && source[range.clone()].contains('雪')
    }));
    assert!(
        highlighted
            .iter()
            .any(|(range, color)| { *color == Token::Number && &source[range.clone()] == "42" })
    );
    assert!(
        highlighted
            .windows(2)
            .all(|pair| pair[0].0.end <= pair[1].0.start)
    );
    assert!(highlight(PLAIN, source).is_empty());
}
