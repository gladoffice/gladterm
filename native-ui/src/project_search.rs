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
use globset::{GlobBuilder, GlobMatcher};
use grep_matcher::{LineTerminator, Matcher};
use grep_regex::{RegexMatcher, RegexMatcherBuilder};
use grep_searcher::{BinaryDetection, SearcherBuilder, sinks::UTF8};
use ignore::{WalkBuilder, WalkState};
use regex::{Regex, RegexBuilder};
use std::{
    borrow::Cow,
    collections::HashMap,
    io::{self, Read},
    ops::Range,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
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

#[derive(Clone, Debug)]
pub(crate) struct Hit {
    pub path: PathBuf,
    pub directory: bool,
    /// One-based line number, or None for a name match.
    pub line: Option<usize>,
    /// UTF-8 byte column in the original line, before clipping the preview.
    pub column: usize,
    /// The same column in characters.
    pub character: usize,
    pub text: String,
    /// Byte range in the preview.
    pub matched: Range<usize>,
}

#[derive(Default)]
pub(crate) struct Summary {
    pub skipped: usize,
    pub indexed: bool,
}

// Keep the editor's replacement semantics and project match semantics aligned.
// Half-boundaries handle searches for terms such as "C++" and "@user".
fn expression(query: &str, whole_word: bool, regex: bool) -> Cow<'_, str> {
    let source = if regex {
        Cow::Borrowed(query)
    } else {
        Cow::Owned(regex::escape(query))
    };
    if whole_word {
        Cow::Owned(format!(r"\b{{start-half}}(?:{source})\b{{end-half}}"))
    } else {
        source
    }
}

pub(crate) fn pattern(
    query: &str,
    case_sensitive: bool,
    whole_word: bool,
    regex: bool,
) -> Result<Regex, regex::Error> {
    RegexBuilder::new(&expression(query, whole_word, regex))
        .case_insensitive(!case_sensitive)
        .multi_line(true)
        .crlf(true)
        .build()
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

#[derive(Clone)]
struct Glob {
    path: bool,
    matcher: GlobMatcher,
}

impl Glob {
    fn new(pattern: &str, case_sensitive: bool) -> Result<Self, String> {
        let matcher = GlobBuilder::new(pattern)
            .literal_separator(true)
            .case_insensitive(!case_sensitive)
            .build()
            .map_err(|error| error.to_string())?
            .compile_matcher();
        Ok(Self {
            path: pattern.contains('/'),
            matcher,
        })
    }

    fn accepts(&self, relative: &Path) -> bool {
        if self.path {
            self.matcher.is_match(relative)
        } else {
            relative
                .file_name()
                .is_some_and(|s| self.matcher.is_match(s))
        }
    }
}

#[derive(Clone)]
enum Query {
    Name(Regex, bool, Option<String>),
    Wildcard(Glob),
    Contents(RegexMatcher),
}

impl Query {
    fn compile(options: &Options) -> Result<Self, String> {
        let Options {
            query,
            case_sensitive,
            whole_word,
            regex,
            ..
        } = options;
        // People type either separator on Windows. Names are compared with slashes.
        let typed;
        let query = if cfg!(windows) && !options.contents && !regex {
            typed = query.replace('\\', "/");
            &typed
        } else {
            query
        };
        if options.contents {
            let matcher = RegexMatcherBuilder::new()
                .case_insensitive(!case_sensitive)
                .multi_line(true)
                .crlf(true)
                .ban_byte(Some(0))
                .build(&expression(query, *whole_word, *regex))
                .map_err(|error| error.to_string())?;
            Ok(Self::Contents(matcher))
        } else if !regex && query.contains(['*', '?']) {
            Glob::new(query, *case_sensitive).map(Self::Wildcard)
        } else {
            let matcher = pattern(query, *case_sensitive, *whole_word, *regex)
                .map_err(|error| error.to_string())?;
            // Avoid invoking the Unicode regex engine on every ASCII filename.
            let ascii =
                (!regex && !whole_word && !case_sensitive && query.is_ascii() && query.len() <= 32)
                    .then(|| query.clone());
            Ok(Self::Name(matcher, query.contains('/'), ascii))
        }
    }

    fn name_hit(&self, relative: &Path, root: &Path, directory: bool) -> Option<Hit> {
        let text = relative.to_string_lossy();
        #[cfg(windows)]
        let slashes = text.replace('\\', "/");
        #[cfg(windows)]
        let compared = slashes.as_str();
        #[cfg(not(windows))]
        let compared = &*text;
        let name = compared.rsplit('/').next()?;
        let matched = match self {
            Self::Name(regex, full, ascii) => {
                let target = if *full { compared } else { name };
                let range = if let Some(needle) = ascii
                    && target.is_ascii()
                {
                    let i = target
                        .as_bytes()
                        .windows(needle.len())
                        .position(|w| w.eq_ignore_ascii_case(needle.as_bytes()))?;
                    i..i + needle.len()
                } else {
                    regex.find(target)?.range()
                };
                let offset = text.len() - target.len();
                offset + range.start..offset + range.end
            }
            Self::Wildcard(glob) if glob.accepts(relative) => {
                let len = if glob.path { text.len() } else { name.len() };
                text.len() - len..text.len()
            }
            _ => return None,
        };
        Some(Hit {
            path: root.join(relative),
            directory,
            line: None,
            column: 0,
            character: 0,
            text: text.into_owned(),
            matched,
        })
    }
}

/// A change of query should stop even a long scan with no matches.
struct Reader<'a, R> {
    input: R,
    stopped: &'a dyn Fn() -> bool,
}

