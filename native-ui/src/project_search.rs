//! Local search runs on demand. A worker streams disk text or the editor's
//! immutable snapshot through the same matcher. Optionally read a validated
//! index when the user has selected indexed search.
pub(crate) mod replace;
use crate::{
    file_index,
    i18n::{msg, tr},
    platform::files,
};
use crop::Rope;
use gladterm_control::search::{self as engine, Glob, Query, Source};
pub(crate) use gladterm_control::search::{Hit, pattern};
use ignore::WalkBuilder;
use regex::Regex;
use std::{
    collections::HashMap,
    io::{self, Read},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed},
    },
};

#[derive(Clone, Default)]
pub(crate) struct Options {
    pub root: PathBuf,
    pub query: String,
    pub contents: bool,
    pub include_names: bool,
    pub case_sensitive: bool,
    pub whole_word: bool,
    pub regex: bool,
    pub hidden: bool,
    pub ignored: bool,
    pub indexed: bool,
    pub all_indexed: bool,
    /// Optional path filter, e.g. "*.rs" or "src/**/*.{js,ts}".
    pub glob: String,
}

#[derive(Default)]
pub(crate) struct Summary {
    pub skipped: usize,
    pub indexed: bool,
}

/// Refuse a replacement that names a group the pattern does not have. The regex
/// crate would insert nothing: it reads `$1_item` as a group named `1_item`.
pub(crate) fn check_groups(pattern: &Regex, value: &str) -> Result<(), String> {
    let known = |name: &str| match name.parse::<usize>() {
        Ok(number) => number < pattern.captures_len(),
        Err(_) => pattern.capture_names().flatten().any(|n| n == name),
    };
    let mut rest = value;
    while let Some(at) = rest.find('$') {
        rest = &rest[at + 1..];
        if let Some(after) = rest.strip_prefix('$') {
            rest = after;
            continue;
        }
        let braced = rest.strip_prefix('{').and_then(|r| r.split_once('}'));
        let name = braced.map_or_else(
            || {
                let end = rest.find(|c: char| !c.is_ascii_alphanumeric() && c != '_');
                &rest[..end.unwrap_or(rest.len())]
            },
            |(name, _)| name,
        );
        // A dollar sign without a name stays as it is.
        if braced.is_none() && name.is_empty() || known(name) {
            continue;
        }
        if braced.is_some() {
            return Err(msg(
                "The pattern has no group {}. Write $$ for a dollar sign.",
                &[&format!("${{{name}}}")],
            ));
        }
        let group = (1..name.len()).rev().find(|&end| known(&name[..end]));
        return Err(match group {
            Some(end) => msg(
                "The pattern has no group {}. Write {} to put text after a group.",
                &[
                    &format!("${name}"),
                    &format!("${{{}}}{}", &name[..end], &name[end..]),
                ],
            ),
            None => msg(
                "The pattern has no group {}. Write $$ for a dollar sign.",
                &[&format!("${name}")],
            ),
        });
    }
    Ok(())
}

struct RopeReader<'a> {
    chunks: crop::iter::Chunks<'a>,
    rest: &'a [u8],
}

impl Read for RopeReader<'_> {
    fn read(&mut self, mut buf: &mut [u8]) -> io::Result<usize> {
        let available = buf.len();
        while !buf.is_empty() {
            if self.rest.is_empty() {
                let Some(chunk) = self.chunks.next() else {
                    break;
                };
                self.rest = chunk.as_bytes();
            }
            let n = self.rest.read(buf)?;
            buf = &mut buf[n..];
        }
        Ok(available - buf.len())
    }
}

