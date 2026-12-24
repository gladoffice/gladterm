//! Prepare a reviewable, finite set of edits from the completed search.
//! The editor's save operation verifies the same snapshot both ways.
use super::{Hit, files};
use crate::{i18n::tr, views::data};
use crop::Rope;
use regex::Regex;
use std::{
    collections::{BTreeMap, HashSet},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

pub(crate) struct Edit {
    pub path: PathBuf,
    source: data::Source,
    next: Rope,
}

pub(crate) struct Change {
    pub path: PathBuf,
    pub line: Option<usize>,
    pub before: String,
    pub after: String,
}

#[derive(Default)]
pub(crate) struct Batch {
    pub changes: Vec<Change>,
    pub edits: Vec<Edit>,
    pub replacements: usize,
    pub skipped: usize,
}

impl Batch {
    pub fn skip(&mut self, path: PathBuf, reason: String) {
        self.skipped += 1;
        self.changes.push(Change {
            path,
            line: None,
            before: reason,
            after: String::new(),
        });
    }

    pub fn accepted(&mut self, edit: Edit, undo: bool) {
        self.changes.push(Change {
            path: edit.path.clone(),
            line: None,
            before: String::new(),
            after: String::new(),
        });
        if !undo {
            self.edits.push(edit);
        }
    }
}

fn protected(path: &Path, dirty: &HashSet<PathBuf>) -> bool {
    if dirty.is_empty() {
        return false;
    }
    dirty.contains(path)
        || files::canonicalize(path).is_ok_and(|candidate| {
            dirty.iter().any(|other| {
                other == &candidate || files::canonicalize(other).is_ok_and(|p| p == candidate)
            })
        })
}

impl Edit {
    pub fn save(self, root: &Path, dirty: &HashSet<PathBuf>) -> Result<Self, String> {
        if protected(&self.path, dirty) {
            return Err(tr("Unsaved changes").into());
        }
        let source = data::save_text(
            root,
            &self.path,
            &self.source,
            self.next,
            self.source.encoding,
        )?;
        Ok(Self {
            path: self.path,
            source,
            next: self.source.text.unwrap(),
        })
    }
}

pub(crate) struct Replacement {
    pub pattern: Regex,
    pub captures: bool,
    pub value: String,
}

fn snippet(text: &str, at: usize) -> String {
    let start = text.floor_char_boundary(at.saturating_sub(48));
    let end = text.ceil_char_boundary((at + 192).min(text.len()));
    text[start..end].to_owned()
}

fn changed() -> String {
    tr("The file changed. Refresh to reopen it.").into()
}
fn narrow() -> String {
    tr("Too many changes. Narrow your search.").into()
}

impl Replacement {
    pub fn preview(
        &self,
        root: &Path,
        hits: Vec<Hit>,
        dirty: HashSet<PathBuf>,
        cancel: &AtomicBool,
    ) -> Result<Batch, String> {
        if self.captures {
            super::check_groups(&self.pattern, &self.value)?;
        }
        let directory = files::SearchRoot::new(root).map_err(|e| e.to_string())?;
        let mut groups = BTreeMap::<PathBuf, Vec<Hit>>::new();
        for hit in hits {
            groups.entry(hit.path.clone()).or_default().push(hit);
        }
        let mut batch = Batch::default();
        let unix = self.value.replace("\r\n", "\n");
        let windows = unix.replace('\n', "\r\n");
        // Source and edited ropes share unmodified chunks. Drop the whole
        // preview on Back; keep inverse edits only until leaving the report.
        let mut budget = 64 * 1024 * 1024;
        for (path, mut hits) in groups {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            if protected(&path, &dirty) {
                batch.skip(path, tr("Unsaved changes").into());
                continue;
            }
            let relative = path.strip_prefix(root).map_err(|_| changed())?;
            let source = match directory
                .open(relative)
                .and_then(|f| data::search_text(f, budget))
            {
                Ok(source) => source,
                Err(error) => {
                    batch.skip(path, error.to_string());
                    continue;
                }
            };
            let text = source.text.as_ref().unwrap();
            let mut next = text.clone();
            let mut count = 0;
            let mut changes = vec![];
            let mut remaining = budget.saturating_sub(text.byte_len());
            hits.sort_unstable_by_key(|h| h.line);
            // Work backwards so byte offsets in the original stay valid.
            let mut stale = false;
            for hit in hits.into_iter().rev() {
                let Some(i) = hit
                    .line
                    .and_then(|n| n.checked_sub(1))
                    .filter(|&i| i < text.line_len())
                else {
                    stale = true;
                    break;
                };
                let before = text.line(i).to_string();
                let offset = text.byte_of_line(i);
                // The last line may have no ending of its own. Follow the one above.
                let end = offset + before.len();
                let ending = if end < text.byte_len() {
                    Some(end)
                } else {
                    offset.checked_sub(2)
                };
                let value = if ending.is_some_and(|at| text.byte(at) == b'\r') {
                    &windows
                } else {
                    &unix
                };
                let start =
                    before.floor_char_boundary(hit.column.saturating_sub(96).min(before.len()));
                if !before[start..].starts_with(&hit.text)
                    || self
                        .pattern
                        .find(&before)
                        .is_none_or(|m| m.start() != hit.column)
                {
                    stale = true;
                    break;
                }
                let mut after = String::new();
                let mut last = 0;
                let mut first = None;
                let references = if self.captures {
                    value.matches('$').count()
                } else {
                    0
                };
                for caps in self.pattern.captures_iter(&before) {
                    if cancel.load(Ordering::Relaxed) {
                        return Ok(Batch::default());
                    }
                    let matched = caps.get(0).unwrap();
                    after.push_str(&before[last..matched.start()]);
                    last = matched.end();
                    let at = after.len();
                    if at
                        .saturating_add(value.len())
                        .saturating_add(references.saturating_mul(matched.len()))
                        > remaining
                    {
                        return Err(narrow());
                    }
                    if self.captures {
                        caps.expand(value, &mut after);
                    } else {
                        after.push_str(value);
                    }
                    if &after[at..] != matched.as_str() {
                        first.get_or_insert(matched.start());
                        count += 1;
                    }
                }
                after.push_str(&before[last..]);
                if after == before {
                    continue;
                }
                remaining = remaining.checked_sub(after.len()).ok_or_else(narrow)?;
                let at = first.unwrap();
                changes.push(Change {
                    path: path.clone(),
                    line: hit.line,
                    before: snippet(&before, at),
                    after: snippet(&after, at).replace("\r\n", "\n"),
                });
                next.replace(offset..offset + before.len(), &after);
            }
            if stale {
                batch.skip(path, changed());
            } else if !changes.is_empty() {
                budget = remaining;
                batch.changes.extend(changes.into_iter().rev());
                batch.edits.push(Edit { path, source, next });
                batch.replacements += count;
            }
        }
        Ok(batch)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::files::symlink;
    use crate::project_search::{Options, pattern, search};
    use std::fs;

    fn plan(root: &Path, dirty: HashSet<PathBuf>, regex: bool, value: &str) -> Batch {
        let options = Options {
            root: root.to_owned(),
            query: if regex { "key(?<n>[0-9])" } else { "key" }.into(),
            contents: true,
            regex,
            ..Default::default()
        };
        let request = Replacement {
            pattern: pattern(&options.query, false, false, regex).unwrap(),
            captures: regex,
            value: value.to_owned(),
        };
        let cancel = AtomicBool::new(false);
        let mut hits = vec![];
        search(options, Default::default(), &cancel, |h| {
            hits.push(h);
            true
        })
        .unwrap();
        request.preview(root, hits, dirty, &cancel).unwrap()
    }

    #[test]
    fn preview_writes_nothing_and_apply_preserves_bom_crlf_and_undo() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let path = root.join("a");
        let before = "\u{feff}字 key1 key2\r\nKEY3\r\n";
        fs::write(&path, before).unwrap();
        fs::write(root.join("b"), "key5").unwrap();
        let batch = plan(root, HashSet::new(), true, "${n}:$0");
        assert_eq!(batch.replacements, 4);
        assert_eq!(batch.changes.len(), 3);
        assert_eq!(batch.changes[0].after, "字 1:key1 2:key2");
        assert_eq!(fs::read_to_string(&path).unwrap(), before);
        let dirty = HashSet::new();
        let undo: Vec<_> = batch
            .edits
            .into_iter()
            .map(|edit| edit.save(root, &dirty).unwrap())
            .collect();
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "\u{feff}字 1:key1 2:key2\r\n3:KEY3\r\n"
        );
        assert_eq!(fs::read_to_string(root.join("b")).unwrap(), "5:key5");
        fs::write(root.join("b"), "external").unwrap();
        let mut undo = undo.into_iter();
        undo.next().unwrap().save(root, &dirty).unwrap();
        assert!(undo.next().unwrap().save(root, &dirty).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), before);
        assert_eq!(fs::read_to_string(root.join("b")).unwrap(), "external");
    }

    #[test]
    fn a_multiline_value_uses_the_line_endings_of_each_file() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        fs::write(root.join("unix"), "key\nkey").unwrap();
        fs::write(root.join("windows"), "key\r\nkey").unwrap();
        let batch = plan(root, HashSet::new(), false, "a\nb");
        assert!(batch.changes.iter().all(|change| change.after == "a\nb"));
        for edit in batch.edits {
            edit.save(root, &HashSet::new()).unwrap();
        }
        let saved = |name| fs::read_to_string(root.join(name)).unwrap();
        assert_eq!(saved("unix"), "a\nb\na\nb");
        assert_eq!(saved("windows"), "a\r\nb\r\na\r\nb");
    }

    #[test]
    fn dirty_binary_linked_and_changed_files_are_never_overwritten() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        for name in ["dirty", "changed", "dirty-later", "linked", "valid"] {
            fs::write(root.join(name), "key").unwrap();
        }
        let dirty = HashSet::from([root.join("dirty")]);
        fs::hard_link(root.join("linked"), root.join("alias")).unwrap();
        symlink(root.join("valid"), root.join("symbolic")).unwrap();
        fs::write(root.join("binary"), b"key\n\x00data").unwrap();
        let batch = plan(root, dirty, false, "$0");
        assert_eq!(batch.edits.len(), 3);
        assert_eq!(batch.skipped, 3);
        fs::write(root.join("changed"), "new").unwrap();
        let dirty = HashSet::from([root.join("dirty-later")]);
        for edit in batch.edits {
            let valid = edit.path.ends_with("valid");
            assert_eq!(edit.save(root, &dirty).is_ok(), valid);
        }
        assert_eq!(fs::read_to_string(root.join("valid")).unwrap(), "$0");
        assert_eq!(fs::read_to_string(root.join("changed")).unwrap(), "new");
        for name in ["dirty", "dirty-later", "linked"] {
            assert_eq!(fs::read_to_string(root.join(name)).unwrap(), "key");
        }
    }
}
