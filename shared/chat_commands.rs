//! Discover on the session host. Only invocation names and descriptions leave it.
use std::{
    collections::BTreeMap,
    env, fs,
    io::Read,
    path::{Path, PathBuf},
};

pub const LIMIT: usize = 256;
const HEADER: u64 = 16 * 1024;
const VISITED: usize = 1024;
const DEPTH: usize = 6;

pub fn claude_home() -> Option<PathBuf> {
    env::var_os("CLAUDE_CONFIG_DIR")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| env::home_dir().map(|h| h.join(".claude")))
}

/// Entries found first win. Claude Code prefers skills over commands and the
/// home folder over the project.
pub fn discover(program: &str, cwd: Option<&Path>) -> Vec<(String, String)> {
    let mut scan = Scan::default();
    let home = env::home_dir();
    let project = project_folders(cwd);
    match program {
        "claude" => {
            let roots: Vec<_> = claude_home()
                .into_iter()
                .chain(project.iter().map(|dir| dir.join(".claude")))
                .collect();
            for root in &roots {
                scan.skills(&root.join("skills"), false);
            }
            for root in &roots {
                scan.commands(&root.join("commands"), "/", 0);
            }
        }
        "codex" => {
            for dir in project.iter().copied().chain(home.as_deref()) {
                scan.skills(&dir.join(".agents/skills"), true);
            }
            if let Some(home) = env::var_os("CODEX_HOME")
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .or_else(|| home.map(|h| h.join(".codex")))
            {
                scan.skills(&home.join("skills"), true);
            }
        }
        _ => {}
    }
    scan.items.into_iter().collect()
}

/// The working directory and its parents up to the root of the repository.
fn project_folders(cwd: Option<&Path>) -> Vec<&Path> {
    let Some(cwd) = cwd.filter(|p| p.is_absolute()) else {
        return Vec::new();
    };
    let count = cwd
        .ancestors()
        .position(|dir| dir.join(".git").exists())
        .map_or(1, |n| n + 1);
    cwd.ancestors().take(count).collect()
}