impl<R: Read> Read for Reader<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if (self.stopped)() {
            Ok(0)
        } else {
            self.input.read(buf)
        }
    }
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

fn line_hit(path: &Path, number: u64, line: &str, matcher: &RegexMatcher) -> Option<Hit> {
    let line = line.trim_end_matches(['\n', '\r']);
    let m = matcher.find(line.as_bytes()).unwrap()?;
    // A user-supplied byte regex can match inside a UTF-8 character.
    let column = line.floor_char_boundary(m.start());
    let start = line.floor_char_boundary(column.saturating_sub(96));
    let end = line.ceil_char_boundary((column + 384).min(line.len()));
    Some(Hit {
        path: path.to_owned(),
        directory: false,
        line: Some(number as usize),
        column,
        character: line[..column].chars().count(),
        text: line[start..end].to_owned(),
        matched: column - start..line.ceil_char_boundary(m.end()).min(end) - start,
    })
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
            let matcher = Query::compile(&pass)?;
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
    let matcher = Query::compile(&options)?;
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
    let rules = !options.ignored;
    if rules && files::check_rules(root, true, true).is_err() {
        skipped.fetch_add(1, Relaxed);
        return WalkBuilder::empty();
    }
    let mut walk = WalkBuilder::new(root);
    walk.standard_filters(rules)
        .require_git(false)
        .hidden(!options.hidden)
        .same_file_system(true)
        .filter_entry(move |e| {
            let path = e.path();
            if e.file_name() == ".git"
                || target.as_ref().is_some_and(|t| !t.starts_with(path))
                || excluded.iter().any(|p| path.starts_with(p))
                || (mount.is_some() && file_index::sensitive(path))
            {
                return false;
            }
            if !e.file_type().is_some_and(|kind| kind.is_dir()) {
                return true;
            }
            if let Some(id) = mount
                && !files::directory_info(path).is_ok_and(|info| info.mount == id)
            {
                return false;
            }
            if rules && files::check_rules(path, false, true).is_err() {
                skipped.fetch_add(1, Relaxed);
                return false;
            }
            true
        });
    walk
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
    let done = AtomicBool::new(false);
    let stopped = || cancelled.load(Relaxed) || done.load(Relaxed);
    let emit = Mutex::new(emit);
    let publish = |hit| {
        let mut send = emit.lock().unwrap();
        if stopped() || !send(hit) {
            done.store(true, Relaxed);
            return false;
        }
        true
    };
    let walker = walk(options, root, exclusions, mount, None, skipped.clone())
        .threads(std::thread::available_parallelism().map_or(1, |n| n.get().min(4)))
        .build_parallel();

    walker.run(|| {
        // Each worker reuses one buffer across files. The heap bound applies
        // to an individual line, not a file. Drop all buffers after this query.
        let mut reader = SearcherBuilder::new()
            .line_terminator(LineTerminator::crlf())
            .binary_detection(BinaryDetection::quit(0))
            .heap_limit(Some(32 * 1024 * 1024))
            .build();
        let directory = &directory;
        // Keep the regex engine's scratch space local to this worker.
        let query = matcher.clone();
        let mut scratch = Vec::new();
        let filter = filter.as_ref();
        let excluded = excluded.as_ref();
        let skipped = &skipped;
        let publish = &publish;
        let stopped = &stopped;
        Box::new(move |result| {
            if stopped() {
                return WalkState::Quit;
            }
            let Ok(entry) = result else {
                skipped.fetch_add(1, Relaxed);
                return WalkState::Continue;
            };
            let Some(kind) = entry.file_type() else {
                return WalkState::Continue;
            };
            if entry.depth() == 0 || !(kind.is_dir() || kind.is_file()) {
                return WalkState::Continue;
            }
            let path = entry.path();
            let relative = path.strip_prefix(root).unwrap();
            if filter.is_some_and(|g| !g.accepts(relative)) {
                return WalkState::Continue;
            }
            let Query::Contents(matcher) = &query else {
                if let Some(hit) = query.name_hit(relative, root, kind.is_dir())
                    && !publish(hit)
                {
                    return WalkState::Quit;
                }
                return WalkState::Continue;
            };
            if kind.is_dir() {
                return WalkState::Continue;
            }
            let sink = UTF8(|number, line: &str| {
                Ok(line_hit(path, number, line, matcher).is_none_or(publish))
            });
            let result = if let Some(rope) = overlays.get(path) {
                let input = RopeReader {
                    chunks: rope.chunks(),
                    rest: &[],
                };
                reader.search_reader(matcher, Reader { input, stopped }, sink)
            } else {
                if let Some(excluded) = excluded
                    && files::link_info(entry.path()).is_ok_and(|meta| excluded.contains(&meta))
                {
                    return WalkState::Continue;
                }
                directory.open(relative).and_then(|mut file| {
                    let meta = file.metadata()?;
                    if !meta.is_file() || meta.len() == 0 || stopped() {
                        return Ok(());
                    }
                    // Search short files in one read. Reuse the allocation
                    // across files, keeping long streams interruptible. The
                    // slice searcher checks the first 64 KiB for binary data.
                    if meta.len() <= 64 * 1024 {
                        let len = meta.len() as usize;
                        if scratch.len() < len {
                            scratch.resize(len, 0);
                        }
                        file.read_exact(&mut scratch[..len])?;
                        return reader.search_slice(matcher, &scratch[..len], sink);
                    }
                    let input = file.take(meta.len());
                    reader.search_reader(matcher, Reader { input, stopped }, sink)
                })
            };
            if result.is_err() {
                skipped.fetch_add(1, Relaxed);
            }
            WalkState::Continue
        })
    });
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
