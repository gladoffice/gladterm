//! Operations which need a specific, previously reviewed patch or branch tip.
use super::super::{display, full_id};
use super::*;
use std::collections::HashMap;

pub struct Hunks {
    pub(super) raw: String,
    offsets: Vec<(usize, usize)>,
}

impl Hunks {
    pub(super) fn parse(raw: String, item: &Item) -> Option<Self> {
        if item.status != 'M' || raw.contains(char::REPLACEMENT_CHARACTER) {
            return None;
        }
        let (record, body) = raw.split_once("\0\0")?;
        let (header, file) = record.split_once('\0')?;
        let mut fields = header.strip_prefix(':')?.split(' ');
        let mode = fields.next()?;
        if file != item.path || !matches!(mode, "100644" | "100755") || fields.next()? != mode {
            return None;
        }
        let mut start = 0;
        let mut offsets = Vec::new();
        for (row, line) in body.split_inclusive('\n').enumerate() {
            if line.starts_with("@@ ") {
                offsets.push((row, start));
            }
            start += line.len();
        }
        (!offsets.is_empty()).then_some(Self { raw, offsets })
    }

    /// The first row of the hunk that has this row of the patch.
    pub fn at(&self, row: usize) -> Option<usize> {
        let next = self.offsets.partition_point(|p| p.0 <= row);
        Some(self.offsets[next.checked_sub(1)?].0)
    }

    pub fn first(&self) -> usize {
        self.offsets[0].0
    }

    pub(super) fn single(&self, row: usize, reverse: bool) -> Result<String, String> {
        let index = self
            .offsets
            .binary_search_by_key(&row, |p| p.0)
            .map_err(|_| changed())?;
        let (_, body) = self.raw.split_once("\0\0").ok_or_else(unsupported)?;
        let end = self.offsets.get(index + 1).map_or(body.len(), |p| p.1);
        let hunk = &body[self.offsets[index].1..end];
        // An earlier hunk may have shifted the destination. Anchor both
        // sides at the index position so repeated context matches exactly.
        let (old, rest) = hunk
            .strip_prefix("@@ -")
            .and_then(|s| s.split_once(" +"))
            .ok_or_else(unsupported)?;
        let (new, rest) = rest.split_once(' ').ok_or_else(unsupported)?;
        let head = &body[..self.offsets[0].1];
        if old.ends_with(",0") || new.ends_with(",0") {
            return Ok(format!("{head}{hunk}"));
        }
        let start = if reverse { new } else { old }
            .split(',')
            .next()
            .ok_or_else(unsupported)?;
        let old_count = &old[old.find(',').unwrap_or(old.len())..];
        let new_count = &new[new.find(',').unwrap_or(new.len())..];
        Ok(format!(
            "{head}@@ -{start}{old_count} +{start}{new_count} {rest}"
        ))
    }
}

#[derive(Clone, Debug)]
pub struct Branch {
    pub name: String,
    pub id: String,
}

impl Repo {
    pub fn branches(&self) -> Result<Vec<Branch>, String> {
        read(command(&self.root).args([
            "for-each-ref",
            "--sort=refname",
            "--format=%(refname:lstrip=2)%00%(objectname)",
            "refs/heads/",
        ]))?
        .lines()
        .map(|line| {
            let (name, id) = line.split_once('\0').ok_or_else(unsupported)?;
            if !full_id(id) || name.chars().any(char::is_control) {
                return Err(unsupported());
            }
            Ok(Branch {
                name: name.into(),
                id: id.into(),
            })
        })
        .collect()
    }