fn safe(c: char) -> bool {
    !c.is_control()
        && !matches!(c, '\u{061c}' | '\u{200e}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

fn valid_part(part: &str) -> bool {
    !part.is_empty()
        && !part.starts_with('.')
        && part
            .chars()
            .all(|c| c.is_alphanumeric() || "-_.".contains(c))
}

pub fn valid(name: &str, detail: &str, codex: bool) -> bool {
    name.len() <= 128
        && detail.chars().count() <= 121
        && detail.chars().all(safe)
        && if codex {
            name.strip_prefix('$').is_some_and(valid_part)
        } else {
            name.strip_prefix('/')
                .is_some_and(|s| s.split(':').all(valid_part))
        }
}

fn scalar(value: &str) -> &str {
    let value = value.trim();
    for q in ['"', '\''] {
        if let Some(rest) = value.strip_prefix(q) {
            let mut chars = rest.char_indices().peekable();
            while let Some((i, c)) = chars.next() {
                if q == '"' && c == '\\' {
                    chars.next();
                } else if c == q {
                    if q == '\'' && chars.next_if(|&(_, c)| c == q).is_some() {
                        continue;
                    }
                    let end = rest[i + 1..].trim_start();
                    if end.is_empty() || end.starts_with('#') {
                        return &rest[..i];
                    }
                    break;
                }
            }
        }
    }
    value.split(" #").next().unwrap().trim()
}

struct Header {
    name: String,
    description: String,
}

/// `None` if the file is not usable or the user cannot call it.
fn header(path: &Path) -> Option<Header> {
    // Skills are often links to a shared folder. A pipe would block here.
    let meta = path.metadata().ok()?;
    if !meta.is_file() || meta.len() > 1024 * 1024 {
        return None;
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .ok()?
        .take(HEADER)
        .read_to_end(&mut bytes)
        .ok()?;
    let text = String::from_utf8_lossy(&bytes);
    let mut lines = text.trim_start_matches('\u{feff}').lines().peekable();
    let (mut name, mut detail) = (String::new(), String::new());
    if lines.next().map(str::trim_end) == Some("---") {
        loop {
            let line = lines.next()?;
            if line.trim_end() == "---" {
                break;
            }
            let Some((key, value)) = line.split_once(':') else {
                continue;
            };
            match key.trim_end() {
                "user-invocable" if scalar(value).eq_ignore_ascii_case("false") => return None,
                "name" => name = scalar(value).to_owned(),
                "description" if value.trim_start().starts_with(['>', '|']) => {
                    while let Some(line) =
                        lines.next_if(|s| s.starts_with([' ', '\t']) || s.trim().is_empty())
                    {
                        detail.push_str(line.trim());
                        detail.push(' ');
                    }
                }
                "description" => detail = scalar(value).to_owned(),
                _ => {}
            }
        }
    }
    let mut chars = detail.trim().chars().filter(|c| safe(*c));
    let mut description: String = chars.by_ref().take(120).collect();
    if chars.next().is_some() {
        description.push('…');
    }
    Some(Header { name, description })
}

#[derive(Default)]
struct Scan {
    items: BTreeMap<String, String>,
    visited: usize,
}

impl Scan {
    /// The names in a folder without hidden entries, or none at the limit.
    fn names(&mut self, dir: &Path) -> Vec<String> {
        let Ok(entries) = fs::read_dir(dir) else {
            return Vec::new();
        };
        let mut names = Vec::new();
        for entry in entries.take(VISITED - self.visited) {
            self.visited += 1;
            if let Some(name) = entry.ok().and_then(|e| e.file_name().into_string().ok())
                && valid_part(&name)
            {
                names.push(name);
            }
        }
        names
    }

    fn skills(&mut self, dir: &Path, codex: bool) {
        for folder in self.names(dir) {
            if let Some(header) = header(&dir.join(&folder).join("SKILL.md")) {
                // Claude Code always accepts the folder. Codex knows only the name.
                let label = if codex {
                    format!("${}", header.name)
                } else {
                    format!("/{folder}")
                };
                self.add(label, header.description, codex);
            }
        }
    }

    fn commands(&mut self, dir: &Path, prefix: &str, depth: usize) {
        for name in self.names(dir) {
            let path = dir.join(&name);
            if path.is_dir() {
                // The depth also ends a loop of links.
                if depth < DEPTH {
                    self.commands(&path, &format!("{prefix}{name}:"), depth + 1);
                }
            } else if let Some(name) = name.strip_suffix(".md")
                && let Some(header) = header(&path)
            {
                self.add(format!("{prefix}{name}"), header.description, false);
            }
        }
    }

    fn add(&mut self, label: String, detail: String, codex: bool) {
        if self.items.len() < LIMIT && valid(&label, &detail, codex) {
            self.items.entry(label).or_insert(detail);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(root: &Path, file: &str, content: &str) {
        let path = root.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    #[test]
    fn only_a_short_header_description_is_visible() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.md");
        let read = |text: &str| {
            fs::write(&path, text).unwrap();
            header(&path).map(|h| h.description)
        };
        let short = read("---\r\ndescription: 'Run: checks'\r\n---\r\nprivate");
        assert_eq!(short.unwrap(), "Run: checks");
        assert_eq!(scalar("'It''s #1' # 'note'"), "It''s #1");
        assert_eq!(scalar(r#""a \" # b" # "note""#), r#"a \" # b"#);
        assert_eq!(read("description: private").unwrap(), "");
        let folded = read("---\ndescription: >-\n  Two\n  lines\nname: x\n---\nprivate");
        assert_eq!(folded.unwrap(), "Two lines");
        let long = format!("---\ndescription: {}\n---\nprivate", "中".repeat(150));
        assert_eq!(read(&long).unwrap(), format!("{}…", "中".repeat(120)));
        let endless = format!("---\ndescription: {}\n---", "a".repeat(HEADER as usize));
        assert_eq!(read(&endless), None);
        let file = fs::File::create(&path).unwrap();
        file.set_len(1024 * 1024 + 1).unwrap();
        assert!(header(&path).is_none());
    }

    #[test]
    fn personal_skills_win_and_commands_use_namespaces() {
        let tmp = tempfile::tempdir().unwrap();
        let (home, project) = (tmp.path().join("home"), tmp.path().join("project"));
        write(
            &home,
            "skills/check/SKILL.md",
            "---\ndescription: user\n---",
        );
        write(&home, "commands/user.md", "body");
        write(&home, "commands/a/b/c/d/e/f/g/deep.md", "body");
        write(
            &project,
            "skills/check/SKILL.md",
            "---\ndescription: project\n---",
        );
        write(
            &project,
            "commands/check.md",
            "---\ndescription: command\n---",
        );
        write(&project, "commands/tools/db/reset.md", "body");
        write(
            &project,
            "skills/private/SKILL.md",
            "---\nuser-invocable: \"false\" # hidden\n---",
        );
        write(
            &project,
            "skills/demo/SKILL.md",
            "---\nname: demo\nuser-invocable: \"false\" # \"private\"\n---",
        );
        let mut scan = Scan::default();
        for root in [&home, &project] {
            scan.skills(&root.join("skills"), false);
        }
        for root in [&home, &project] {
            scan.commands(&root.join("commands"), "/", 0);
        }
        assert_eq!(
            scan.items,
            BTreeMap::from([
                ("/check".into(), "user".into()),
                ("/tools:db:reset".into(), String::new()),
                ("/user".into(), String::new()),
            ])
        );
    }

    #[cfg(unix)]
    #[test]
    fn linked_skills_are_found_and_a_loop_of_links_ends() {
        use std::os::unix::fs::symlink;
        let tmp = tempfile::tempdir().unwrap();
        write(
            tmp.path(),
            "shared/check/SKILL.md",
            "---\ndescription: linked\n---",
        );
        fs::create_dir_all(tmp.path().join("skills")).unwrap();
        symlink(
            tmp.path().join("shared/check"),
            tmp.path().join("skills/check"),
        )
        .unwrap();
        write(tmp.path(), "commands/one.md", "body");
        symlink(
            tmp.path().join("commands"),
            tmp.path().join("commands/again"),
        )
        .unwrap();
        let mut scan = Scan::default();
        scan.skills(&tmp.path().join("skills"), false);
        scan.commands(&tmp.path().join("commands"), "/", 0);
        assert_eq!(scan.items["/check"], "linked");
        assert!(scan.items.contains_key("/again:one") && scan.items.len() < 10);
    }

    #[test]
    fn project_folders_end_at_the_repository() {
        let tmp = tempfile::tempdir().unwrap();
        let (root, sub) = (tmp.path().join("repo"), tmp.path().join("repo/a/b"));
        fs::create_dir_all(&sub).unwrap();
        fs::create_dir(root.join(".git")).unwrap();
        assert_eq!(
            project_folders(Some(&sub)),
            [sub.as_path(), &tmp.path().join("repo/a"), &root]
        );
        assert!(project_folders(Some(Path::new("relative"))).is_empty());
    }

    #[test]
    fn hidden_controls_and_path_separators_cannot_enter_the_draft() {
        for name in [
            "/a\nb",
            "/a\rb",
            "/a\x1b",
            "/a\u{202e}",
            "/a\u{2067}",
            "/a/b",
            "/a b",
            "/..",
            "/a:",
        ] {
            assert!(!valid(name, "", false));
        }
    }

    #[test]
    fn codex_uses_the_name_in_the_file_and_stops_at_the_entry_limit() {
        let tmp = tempfile::tempdir().unwrap();
        write(
            tmp.path(),
            "unnamed/SKILL.md",
            "---\ndescription: Work\n---",
        );
        for n in 0..=LIMIT {
            let text = format!("---\nname: task-{n}\ndescription: Work\n---");
            write(tmp.path(), &format!("folder-{n}/SKILL.md"), &text);
        }
        let mut scan = Scan::default();
        scan.skills(tmp.path(), true);
        assert_eq!(scan.items.len(), LIMIT);
        assert!(scan.items.keys().all(|s| s.starts_with("$task-")));
    }
}