/// Call off the UI thread. Returning false from emit stops all workers.
pub(crate) fn search(
    options: Options,
    overlays: HashMap<PathBuf, Rope>,
    cancelled: &AtomicBool,
    mut emit: impl FnMut(Hit) -> bool + Send,
) -> Result<Summary, String> {
    if options.query.is_empty() || cancelled.load(Relaxed) {
        return Ok(Summary::default());
    }
    let excluded = if options.indexed || options.all_indexed {
        file_index::manager::excluded().map_err(|e| e.to_string())?
    } else {
        Vec::new()
    };
    let entries = options
        .all_indexed
        .then(file_index::list)
        .transpose()
        .map_err(|e| e.to_string())?;
    let mut total = Summary::default();
    let mut running = true;

    let mut scanned = false;
    for contents in [false, true] {
        if contents != options.contents && !options.include_names {
            continue;
        }
        let mut pass = options.clone();
        pass.contents = contents;
        let mut publish = |hit| {
            running = emit(hit);
            running
        };
        let part = if let Some(entries) = &entries {
            let folders: Vec<_> = entries
                .iter()
                .filter(|(_, kind, _)| !contents || *kind)
                .map(|(path, _, _)| path.clone())
                .collect();
            if folders.is_empty() {
                continue;
            }
            search_folders(pass, folders, &overlays, &excluded, cancelled, &mut publish)?
        } else {
            let matcher = compile(&pass)?;
            search_folder(
                &pass,
                &matcher,
                &overlays,
                &excluded,
                cancelled,
                &mut publish,
            )?
        };
        scanned = true;
        total.skipped = total.skipped.max(part.skipped);
        // The contents come last, and only they decide it if both are searched.
        total.indexed = part.indexed;
        if !running || cancelled.load(Relaxed) {
            break;
        }
    }
    if !scanned {
        return Err(tr("Add a folder in Settings → Search first.").into());
    }
    Ok(total)
}

// Visit a nested location separately only when its parent's search omits it.
// One parallel walk at a time keeps the thread and buffer count independent
// of how many folders are configured.
fn search_folders(
    mut options: Options,
    mut folders: Vec<PathBuf>,
    overlays: &HashMap<PathBuf, Rope>,
    excluded: &[PathBuf],
    cancelled: &AtomicBool,
    mut emit: impl FnMut(Hit) -> bool + Send,
) -> Result<Summary, String> {
    let matcher = compile(&options)?;
    if !options.glob.is_empty() {
        Glob::new(&options.glob, options.case_sensitive)?;
    }
    folders.sort_unstable();
    let mut visited = Vec::new();
    let mut summary = Summary {
        indexed: true,
        skipped: 0,
    };
    options.indexed = true;
    let mut running = true;
    for root in folders {
        if !running || cancelled.load(Relaxed) {
            break;
        }
        let Ok(info) = files::directory_info(&root) else {
            summary.skipped += 1;
            continue;
        };
        if visited.iter().any(|(path, mount): &(PathBuf, u64)| {
            *mount == info.mount
                && root.starts_with(path)
                && walk(
                    &options,
                    path,
                    excluded,
                    Some(*mount),
                    Some(&root),
                    Arc::default(),
                )
                .build()
                .flatten()
                .any(|entry| entry.path() == root)
        }) {
            continue;
        }
        options.root = root;
        let result = search_folder(
            &options,
            &matcher,
            overlays,
            excluded,
            cancelled,
            &mut |mut hit| {
                if hit.line.is_none() {
                    let full = hit.path.to_string_lossy();
                    if let Some(prefix) = full.strip_suffix(&hit.text) {
                        hit.matched =
                            hit.matched.start + prefix.len()..hit.matched.end + prefix.len();
                        hit.text = full.into_owned();
                    }
                }
                running = emit(hit);
                running
            },
        );
        match result {
            Ok(part) => {
                visited.push((std::mem::take(&mut options.root), info.mount));
                summary.skipped += part.skipped;
                summary.indexed &= part.indexed;
            }
            Err(_) => summary.skipped += 1,
        }
    }
    summary.indexed &= !visited.is_empty();
    Ok(summary)
}

