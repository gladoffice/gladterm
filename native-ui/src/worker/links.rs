//! Recognize visible URLs and file references without filesystem access.
//! A match is a copy range. The UI resolves a local file only on demand.
use super::{Link, MAX_LINKS};
use std::{borrow::Cow, ops::Range};

/// The part behind a drive such as `C:` in a complete path of Windows.
pub(crate) fn after_drive(path: &str) -> &str {
    match path.as_bytes() {
        [letter, b':', b'\\' | b'/', ..] if cfg!(windows) && letter.is_ascii_alphabetic() => {
            &path[2..]
        }
        _ => path,
    }
}

/// Both grid diagnostics and Chat use one-based lines and zero-based columns.
pub(crate) fn location_suffix(text: &str) -> Option<(&str, usize, usize)> {
    let rest = after_drive(text);
    let (path, line, column) = suffix(rest)?;
    Some((&text[..text.len() - rest.len() + path.len()], line, column))
}

fn suffix(text: &str) -> Option<(&str, usize, usize)> {
    fn positive(s: &str) -> Option<usize> {
        if !s.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        s.parse().ok().filter(|&n| n > 0)
    }
    if let Some((path, range)) = text.rsplit_once("#L") {
        let line = match range.split_once("-L") {
            Some((start, end)) => {
                let start = positive(start)?;
                (positive(end)? >= start).then_some(start)?
            }
            None => positive(range)?,
        };
        return Some((path, line, 0));
    }
    let (prefix, value) = text.rsplit_once(':')?;
    let n = positive(value)?;
    match prefix.rsplit_once(':') {
        Some((path, line)) => Some((path, positive(line)?, n - 1)),
        None => Some((prefix, n, 0)),
    }
}

// Bare names require a familiar file extension. Arbitrary suffixes would
// turn domain names, decimal numbers and punctuation in prose into buttons.
const NAMES: &[&str] = &["Makefile", "Dockerfile", "README", "LICENSE"];

fn file_name(name: &str) -> bool {
    if NAMES.contains(&name)
        || matches!(
            name,
            ".gitignore" | ".env" | ".editorconfig" | ".bashrc" | ".zshrc"
        )
    {
        return true;
    }
    const EXTENSIONS: &[&str] = &[
        "md", "mdx", "txt", "rst", "pdf", "log", "csv", "tsv", "rs", "go", "py", "rb", "lua",
        "php", "java", "kt", "swift", "c", "cpp", "cc", "cs", "h", "hpp", "sh", "bash", "zsh",
        "sql", "js", "mjs", "cjs", "jsx", "ts", "tsx", "vue", "svelte", "astro", "html", "css",
        "scss", "svg", "png", "jpg", "jpeg", "webp", "toml", "yaml", "yml", "ini", "conf", "json",
        "jsonc", "jsonl", "xml", "lock", "diff", "patch", "nix",
    ];
    has_extension(name, EXTENSIONS) || archive(name)
}

/// Whether a path ends like an archive, which Files shows better than Editor.
pub(crate) fn archive(path: &str) -> bool {
    has_extension(
        path,
        &["zip", "tar", "gz", "tgz", "bz2", "xz", "zst", "7z", "rar"],
    )
}

fn has_extension(name: &str, extensions: &[&str]) -> bool {
    name.rsplit_once('.').is_some_and(|(stem, ext)| {
        !stem.is_empty() && extensions.iter().any(|e| e.eq_ignore_ascii_case(ext))
    })
}

/// The file that a link in Chat opens, with its position. The link is a path or
/// a `file://` address.
pub(crate) fn chat_file(text: &str) -> Option<(Cow<'_, str>, usize, usize)> {
    if text.starts_with(FILE) {
        return file_address(text, Side::Local);
    }
    let (path, line, column) = chat_path(text)?;
    Some((path.into(), line, column))
}

/// The `file://` address in `text` that has the character `at`.
pub(crate) fn address_at(text: &str, at: usize, side: Side) -> Option<String> {
    let links = detect(text, side).into_iter().map(|link| link.bounds());
    let (start, end) = links.into_iter().find(|&(a, b)| (a..b).contains(&at))?;
    let link: String = text.chars().skip(start).take(end - start).collect();
    link.starts_with(FILE).then_some(link)
}

pub(crate) const FILE: &str = "file://";