    pub(super) fn switch_command(&self, action: &Action, cmd: &mut Command) -> Result<(), String> {
        self.check_operation(false)?;
        let list = ["config", "-z", "--list", "--name-only", "--show-scope"];
        let list = read(command(&self.root).args(list))?;
        let mut fields = list.split('\0');
        let mut partial = false;
        while let (Some(scope), Some(key)) = (fields.next(), fields.next()) {
            partial |= key == "extensions.partialclone"
                || key.starts_with("remote.") && key.ends_with(".promisor");
            if foreign_filter(scope, key, &[".smudge"]) {
                return Err(unsupported());
            }
        }
        cmd.args([
            "switch",
            "--no-guess",
            "--no-overwrite-ignore",
            "--no-recurse-submodules",
        ]);
        match action {
            Action::Create(name) => {
                let checked =
                    read(command(&self.root).args(["check-ref-format", "--branch", name]))?;
                if checked.strip_suffix('\n') != Some(name.as_str()) || name.starts_with('-') {
                    return Err(unsupported());
                }
                cmd.args(["-c", name]);
            }
            Action::Switch(branch) => {
                if self.items.iter().any(|i| i.group != Group::Untracked) {
                    return Err(
                        tr("Commit or move local changes before switching branches.").into(),
                    );
                }
                if !self
                    .branches()?
                    .iter()
                    .any(|b| b.name == branch.name && b.id == branch.id)
                {
                    return Err(changed());
                }
                if partial {
                    // Git removes files before it asks for contents that a partial
                    // clone lacks, and nothing may download them here. With a sparse
                    // checkout even HEAD can lack some.
                    let all = |cmd: &mut Command| {
                        let (text, cut) = run_limited(cmd, false, 64 << 20, process::PATIENCE)
                            .map_err(|e| format!("{} {e}", unsupported()))?;
                        let text = String::from_utf8_lossy(&text).into_owned();
                        if cut { Err(unsupported()) } else { Ok(text) }
                    };
                    let list = ["diff-tree", "-r", "--no-renames", "--diff-filter=d"];
                    let list = all(command(&self.root).args(list).args(["HEAD", &branch.id]))?;
                    // :old mode, new mode, old object, new object, status and path
                    let new: String = list
                        .lines()
                        .filter_map(|line| {
                            let mut fields = line.split(' ').skip(1);
                            let (mode, id) = (fields.next()?, fields.nth(1)?);
                            // The commit of a submodule is never here.
                            (mode != "160000").then(|| format!("{id}\n"))
                        })
                        .collect();
                    let ask = ["cat-file", "--batch-check=%(objecttype)"];
                    let found = all(command(&self.root).args(ask).stdin(input(&new)?))?;
                    if found.lines().any(|line| line.ends_with(" missing")) {
                        return Err(unsupported());
                    }
                }
                cmd.args(["--", &branch.name]);
            }
            _ => unreachable!(),
        }
        self.review(None)
    }
}

pub struct Blame {
    pub lines: Vec<(String, String)>,
    pub commits: HashMap<String, (String, String)>,
    pub truncated: bool,
}

pub fn blame(root: &Path, path: &Path) -> Result<Blame, String> {
    let path = path.strip_prefix(root).map_err(|_| unsupported())?;
    let (text, mut clipped) = run(git(root)
        .args([
            "blame",
            "--no-textconv",
            "--porcelain",
            "--encoding=UTF-8",
            "HEAD",
            "--",
        ])
        .arg(path))?;
    let text = if clipped {
        &text[..text.rfind('\n').unwrap_or(0)]
    } else {
        text.as_str()
    };
    let mut records = text.lines();
    let mut commits = HashMap::new();
    let mut result = Vec::new();
    while let Some(header) = records.next() {
        let id = header
            .split_ascii_whitespace()
            .next()
            .filter(|id| full_id(id))
            .ok_or_else(unsupported)?;
        let mut author = "";
        let mut subject = "";
        for row in records.by_ref() {
            if let Some(line) = row.strip_prefix('\t') {
                if !author.is_empty() {
                    commits.insert(
                        id.to_owned(),
                        (
                            display(author, &mut clipped),
                            display(subject, &mut clipped),
                        ),
                    );
                }
                result.push((id.to_owned(), display(line, &mut clipped)));
                break;
            }
            if let Some(by) = row.strip_prefix("author ") {
                author = by;
            }
            if let Some(summary) = row.strip_prefix("summary ") {
                subject = summary;
            }
        }
    }
    Ok(Blame {
        lines: result,
        commits,
        truncated: clipped,
    })
}
