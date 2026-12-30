//! Reads the source of the desktop and finds elements that a screen reader or
//! the keyboard would miss. It only looks at chains that start with a plain
//! `div()`: helpers such as `button` give the role and the name themselves.
use std::{fs, path::Path};

/// Clicks that only repeat something with a name of its own.
const MOUSE_ONLY: [(&str, &str); 4] = [
    // The field below the text takes the keyboard.
    ("chat_view/form.rs", "form-text"),
    // The arrow in front of the summary is the button.
    ("views/markdown/blocks.rs", "summary"),
    // The view menu has the columns, and their widths are a matter of looks.
    ("views/explorer.rs", "edge"),
    // The play button below the picture does the same.
    ("views/player.rs", "video"),
];

/// Replace comments and the content of strings by blanks of the same length.
fn blank(source: &str) -> Vec<u8> {
    let mut out = source.as_bytes().to_vec();
    let mut at = 0;
    while at < out.len() {
        let rest = &source.as_bytes()[at..];
        let hashes = rest.iter().skip(1).take_while(|b| **b == b'#').count();
        let find = |mark: &str, from: usize| {
            let found = rest[from..]
                .windows(mark.len())
                .position(|w| w == mark.as_bytes());
            found.map_or(rest.len(), |i| from + i + mark.len())
        };
        let word = at > 0 && is_word(out[at - 1]);
        let len = match rest {
            [b'/', b'/', ..] => find("\n", 0) - 1,
            [b'/', b'*', ..] => find("*/", 2),
            [b'r', ..] if !word && rest.get(1 + hashes) == Some(&b'"') => {
                find(&format!("\"{}", "#".repeat(hashes)), 2 + hashes)
            }
            [b'"', ..] => {
                let mut end = 1;
                while end < rest.len() && rest[end] != b'"' {
                    end += 1 + usize::from(rest[end] == b'\\');
                }
                end + 1
            }
            [b'\'', b'\\', _, ..] => find("'", 3),
            [b'\'', _, b'\'', ..] => 3,
            _ => {
                at += 1;
                continue;
            }
        };
        let end = (at + len.max(1)).min(out.len());
        out[at..end].fill(b' ');
        at = end;
    }
    out
}

/// The end of the brackets that open at `at`.
fn closed(code: &[u8], at: usize) -> usize {
    let mut depth = 0;
    for (i, byte) in code.iter().enumerate().skip(at) {
        match byte {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => {
                depth -= 1;
                if depth == 0 {
                    return i + 1;
                }
            }
            _ => {}
        }
    }
    code.len()
}

fn is_word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

/// Add the calls of the chain that goes on at `at`, and return its end. What
/// belongs to children and to the closures of events does not count. A call that
/// depends on a condition starts with a question mark.
fn chain(code: &[u8], mut at: usize, found: &mut Vec<String>) -> usize {
    loop {
        let end = at;
        while code.get(at).is_some_and(u8::is_ascii_whitespace) {
            at += 1;
        }
        if code.get(at) != Some(&b'.') {
            return end;
        }
        at += 1;
        let name = code[at..].iter().take_while(|b| is_word(**b)).count();
        let name = String::from_utf8_lossy(&code[at..at + name]).into_owned();
        at += name.len();
        if code.get(at) != Some(&b'(') {
            continue;
        }
        let end = closed(code, at);
        let sometimes = matches!(&*name, "when" | "when_some" | "when_else");
        if sometimes || name == "map" {
            let mut inner = vec![];
            closure(&code[at..end], &mut inner);
            let mark = |name: String| match sometimes && !name.starts_with('?') {
                true => format!("?{name}"),
                false => name,
            };
            found.extend(inner.into_iter().map(mark));
        }
        found.push(name);
        at = end;
    }
}

/// Add the calls that a closure makes on its element.
fn closure(code: &[u8], found: &mut Vec<String>) {
    let mut at = 0;
    while at < code.len() {
        if starts(code, at) {
            at = chain(code, at + 5, &mut vec![]);
        } else if code[at] == b'.' {
            at = chain(code, at, found).max(at + 1);
        } else {
            at += 1;
        }
    }
}

/// `row()` is a `div()` in several files.
fn starts(code: &[u8], at: usize) -> bool {
    let plain = ["div()", "row()"];
    let word = at > 0 && (is_word(code[at - 1]) || code[at - 1] == b'.');
    !word
        && plain
            .iter()
            .any(|name| code[at..].starts_with(name.as_bytes()))
}