/// The computer whose files an address names.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Side {
    Local,
    /// The host of an SSH terminal. Its paths are those of Unix.
    Host,
}

/// The decoded path of a `file://` address without the name of another computer. A position such as
/// `:12`, `:12:4` or `#L12` can follow it.
pub(crate) fn file_address(address: &str, side: Side) -> Option<(Cow<'_, str>, usize, usize)> {
    let rest = address.strip_prefix(FILE)?;
    let (host, _) = rest.split_once('/')?;
    let same = match side {
        Side::Local => gladterm_control::is_this_computer(host),
        Side::Host => host.is_empty() || host.eq_ignore_ascii_case("localhost"),
    };
    if !same {
        return None;
    }
    let windows = cfg!(windows) && side == Side::Local;
    // Windows has the drive behind the slash: `file:///C:/src/main.rs`.
    let path = &rest[host.len() + usize::from(windows)..];
    let (path, line, column) = location_suffix(path).unwrap_or((path, 1, 0));
    let escape = |s: &str| {
        let digits = s.as_bytes().get(..2);
        digits.is_some_and(|d| d.iter().all(u8::is_ascii_hexdigit))
    };
    // Only the drive has a colon that is not escaped.
    if after_drive(path).contains([':', '?', '#']) || !path.split('%').skip(1).all(escape) {
        return None;
    }
    let path = percent_encoding::percent_decode_str(path)
        .decode_utf8()
        .ok()?;
    let inside = after_drive(&path);
    // On Windows, `a.txt:b` is a hidden part of a file.
    if windows && (inside.len() == path.len() || inside.contains(NO_NAME))
        || !sound(inside)
        || inside.ends_with('/') && (line, column) != (1, 0)
    {
        return None;
    }
    Some((path, line, column))
}

pub(super) fn chat_path(text: &str) -> Option<(&str, usize, usize)> {
    if !cfg!(windows) {
        return named_file(text);
    }
    // The same rules apply to `C:\src\main.rs`. A single backslash at the start
    // is more often an escape than a path.
    let rest = after_drive(text);
    if rest.len() == text.len() && text.starts_with('\\') {
        return None;
    }
    let slashes = rest.replace('\\', "/");
    let (path, line, column) = named_file(&slashes)?;
    Some((&text[..text.len() - rest.len() + path.len()], line, column))
}

fn file_part(path: &str) -> &str {
    let path = path.trim_end_matches('/');
    path.rsplit_once('/').map_or(path, |(_, name)| name)
}

/// Characters that no name on Windows has. In plain text they end a path.
const NO_NAME: [char; 8] = [':', '?', '|', '*', '<', '>', '"', '\\'];

/// Whether a path is safe to show as a link and has the name of a file.
fn sound(path: &str) -> bool {
    !(path.contains("//")
        || path.contains(|c: char| c.is_control() || crate::chat::form::hidden(c))
        || path.split('/').any(|p| p.trim() != p))
        && file_part(path).chars().any(char::is_alphanumeric)
}

fn named_file(text: &str) -> Option<(&str, usize, usize)> {
    let (path, line, column) = if text.contains([':', '#']) {
        location_suffix(text)?
    } else {
        (text, 1, 0)
    };
    if matches!(text, "./" | "../" | "~/") {
        return Some((path, line, column));
    }
    if path.ends_with('/') && text != path {
        return None;
    }
    let name = file_part(path);
    if !sound(path)
        || path.contains(NO_NAME)
        || path.contains(['#', '=', '`'])
        || name.ends_with(['.', ',', ';', '!', '。', '，', '；', '！', '？'])
    {
        return None;
    }
    let explicit = path.starts_with("./") || path.starts_with("../") || path.starts_with("~/");
    // Exclude and/or, dates, bare domains and slash commands such as /model.
    let nested = path.split('/').nth(2).is_some() && path.chars().any(char::is_alphabetic);
    let qualified =
        path.contains('/') && name.contains('.') && name.chars().any(char::is_alphabetic);
    let root_dir = matches!(
        path,
        "/tmp" | "/etc" | "/usr" | "/var" | "/bin" | "/home" | "/opt" | "/root" | "/dev" | "/proc"
    );
    if !(explicit || nested || qualified || root_dir || file_name(name)) {
        return None;
    }
    Some((path, line, column))
}

