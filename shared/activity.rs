//! One-line text for tool calls. The Codex launcher and the desktop share it.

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