// Do not descend into other mounted devices or virtual filesystems.
// A mounted directory can still be selected explicitly as a search root.
// With a target, list only the folders that lead to it.
fn walk(
    options: &Options,
    root: &Path,
    excluded: &[PathBuf],
    mount: Option<u64>,
    target: Option<&Path>,
    skipped: Arc<AtomicUsize>,
) -> WalkBuilder {
    let excluded = excluded.to_owned();
    let target = target.map(Path::to_owned);
    let wanted = move |path: &Path, folder: bool| {
        if target.as_ref().is_some_and(|t| !t.starts_with(path))
            || excluded.iter().any(|p| path.starts_with(p))
            || (mount.is_some() && file_index::sensitive(path))
        {
            return false;
        }
        !folder
            || mount.is_none_or(|id| files::directory_info(path).is_ok_and(|info| info.mount == id))
    };
    engine::walk(
        root,
        options.hidden,
        options.ignored,
        skipped,
        |path| files::open_source(path),
        wanted,
    )
}

fn compile(options: &Options) -> Result<Query, String> {
    let new = if options.contents {
        Query::contents
    } else {
        Query::names
    };
    new(
        &options.query,
        options.case_sensitive,
        options.whole_word,
        options.regex,
    )
}

fn search_folder(
    options: &Options,
    matcher: &Query,
    overlays: &HashMap<PathBuf, Rope>,
    exclusions: &[PathBuf],
    cancelled: &AtomicBool,
    emit: &mut (impl FnMut(Hit) -> bool + Send),
) -> Result<Summary, String> {
    let filter = (!options.glob.is_empty())
        .then(|| Glob::new(&options.glob, options.case_sensitive))
        .transpose()?;
    let root = &options.root;
    let mount = options
        .all_indexed
        .then(|| files::directory_info(root).map(|d| d.mount))
        .transpose()
        .map_err(|e| e.to_string())?;
    if exclusions.iter().any(|p| root.starts_with(p)) {
        return Ok(Summary::default());
    }
    let directory = files::SearchRoot::new(root)
        .map_err(|error| msg("Cannot list {}. {}", &[&root.display(), &error]))?;

    if options.indexed && !options.contents && !options.hidden && !options.ignored {
        let mut published = false;
        let result = crate::file_index::visit(root, cancelled, |relative, dir| {
            if filter.as_ref().is_some_and(|glob| !glob.accepts(relative)) {
                return true;
            }
            if let Some(hit) = matcher.name_hit(relative, root, dir) {
                // A stored filename becomes a filesystem path only at this point.
                if relative
                    .components()
                    .any(|c| !matches!(c, std::path::Component::Normal(_)))
                {
                    return true;
                }
                published = true;
                return emit(hit);
            }
            true
        });
        match result {
            Ok(Some(stats)) => {
                return Ok(Summary {
                    skipped: stats.skipped,
                    indexed: true,
                });
            }
            _ if cancelled.load(Relaxed) => return Ok(Summary::default()),
            // Avoid duplicating hits after a read failure during delivery.
            Err(error) if published => {
                return Err(msg("Cannot list {}. {}", &[&root.display(), &error]));
            }
            _ => {}
        }
    }

    // A missing or unreadable cache simply leaves the live search unfiltered.
    let excluded = if options.indexed
        && options.contents
        && !options.regex
        && !options.hidden
        && !options.ignored
    {
        crate::file_index::content::exclusions(
            root,
            &options.query,
            options.case_sensitive,
            cancelled,
        )
        .ok()
        .flatten()
    } else {
        None
    };
    let skipped = Arc::new(AtomicUsize::new(0));
    let open = |path: &Path, relative: &Path| {
        if let Some(rope) = overlays.get(path) {
            return Ok(Source::Text(Box::new(RopeReader {
                chunks: rope.chunks(),
                rest: &[],
            })));
        }
        if let Some(excluded) = &excluded
            && files::link_info(path).is_ok_and(|meta| excluded.contains(&meta))
        {
            return Ok(Source::Skip);
        }
        directory.open(relative).map(Source::File)
    };
    engine::scan(
        &mut walk(options, root, exclusions, mount, None, skipped.clone()),
        root,
        matcher,
        filter.as_ref(),
        &skipped,
        &|| cancelled.load(Relaxed),
        &open,
        emit,
    );
    Ok(Summary {
        skipped: skipped.load(Relaxed),
        indexed: excluded.is_some(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::files::symlink;
    use std::fs;

    #[test]
    fn search_across_folders_shows_paths_once_and_respects_excluded_directories() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("a");
        let b = dir.path().join("b");
        let nested = a.join("nested");
        let private = b.join("private");
        for parent in [&nested, &b, &private] {
            fs::create_dir_all(parent).unwrap();
            fs::write(parent.join("hit.txt"), "found one").unwrap();
        }
        // A folder added on its own is searched even if its parent ignores it.
        for (contents, ignored) in [(true, false), (false, false), (true, true), (false, true)] {
            if ignored {
                fs::write(a.join(".ignore"), "nested/\n").unwrap();
            }
            let options = Options {
                query: if contents { "found" } else { "hit" }.into(),
                contents,
                all_indexed: true,
                ..Default::default()
            };
            let mut rows = vec![];
            let summary = search_folders(
                options,
                vec![
                    b.clone(),
                    nested.clone(),
                    a.clone(),
                    dir.path().join("missing"),
                ],
                &HashMap::new(),
                std::slice::from_ref(&private),
                &AtomicBool::new(false),
                |hit| {
                    rows.push(hit);
                    true
                },
            )
            .unwrap();
            assert_eq!(summary.skipped, 1);
            assert_eq!(rows.len(), 2);
            assert_eq!(rows[0].path, nested.join("hit.txt"));
            assert_eq!(rows[1].path, b.join("hit.txt"));
            for hit in rows {
                assert_eq!(
                    &hit.text[hit.matched],
                    if contents { "found" } else { "hit" }
                );
                assert_eq!(hit.line.is_some(), contents);
                if !contents {
                    assert!(Path::new(&hit.text).is_absolute());
                }
            }
        }
    }

    #[test]
    fn folders_that_are_gone_do_not_count_as_indexed() {
        let dir = tempfile::tempdir().unwrap();
        let options = Options {
            query: "found".into(),
            contents: true,
            all_indexed: true,
            ..Default::default()
        };
        let folders = vec![dir.path().join("missing")];
        let stop = AtomicBool::new(false);
        let summary =
            search_folders(options, folders, &HashMap::new(), &[], &stop, |_| true).unwrap();
        assert_eq!((summary.skipped, summary.indexed), (1, false));
    }

    #[test]
    fn a_replacement_names_only_groups_of_the_pattern() {
        let re = pattern(r"item_(\d+)(?<unit>px)?", true, false, true).unwrap();
        for value in [
            "",
            "$",
            "$ 5",
            "$$1_item",
            "$$$1",
            "$0$1$2",
            "${1}_item",
            "$unit-",
            "${unit}s",
            "${1",
        ] {
            assert_eq!(check_groups(&re, value), Ok(()), "{value}");
        }
        for (value, hint) in [
            ("$1_item", "${1}_item"),
            ("a $1px", "${1}px"),
            ("$10", "${1}0"),
            ("$units", "${unit}s"),
            ("$3", "$$"),
            ("${3}", "$$"),
            ("$$$price", "$$"),
        ] {
            let error = check_groups(&re, value).unwrap_err();
            assert!(error.contains(hint), "{value}: {error}");
        }
    }

    fn matches(options: &Options, overlays: HashMap<PathBuf, Rope>) -> Vec<Hit> {
        let mut hits = vec![];
        let summary = search(options.clone(), overlays, &AtomicBool::new(false), |hit| {
            hits.push(hit);
            true
        })
        .unwrap();
        assert_eq!(summary.skipped, 0);
        hits.sort_by(|a, b| a.path.cmp(&b.path));
        hits
    }

    #[test]
    fn rule_walk_skips_unsafe_folders_unless_ignored_files_are_requested() {
        files::test_rule_walk(|root| {
            let mut opts = Options {
                root: root.to_owned(),
                query: "*.txt".into(),
                ..Default::default()
            };
            let mut hits = vec![];
            let summary = search(
                opts.clone(),
                HashMap::new(),
                &AtomicBool::new(false),
                |hit| {
                    hits.push(hit.path);
                    true
                },
            )
            .unwrap();
            assert_eq!(hits, [root.join("good/keep.txt")]);
            assert_eq!(summary.skipped, 1 + usize::from(cfg!(unix)));
            opts.ignored = true;
            assert_eq!(
                matches(&opts, HashMap::new()).len(),
                3 + usize::from(cfg!(unix))
            );
            opts.ignored = false;
            opts.root = root.join("large/sub");
            let summary =
                search(opts, HashMap::new(), &AtomicBool::new(false), |_| panic!()).unwrap();
            assert_eq!(summary.skipped, 1);
        });
    }

    #[test]
    fn names_match_leaf_or_path_and_respect_ignore_and_hidden_independently() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        fs::create_dir(root.join("tests")).unwrap();
        fs::create_dir(root.join(".git")).unwrap();
        fs::write(root.join(".gitignore"), "ignored.rs\n").unwrap();
        for path in ["tests/A.RS", ".git/index.rs", "ignored.rs", ".hidden.rs"] {
            fs::write(root.join(path), "").unwrap();
        }
        let mut opts = Options {
            root: root.to_owned(),
            query: "tests".into(),
            ..Default::default()
        };
        let hits = matches(&opts, HashMap::new());
        assert_eq!(hits.len(), 1);
        assert!(hits[0].directory);
        opts.query = "tests/A".into();
        assert_eq!(
            Path::new(&matches(&opts, HashMap::new())[0].text),
            Path::new("tests/A.RS")
        );
        opts.query = "*.rs".into();
        assert_eq!(matches(&opts, HashMap::new()).len(), 1);
        opts.hidden = true;
        assert_eq!(matches(&opts, HashMap::new()).len(), 2);
        opts.ignored = true;
        assert_eq!(matches(&opts, HashMap::new()).len(), 3);
        opts.case_sensitive = true;
        assert_eq!(matches(&opts, HashMap::new()).len(), 2);
    }

    #[test]
    fn case_insensitive_literal_names_preserve_unicode_matches_and_byte_offsets() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        for path in ["MARK.txt", "目錄-MARK.txt"] {
            fs::write(root.join(path), "").unwrap();
        }
        let options = Options {
            root: root.into(),
            query: "mark".into(),
            ..Default::default()
        };
        let hits = matches(&options, HashMap::new());
        assert_eq!(hits.len(), 2);
        assert_eq!(&hits[0].text[hits[0].matched.clone()], "MARK");
        assert_eq!(&hits[1].text[hits[1].matched.clone()], "MARK");
    }

    #[test]
    fn dirty_document_replaces_disk_and_matches_spanning_rope_chunks() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let target = root.join("open.rs");
        fs::write(&target, "old disk value").unwrap();
        let text = format!("标题\r\n{}窗口缩放{}", "饿".repeat(3000), "文".repeat(500));
        let overlays = HashMap::from([(target.clone(), Rope::from(text))]);
        let mut opts = Options {
            root: root.to_owned(),
            query: "old disk".into(),
            contents: true,
            ..Default::default()
        };
        assert!(matches(&opts, overlays.clone()).is_empty());
        opts.query = "窗口".into();
        let mut hits = matches(&opts, overlays);
        assert_eq!(hits.len(), 1);
        let hit = hits.remove(0);
        assert_eq!(hit.path, target);
        assert_eq!(hit.line, Some(2));
        assert_eq!(hit.column, 9000);
        assert_eq!(&hit.text[hit.matched], "窗口");
        assert!(hit.text.len() < 500);
    }

    #[test]
    fn content_glob_regex_case_and_whole_word_use_editor_semantics() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        fs::create_dir_all(root.join("src/nested")).unwrap();
        let data = "foo0x\r\nfoo1\r\nFOO2\r\nfoo\r\n";
        for path in ["src/nested/file.txt", "src/nested/file.rs", "other.rs"] {
            fs::write(root.join(path), data).unwrap();
        }
        let mut opts = Options {
            root: root.to_owned(),
            query: "foo[0-9]".into(),
            contents: true,
            case_sensitive: true,
            regex: true,
            whole_word: true,
            glob: "src/**/*.{js,rs}".into(),
            ..Default::default()
        };
        let hits = matches(&opts, HashMap::new());
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].text, "foo1");
        assert_eq!(hits[0].line, Some(2));
        opts.query = "^foo[0-9]$".into();
        opts.case_sensitive = false;
        assert_eq!(matches(&opts, HashMap::new()).len(), 2);
        let re = pattern("C++", true, true, false).unwrap();
        assert!(re.is_match("use C++ today"));
        assert!(!re.is_match("NewC++17"));
    }

    #[test]
    fn bom_marked_utf16_is_searchable_and_links_and_binary_files_are_skipped() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let file = root.join("utf16.txt");
        let text: Vec<u8> = "\u{feff}title\n漢字"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        fs::write(&file, text).unwrap();
        fs::write(root.join("binary"), "\0漢字").unwrap();
        symlink(&file, root.join("link")).unwrap();
        symlink(root, root.join("loop")).unwrap();
        let opts = Options {
            root: root.to_owned(),
            query: "漢".into(),
            contents: true,
            ..Default::default()
        };
        let hits = matches(&opts, HashMap::new());
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].text, "漢字");
        assert_eq!(hits[0].line, Some(2));
        assert_eq!(hits[0].column, 0);
    }

    #[test]
    fn buffered_and_streamed_matches_share_line_numbers_and_utf8_columns() {
        let tmp = tempfile::tempdir().unwrap();
        let suffix = "\r\n中 needle\r\n";
        for len in [65535, 65536, 65537] {
            let text = "a".repeat(len - suffix.len()) + suffix;
            fs::write(tmp.path().join(len.to_string()), text).unwrap();
        }
        let options = Options {
            root: tmp.path().into(),
            contents: true,
            query: "needle".into(),
            ..Default::default()
        };
        let hits = matches(&options, HashMap::new());
        assert_eq!(hits.len(), 3);
        for hit in hits {
            assert_eq!(hit.line, Some(2));
            assert_eq!(hit.column, "中 ".len());
            assert_eq!(&hit.text[hit.matched], "needle");
        }
    }

    #[test]
    fn cancelled_or_replaced_queries_deliver_no_further_hits() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        for i in 0..8 {
            let folder = root.join(i.to_string());
            fs::create_dir(&folder).unwrap();
            fs::write(folder.join("many"), "needle\n".repeat(10000)).unwrap();
        }
        let opts = Options {
            root: root.to_owned(),
            query: "needle".into(),
            contents: true,
            ..Default::default()
        };
        for stop_by_flag in [true, false] {
            let cancel = AtomicBool::new(false);
            let mut count = 0;
            search(opts.clone(), HashMap::new(), &cancel, |_| {
                count += 1;
                cancel.store(stop_by_flag, Relaxed);
                stop_by_flag
            })
            .unwrap();
            assert_eq!(count, 1);
        }
    }

    #[test]
    fn invalid_patterns_and_virtual_roots_do_not_look_like_empty_searches() {
        let tmp = tempfile::tempdir().unwrap();
        let link = tmp.path().join("link");
        symlink(tmp.path(), &link).unwrap();
        for root in [
            link,
            PathBuf::from("/proc"),
            PathBuf::from("/sys"),
            PathBuf::from("/dev"),
        ] {
            let opts = Options {
                root,
                query: "example".into(),
                ..Default::default()
            };
            assert!(search(opts, HashMap::new(), &AtomicBool::new(false), |_| true).is_err());
        }
        let opts = Options {
            root: tmp.path().into(),
            query: "[".into(),
            regex: true,
            contents: true,
            ..Default::default()
        };
        assert!(search(opts, HashMap::new(), &AtomicBool::new(false), |_| true).is_err());
    }
}