fn end_quote(c: char) -> Option<char> {
    match c {
        '"' | '\'' | '`' => Some(c),
        '<' => Some('>'),
        '“' => Some('”'),
        '‘' => Some('’'),
        _ => None,
    }
}

/// Chinese, Japanese and Korean text with its punctuation. It has no spaces, so
/// it touches the names in it.
pub(super) fn is_cjk(c: char) -> bool {
    matches!(c, '\u{1100}'..='\u{11ff}' | '\u{2e80}'..='\u{a4cf}' | '\u{ac00}'..='\u{d7ff}'
        | '\u{f900}'..='\u{faff}' | '\u{fe30}'..='\u{fe4f}' | '\u{ff00}'..='\u{ffef}'
        | '\u{20000}'..='\u{3ffff}')
}

fn separator(c: char) -> bool {
    c.is_whitespace() || is_cjk(c) || "\"'`*<>()[]{}|,;“”‘’".contains(c)
}

/// Whether quotes hold a path and not a sentence that names one. Code and
/// complete paths can have Chinese names.
fn quoted_path(quote: char, text: &str) -> bool {
    let named = quote == '`'
        || !text.contains(is_cjk)
        || ["/", "./", "../", "~/"].iter().any(|s| text.starts_with(s))
        || after_drive(text).len() < text.len();
    named && chat_path(text).is_some()
}

fn paths(text: &str, base: usize, ranges: &mut Vec<Range<usize>>) {
    let mut at = 0;
    while at < text.len() && ranges.len() < MAX_LINKS {
        let tail = &text[at..];
        let first = tail.chars().next().unwrap();
        if separator(first) {
            at += first.len_utf8();
            if let Some(close) = end_quote(first)
                && let Some(n) = text[at..].find([first, close])
                && text[at + n..].starts_with(close)
                && quoted_path(first, &text[at..at + n])
            {
                ranges.push(base + at..base + at + n);
                at += n + close.len_utf8();
            } else if first == '(' && text[..at].ends_with("](") {
                // The address of a Markdown link is one path, also with names
                // that would end it in prose.
                if let Some(path) = destination(&text[at..])
                    && chat_path(&text[at..][path.clone()]).is_some()
                {
                    ranges.push(base + at + path.start..base + at + path.end);
                    at += path.end;
                }
            }
            continue;
        }
        let n = tail.find(separator).unwrap_or(tail.len());
        let token = tail[..n].trim_end_matches(['.', ':', '!', '?']);
        let inner = token.strip_prefix('_').and_then(|s| s.strip_suffix('_'));
        let word = inner.unwrap_or(token);
        // The rest of a path with a Chinese folder would name another file.
        let before = text[..at].trim_end_matches(is_cjk);
        let rest = token.starts_with('/') && before.len() < at && before.ends_with('/');
        if !rest && chat_path(word).is_some() {
            let start = base + at + usize::from(inner.is_some());
            ranges.push(start..start + word.len());
        }
        at += n;
    }
}

/// The address at the start of the brackets of a Markdown link.
fn destination(tail: &str) -> Option<Range<usize>> {
    if let Some(inner) = tail.strip_prefix('<') {
        let n = inner.find(['<', '>'])?;
        return inner[n..].starts_with('>').then_some(1..1 + n);
    }
    let n = url_end(tail, true, false);
    let title = tail[n..].trim_start();
    let titled = title.len() < tail.len() - n && title.starts_with(['"', '\'']);
    (titled || title.starts_with(')')).then_some(0..n)
}

#[test]
fn broken_links_do_not_look_at_the_same_text_again_and_again() {
    for part in [
        "](",
        "](<",
        "](a",
        "file://",
        "file:///a|",
        "](file:///a",
        "`file:///a ",
        "\"file:///a(",
    ] {
        let text = part.repeat(20_000) + ".rs";
        let start = std::time::Instant::now();
        assert!(detect(&text, Side::Local).len() <= MAX_LINKS);
        assert!(start.elapsed().as_secs() < 5, "{part}");
    }
}

/// Markdown allows no more brackets inside of each other. This also bounds how
/// often broken links can make the program look at the same text.
const MAX_DEPTH: usize = 32;

