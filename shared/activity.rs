//! One-line text for tool calls. The launchers and the desktop share it.

/// Up to this many characters of one line reach an event file.
pub const LINE: usize = 160;

/// Name a file inside the current folder without the folder.
pub fn short(path: &str) -> &str {
    std::env::current_dir()
        .ok()
        .and_then(|folder| {
            let inside = std::path::Path::new(path).strip_prefix(folder).ok()?;
            inside.to_str()
        })
        .filter(|path| !path.is_empty())
        .unwrap_or(path)
}

/// Collapse whitespace, drop invisible controls and keep up to `max` characters.
pub fn clip(text: &str, max: usize) -> String {
    let mut out = String::new();
    let mut count = 0;
    let mut gap = false;
    for ch in text.chars() {
        if ch.is_whitespace() {
            gap = count > 0;
            continue;
        }
        if ch.is_control()
            || matches!(ch, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        {
            continue;
        }
        if count + usize::from(gap) >= max {
            // Make room for the mark.
            if count >= max {
                out.pop();
            }
            out.push('…');
            break;
        }
        if std::mem::take(&mut gap) {
            out.push(' ');
            count += 1;
        }
        out.push(ch);
        count += 1;
    }
    out
}

/// Count the added and removed lines of a diff without file headers.
pub fn changes<'a>(lines: impl Iterator<Item = &'a str>) -> (usize, usize) {
    lines.fold((0, 0), |(added, removed), line| {
        (
            added + usize::from(line.starts_with('+')),
            removed + usize::from(line.starts_with('-')),
        )
    })
}
