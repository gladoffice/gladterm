//! A folder as text for the clipboard, in the order Files lists it. Entries
//! that Git ignores stay out, so build output does not bury the project.
use super::{Views, msg, order::NameKey, tr};
use crate::platform::process::{CancelOnDrop, cancelable, load_canceled};
use gpui::{ClipboardItem, Context, prelude::*};
use ignore::WalkBuilder;
use std::{
    io,
    path::{Path, PathBuf},
};

const ENTRIES: usize = 20_000;
const DEPTH: usize = 64;

struct Outline {
    text: String,
    entries: usize,
    limit: usize,
    truncated: bool,
}

struct Child {
    path: PathBuf,
    is_dir: bool,
    is_link: bool,
}

fn children(folder: &Path, repository: bool) -> io::Result<Vec<Child>> {
    crate::platform::files::check_rules(folder, true, false)?;
    let mut rows = Vec::new();
    // Files shows hidden entries. Outside a repository, rules of the folders
    // themselves still apply. Inside one, rules above it do not.
    let walk = WalkBuilder::new(folder)
        .max_depth(Some(1))
        .hidden(false)
        .ignore(false)
        .require_git(repository)
        .filter_entry(|entry| entry.file_name() != ".git")
        .build();
    for entry in walk {
        if load_canceled() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let entry = entry.map_err(|e| {
            let text = e.to_string();
            e.into_io_error().unwrap_or_else(|| io::Error::other(text))
        })?;
        let Some(kind) = entry.file_type().filter(|_| entry.depth() > 0) else {
            continue;
        };
        // Like Files, skip pipes, sockets and devices.
        if kind.is_dir() || kind.is_file() || kind.is_symlink() {
            rows.push(Child {
                path: entry.into_path(),
                is_dir: kind.is_dir(),
                is_link: kind.is_symlink(),
            });
        }
    }
    rows.sort_by_cached_key(|row| (!row.is_dir, NameKey::new(&row.path)));
    Ok(rows)
}

/// Unlike `display_path`, this is for the clipboard and keeps all other text.
fn printable(path: &Path) -> String {
    path.to_string_lossy().replace(char::is_control, "�")
}

fn name(path: &Path) -> String {
    printable(Path::new(path.file_name().unwrap_or(path.as_os_str())))
}

impl Outline {
    fn new(folder: &Path, limit: usize) -> io::Result<Self> {
        let mut text = name(folder);
        if !text.ends_with('/') {
            text.push('/');
        }
        let mut outline = Self {
            text,
            entries: 0,
            limit,
            truncated: false,
        };
        let repository = folder.ancestors().any(|dir| dir.join(".git").exists());
        let rows = children(folder, repository)?;
        outline.append(&rows, &mut String::new(), 1, repository)?;
        if outline.truncated {
            outline.text.push('\n');
            outline.text.push_str(&msg(
                "The list stops at {} entries and {} levels of folders.",
                &[&limit, &DEPTH],
            ));
        }
        Ok(outline)
    }

    fn append(
        &mut self,
        rows: &[Child],
        prefix: &mut String,
        depth: usize,
        repository: bool,
    ) -> io::Result<()> {
        for (i, row) in rows.iter().enumerate() {
            if self.entries == self.limit {
                self.truncated = true;
                return Ok(());
            }
            self.entries += 1;
            let last = i + 1 == rows.len();
            self.text.push('\n');
            self.text.push_str(prefix);
            self.text.push_str(if last { "└── " } else { "├── " });
            self.text.push_str(&name(&row.path));
            if row.is_link {
                self.text.push_str(" -> ");
                match std::fs::read_link(&row.path) {
                    Ok(target) => self.text.push_str(&printable(&target)),
                    Err(error) => self.text.push_str(&format!("[{error}]")),
                }
            }
            if !row.is_dir {
                continue;
            }
            self.text.push('/');
            let repository = repository || row.path.join(".git").exists();
            let rows = match children(&row.path, repository) {
                Ok(rows) => rows,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => return Err(error),
                Err(error) => {
                    self.text.push_str(&format!(" [{error}]"));
                    continue;
                }
            };
            if depth == DEPTH {
                self.truncated |= !rows.is_empty();
                continue;
            }
            let parent = prefix.len();
            prefix.push_str(if last { "    " } else { "│   " });
            self.append(&rows, prefix, depth + 1, repository)?;
            prefix.truncate(parent);
        }
        Ok(())
    }
}

impl Views {
    pub(super) fn cancel_tree_copies(&mut self, cx: &mut Context<Self>) {
        self.outline = None;
        for pane in super::files_views(cx) {
            if pane.entity_id() != cx.entity_id() && pane.read(cx).outline.is_some() {
                pane.update(cx, |v, cx| {
                    v.outline = None;
                    if v.notice.as_deref() == Some(tr("Copying file tree…")) {
                        v.notice = None;
                        cx.notify();
                    }
                });
            }
        }
    }