// URL destinations in Markdown keep every literal character, including a
// final question mark. Plain URLs omit sentence punctuation and unmatched ')'.
// They end at Chinese text, unless `code` marks where they end.
fn url_end(tail: &str, markdown: bool, code: bool) -> usize {
    let mut depth = 0;
    let end = tail
        .find(|c: char| match c {
            '(' => {
                depth += 1;
                depth > MAX_DEPTH
            }
            ')' if depth > 0 => {
                depth -= 1;
                false
            }
            ')' | '<' | '>' => true,
            '"' | '\'' | '`' | '”' | '’' if !markdown => true,
            _ => c.is_whitespace() || !markdown && !code && is_cjk(c),
        })
        .unwrap_or(tail.len());
    if markdown && tail[end..].starts_with(')') {
        end
    } else {
        tail[..end]
            .trim_end_matches(['.', ',', ';', ':', '!', '?', ']', '*', '('])
            .len()
    }
}

/// The `file://` address at the start of `tail`, and where the text after it goes
/// on. An address that opens nothing must not show a part of it as a path.
fn file_range(before: &str, tail: &str, side: Side) -> (Option<Range<usize>>, usize) {
    let opens = |range: &Range<usize>| file_address(&tail[range.clone()], side).is_some();
    let all = url_end(tail, false, true);
    let found = if before.ends_with("](") {
        destination(tail)
    } else if let Some(quote) = before.chars().next_back()
        && let Some(close) = end_quote(quote)
        && let Some(n) = tail.find([quote, close])
        && tail[n..].starts_with(close)
        && (matches!(quote, '`' | '<') || !tail[..n].contains(char::is_whitespace))
    {
        Some(0..n)
    } else {
        let end = url_end(tail, false, false);
        let end = tail[..end].find('|').unwrap_or(end);
        // A Chinese name that goes on would be cut to the name of another file.
        let rest = tail[end..].trim_start_matches(['.', ',', ';', ':', '!', '?', '(']);
        let cut = rest.starts_with(|c: char| is_cjk(c) && c.is_alphanumeric());
        (!cut).then_some(0..end)
    };
    let found = found.filter(opens);
    let end = found.as_ref().map_or(all, |range| range.end);
    (found, end.max(FILE.len()))
}

pub(crate) fn detect(text: &str, side: Side) -> Vec<Link> {
    if !text.contains(['/', '.', '\\']) && !NAMES.iter().any(|&name| text.contains(name)) {
        return Vec::new();
    }
    let mut ranges = Vec::new();
    let mut start = 0;
    // Scan URL-free intervals for paths so a URI can never expose its path
    // or query as a second, overlapping control.
    let mut cursor = 0;
    while ranges.len() < MAX_LINKS
        && let Some(colon) = text[cursor..].find("://")
    {
        let colon = cursor + colon;
        let scheme = ["https", "http", "file"].into_iter().find(|scheme| {
            let Some(before) = text[start..colon].strip_suffix(scheme) else {
                return false;
            };
            // `profile://` is another scheme.
            *scheme != "file"
                || !before.ends_with(|c: char| c.is_ascii_alphanumeric() || "+-.".contains(c))
        });
        let Some(scheme) = scheme else {
            cursor = colon + 3;
            continue;
        };
        let at = colon - scheme.len();
        let tail = &text[at..];
        paths(&text[start..at], start, &mut ranges);
        let before = &text[..at];
        if scheme == "file" {
            let (found, end) = file_range(before, tail, side);
            if ranges.len() < MAX_LINKS
                && let Some(range) = found
            {
                ranges.push(at + range.start..at + range.end);
            }
            cursor = at + end;
            start = cursor;
            continue;
        }
        cursor = at + url_end(tail, before.ends_with("]("), before.ends_with(['`', '<']));
        // An address with hidden characters would read as another one.
        let address = &text[at..cursor];
        if ranges.len() < MAX_LINKS
            && !address.ends_with("://")
            && !address.contains(crate::chat::form::hidden)
        {
            ranges.push(at..cursor);
        }
        start = cursor;
    }
    paths(&text[start..], start, &mut ranges);
    if ranges.is_empty() || text.is_ascii() {
        return ranges
            .into_iter()
            .map(|r| Link::Copy(r.start, r.end))
            .collect();
    }
    let edges = crate::rules::boundaries(text);
    let scalar = |byte| {
        edges
            .binary_search_by_key(&byte, |p| p.0)
            .ok()
            .map(|i| edges[i].1)
    };
    ranges
        .into_iter()
        .filter_map(|r| Some(Link::Copy(scalar(r.start)?, scalar(r.end)?)))
        .collect()
}