/// The calls on the element at `start`, and those on the variable that keeps it.
fn calls(code: &[u8], start: usize) -> Vec<String> {
    let mut found = vec![];
    let mut at = chain(code, start + 5, &mut found);
    let before = String::from_utf8_lossy(&code[..start]);
    let variable = before.trim_end().strip_suffix('=').and_then(|line| {
        let line = &line[line.rfind([';', '{', '}']).map_or(0, |i| i + 1)..];
        let name = line.trim().strip_prefix("let ")?;
        Some(name.trim_start_matches("mut ").to_owned())
    });
    let Some(variable) = variable.filter(|name| name.bytes().all(is_word)) else {
        return found;
    };
    let mut depth = 0;
    while at < code.len() && depth >= 0 {
        match code[at] {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth -= 1,
            _ => {}
        }
        let end = at + variable.len();
        if code[at..].starts_with(variable.as_bytes())
            && !is_word(code[at - 1])
            && code[at - 1] != b'.'
            && !code.get(end).copied().is_some_and(is_word)
        {
            // A closure has its own variable of this name.
            if code[at - 1] == b'|' {
                let inner = depth;
                while at < code.len() && depth >= inner {
                    match code[at] {
                        b'(' | b'[' | b'{' => depth += 1,
                        b')' | b']' | b'}' => depth -= 1,
                        _ => {}
                    }
                    at += 1;
                }
                continue;
            }
            // The variable has another value from here on.
            if String::from_utf8_lossy(&code[..at])
                .trim_end()
                .ends_with("let")
            {
                break;
            }
            at = chain(code, end, &mut found).max(end);
        } else {
            at += 1;
        }
    }
    found
}

/// What is wrong with the elements of a file.
fn problems(file: &str, source: &str) -> Vec<String> {
    let code = blank(source);
    let mut found = vec![];
    for start in 0..code.len() {
        if !starts(&code, start) {
            continue;
        }
        let calls = calls(&code, start);
        let always = |name: &&str| calls.iter().any(|call| call == name);
        let ever = |name: &&str| {
            calls
                .iter()
                .any(|call| call.trim_start_matches('?') == *name)
        };
        let roles = ["role", "spoken"];
        let names = ["aria_label", "aria_labelled_by", "spoken"];
        // A click that is always there needs a role that is always there.
        let described = match always(&"on_click") {
            true => roles.iter().any(always) && names.iter().any(always),
            false => roles.iter().any(ever) && names.iter().any(ever),
        };
        let problem = if ever(&"on_click") && !described {
            "takes clicks and needs a role and a name"
        } else if ever(&"aria_label") && !roles.iter().any(ever) {
            "has a name that nobody hears without a role"
        } else {
            continue;
        };
        let id = source[start + 5..].trim_start().trim_start_matches(".id(");
        let id = id.trim_start_matches('(');
        let known =
            |(path, name): &(&str, &str)| *path == file && id.starts_with(&format!("\"{name}\""));
        if !MOUSE_ONLY.iter().any(known) {
            let line = source[..start].matches('\n').count() + 1;
            found.push(format!("{file}:{line}: this element {problem}"));
        }
    }
    found
}

fn read(root: &Path, folder: &Path, found: &mut Vec<String>) {
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            read(root, &path, found);
        } else if path.extension().is_some_and(|kind| kind == "rs") {
            let file = path.strip_prefix(root).unwrap().to_str().unwrap();
            let file = file.replace('\\', "/");
            found.extend(problems(&file, &fs::read_to_string(&path).unwrap()));
        }
    }
}

#[test]
fn every_clickable_element_has_a_role_and_a_name() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut found = vec![];
    read(&root, &root, &mut found);
    assert!(found.is_empty(), "{}", found.join("\n"));
}

#[test]
fn the_check_sees_missing_names_and_no_others() {
    let problems = |source: &str| problems("a.rs", source).len();
    assert_eq!(problems("div().id(1).on_click(f)"), 1);
    assert_eq!(problems("div().role(Role::Button).on_click(f)"), 1);
    assert_eq!(problems("div().id(1).aria_label(\"Close\")"), 1);
    // The name of a child does not count.
    assert_eq!(problems("div().child(text().spoken(a)).on_click(f)"), 1);
    assert_eq!(problems("div().id(1).spoken(a).on_click(f)"), 0);
    assert_eq!(problems("div().said_when(a, b).on_click(f)"), 1);
    let sometimes = "d.role(b).aria_label(c)";
    assert_eq!(
        problems(&format!("div().when(a, |d| {sometimes}).on_click(f)")),
        1
    );
    assert_eq!(
        problems(&format!("div().when(a, |d| {sometimes}.on_click(f))")),
        0
    );
    assert_eq!(
        problems(&format!("div().map(|d| {sometimes}).on_click(f)")),
        0
    );
    assert_eq!(problems("let mut a = row().id(1);\na = a.on_click(f);"), 1);
    assert_eq!(problems("let a = div().id(1);\na.spoken(b).on_click(f)"), 0);
    assert_eq!(
        problems("let a = div();\nlet a = button(b);\na.on_click(f)"),
        0
    );
    assert_eq!(
        problems("div().when(a, |d| d.child(button(b).on_click(f)))"),
        0
    );
    assert_eq!(
        problems("let a = div();\nb(a).when(c, |a| a.on_click(f))"),
        0
    );
    assert_eq!(
        problems("// div().on_click(f)\nlet a = \"div().on_click(f)\";"),
        0
    );
    assert_eq!(
        problems("div().on_mouse_down(f).child(button(a).on_click(f))"),
        0
    );
}