    pub(super) fn copy_tree(&mut self, folder: PathBuf, cx: &mut Context<Self>) {
        self.notice = Some(tr("Copying file tree…").into());
        let cancel = CancelOnDrop::default();
        let flag = cancel.flag();
        let job = cx.background_spawn(async move {
            cancelable(flag, || {
                Outline::new(&folder, ENTRIES)
                    .map_err(|e| msg("Cannot list {}. {}", &[&folder.display(), &e]))
            })
        });
        // A newer copy or closing the pane drops this task and stops the walk.
        self.outline = Some(cx.spawn(async move |this, cx| {
            let _cancel = cancel;
            let result = job.await;
            let _ = this.update(cx, |v, cx| {
                v.outline = None;
                v.notice = Some(match result {
                    Ok(outline) => {
                        cx.write_to_clipboard(ClipboardItem::new_string(outline.text));
                        let entries = outline.entries;
                        if outline.truncated {
                            msg("Copied part of the file tree. Entries: {}", &[&entries])
                        } else {
                            msg("Copied the file tree. Entries: {}", &[&entries])
                        }
                    }
                    Err(error) => error,
                });
                cx.notify();
            });
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn project() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("project");
        for folder in [".git", "src/deep", "target/debug", "empty"] {
            fs::create_dir_all(root.join(folder)).unwrap();
        }
        fs::write(root.join(".gitignore"), "/target\n*.log\n").unwrap();
        for file in [
            ".git/config",
            "src/main.rs",
            "src/deep/中文 a.txt",
            "target/debug/app",
            "trace.log",
            "README.md",
        ] {
            fs::write(root.join(file), "x").unwrap();
        }
        // A cycle that must not be followed, and a missing target.
        crate::platform::files::symlink("..", root.join("src/up")).unwrap();
        crate::platform::files::symlink("missing", root.join("link")).unwrap();
        (dir, root)
    }

    #[test]
    fn rule_walk_marks_unsafe_folders_and_keeps_nested_exceptions() {
        crate::platform::files::test_rule_walk(|root| {
            let text = Outline::new(root, ENTRIES).unwrap().text;
            assert!(text.contains("keep.txt"));
            assert!(!text.contains("drop.txt"));
            assert!(text.contains("large/ ["));
            assert!(!text.contains("large.txt"));
            #[cfg(unix)]
            assert!(text.contains("pipe/ ["));
        });
    }

    #[test]
    fn outline_matches_files_order_and_skips_ignored_entries_and_links() {
        let (dir, root) = project();
        // Rules above the repository belong to someone else.
        fs::write(dir.path().join(".gitignore"), "*.md\n").unwrap();
        let outline = Outline::new(&root, ENTRIES).unwrap();
        assert_eq!(
            outline.text,
            "project/\n\
             ├── empty/\n\
             ├── src/\n\
             │   ├── deep/\n\
             │   │   └── 中文 a.txt\n\
             │   ├── main.rs\n\
             │   └── up -> ..\n\
             ├── .gitignore\n\
             ├── link -> missing\n\
             └── README.md"
        );
        assert_eq!((outline.entries, outline.truncated), (9, false));
        // A subfolder uses the rules of the repository around it.
        fs::write(root.join("src/b.log"), "x").unwrap();
        let folder = Outline::new(&root.join("src"), ENTRIES).unwrap();
        assert!(folder.text.starts_with("src/\n├── deep/\n│   └── "));
        assert!(!folder.text.contains("b.log"));
    }

    #[test]
    fn rules_apply_without_a_repository() {
        let (_dir, root) = project();
        fs::remove_dir_all(root.join(".git")).unwrap();
        let outline = Outline::new(&root, ENTRIES).unwrap();
        assert!(!outline.text.contains("target") && !outline.text.contains("trace.log"));
    }

    #[test]
    fn long_and_deep_trees_say_that_they_stop() {
        let (_dir, root) = project();
        let outline = Outline::new(&root, 3).unwrap();
        assert_eq!((outline.entries, outline.truncated), (3, true));
        let lines: Vec<_> = outline.text.lines().collect();
        assert_eq!(
            lines[..4],
            ["project/", "├── empty/", "├── src/", "│   ├── deep/"]
        );
        assert_eq!(lines.len(), 5);

        let mut deep = root.clone();
        deep.extend(std::iter::repeat_n("d", DEPTH + 1));
        fs::create_dir_all(deep).unwrap();
        let outline = Outline::new(&root.join("d"), ENTRIES).unwrap();
        assert_eq!((outline.entries, outline.truncated), (DEPTH, false));
        let outline = Outline::new(&root, ENTRIES).unwrap();
        assert!(outline.truncated);
    }

    #[test]
    fn a_canceled_copy_stops() {
        let (_dir, root) = project();
        let cancel = CancelOnDrop::default();
        cancel.cancel();
        assert!(cancelable(cancel.flag(), || Outline::new(&root, ENTRIES)).is_err());
    }
}
