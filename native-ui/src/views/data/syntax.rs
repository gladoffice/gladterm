//! File coloring runs off the UI thread, on UTF-8 bytes before GPUI shapes them.
use super::Row;
use crate::worker::rich::{Ink, syntax};
use regex::Regex;
use std::{ops::Range, sync::LazyLock};

const KEYWORD: u32 = 0xd4adff;
const FUNCTION: u32 = 0x88c8ff;
const TYPE: u32 = 0x72e0ce;
const STRING: u32 = 0xb9df91;
const NUMBER: u32 = 0xffc18c;
const COMMENT: u32 = 0x91a3ba;
const PROPERTY: u32 = 0xffdd9d;

pub(crate) fn spans(filename: &str, text: &str) -> Vec<(Range<usize>, u32)> {
    let name = filename.to_ascii_lowercase();
    let mut tag = name.rsplit('.').next().unwrap();
    if name.starts_with(".env.") || name.starts_with("dockerfile.") {
        tag = name.split('.').find(|s| !s.is_empty()).unwrap();
    } else if let Some(first) = text.strip_prefix("#!") {
        for word in first.lines().next().unwrap_or("").split_ascii_whitespace() {
            match word.rsplit('/').next().unwrap() {
                "python" | "python3" => tag = "py",
                "node" | "nodejs" => tag = "js",
                "ruby" => tag = "rb",
                "sh" | "bash" | "zsh" | "fish" => tag = "sh",
                _ => continue,
            }
            break;
        }
    }
    let mut result = Vec::new();
    if syntax::file(tag, text, |range, ink| {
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
    if let Some(rules) = rules(tag) {
        for token in rules.pattern.captures_iter(text) {
            let group = token.iter().skip(1).position(|m| m.is_some()).unwrap();
            result.push((token.get(0).unwrap().range(), rules.colors[group]));
        }
    }
    result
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
const IDENT: &str = r"\b[A-Za-z_]\w*\(";
const BINDING: &str = r"[\w.-]+[ \t]*[:=]";
const KEYWORDS: &str = concat!(
    r"\b(?:abstract|as|async|await|break|case|catch|class|const|continue|default|defer|delete|do|",
    r"else|enum|export|extends|final|for|from|func|fun|function|go|if|implements|import|in|inline|",
    r"interface|is|let|match|namespace|new|of|package|private|protected|public|return|static|struct|",
    r"switch|template|this|throw|throws|try|type|typedef|typeof|union|using|val|var|while|yield)\b"
);

fn rules(tag: &str) -> Option<&'static Rules> {
    Some(match tag {
        "ts" | "tsx" | "cts" | "mts" | "go" | "c" | "h" | "cc" | "cpp" | "hpp" | "cxx" | "cs"
        | "m" | "mm" | "java" | "kt" | "kts" | "swift" | "scala" | "dart" | "php" | "zig"
        | "jsonc" | "json5" | "proto" | "groovy" => tokens![
            r"//[^\n]*|(?m:^\s*#\w+)" => COMMENT,
            BLOCK => COMMENT,
            QUOTED => STRING,
            NUMERIC => NUMBER,
            KEYWORDS => KEYWORD,
            r"\b(?:bool|boolean|char|double|float|int|long|number|short|string|void|[A-Z]\w*)\b" => TYPE,
            IDENT => FUNCTION,
        ],
        "sh" | "bash" | "zsh" | "fish" | "bashrc" | "zshrc" | "profile" | "bash_profile"
        | "ps1" | "makefile" | "mk" | "dockerfile" | "rb" | "pl" | "r" | "cmake" => tokens![
            r"#[^\n]*" => COMMENT,
            QUOTED => STRING,
            r"\$\{?\w+\}?|[\w.-]+[:=]" => PROPERTY,
            NUMERIC => NUMBER,
            r"\b(?:case|def|done|echo|elif|else|end|esac|export|fi|for|function|if|in|local|printf|require|return|then|until|while)\b" => KEYWORD,
            r"(?m)^[ \t]*[\w./-]+" => FUNCTION,
        ],
        "yaml" | "yml" | "toml" | "ini" | "cfg" | "conf" | "env" | "properties"
        | "editorconfig" | "lock" | "gitconfig" => tokens![
            r"[#;][^\n]*" => COMMENT,
            QUOTED => STRING,
            r"(?m)^\[.+\]" => TYPE,
            BINDING => PROPERTY,
            NUMERIC => NUMBER,
        ],
        "html" | "htm" | "xml" | "svg" | "xhtml" | "vue" | "svelte" | "astro" | "css" | "scss"
        | "less" => tokens![
            r"(?s:<!--.*?(?:-->|\z))" => COMMENT,
            BLOCK => COMMENT,
            QUOTED => STRING,
            r"</?[\w:.-]+|[.#][\w-]+" => TYPE,
            BINDING => PROPERTY,
            KEYWORDS => KEYWORD,
            NUMERIC => NUMBER,
        ],
        "sql" | "lua" => tokens![
            r"--[^\n]*" => COMMENT,
            BLOCK => COMMENT,
            QUOTED => STRING,
            NUMERIC => NUMBER,
            r"(?i)\b(?:add|alter|and|as|begin|by|case|create|delete|distinct|do|drop|else|elseif|end|for|from|function|group|having|if|in|index|inner|insert|into|is|join|left|like|limit|local|not|null|on|or|order|return|right|select|set|table|then|union|update|values|when|where|while|with)\b" => KEYWORD,
            IDENT => FUNCTION,
        ],
        "md" | "markdown" | "mdx" | "rst" => tokens![
            r"(?m)^#{1,6}[ \t]+.*" => KEYWORD,
            r"(?m)^```.*|`[^`\n]+`" => STRING,
            r"\[[^\]\n]+\]\([^)\n]*\)" => FUNCTION,
            r"\*\*[^*\n]+\*\*" => PROPERTY,
        ],
        "patch" | "diff" => {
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
