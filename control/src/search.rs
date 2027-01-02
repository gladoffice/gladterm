//! Walks a folder and matches names or lines of text. The desktop searches local
//! projects with it, and the helper on a host those of a window elsewhere.
use globset::{GlobBuilder, GlobMatcher};
use grep_matcher::{LineTerminator, Matcher};
use grep_regex::{RegexMatcher, RegexMatcherBuilder};
use grep_searcher::{BinaryDetection, SearcherBuilder, sinks::UTF8};
use ignore::{DirEntry, WalkBuilder, WalkState};
pub use ignore::{Match, gitignore};
use regex::{Regex, RegexBuilder};
use std::{
    borrow::Cow,
    fs::{self, File},
    io::{self, BufRead, Read},
    ops::Range,
    path::Path,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed},
    },
};

#[derive(Clone, Debug)]
pub struct Hit {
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

pub fn pattern(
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

#[derive(Clone)]
pub struct Glob {
    path: bool,
    matcher: GlobMatcher,
}

impl Glob {
    pub fn new(pattern: &str, case_sensitive: bool) -> Result<Self, String> {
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

    pub fn accepts(&self, relative: &Path) -> bool {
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
pub enum Query {
    Name(Regex, bool, Option<String>),
    Wildcard(Glob),
    Contents(RegexMatcher),
}

impl Query {
    /// Match lines of text.
    pub fn contents(
        query: &str,
        case_sensitive: bool,
        whole_word: bool,
        regex: bool,
    ) -> Result<Self, String> {
        let matcher = RegexMatcherBuilder::new()
            .case_insensitive(!case_sensitive)
            .multi_line(true)
            .crlf(true)
            .ban_byte(Some(0))
            .build(&expression(query, whole_word, regex))
            .map_err(|error| error.to_string())?;
        Ok(Self::Contents(matcher))
    }

    /// Match names, or paths if the query has a slash.
    pub fn names(
        query: &str,
        case_sensitive: bool,
        whole_word: bool,
        regex: bool,
    ) -> Result<Self, String> {
        // People type either separator on Windows. Names are compared with slashes.
        let typed;
        let query = if cfg!(windows) && !regex {
            typed = query.replace('\\', "/");
            &typed
        } else {
            query
        };
        if !regex && query.contains(['*', '?']) {
            return Glob::new(query, case_sensitive).map(Self::Wildcard);
        }
        let matcher =
            pattern(query, case_sensitive, whole_word, regex).map_err(|error| error.to_string())?;
        // Avoid invoking the Unicode regex engine on every ASCII filename.
        let ascii =
            (!regex && !whole_word && !case_sensitive && query.is_ascii() && query.len() <= 32)
                .then(|| query.to_owned());
        Ok(Self::Name(matcher, query.contains('/'), ascii))
    }

    pub fn name_hit(&self, relative: &Path, root: &Path, directory: bool) -> Option<Hit> {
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

/// The text of a hit ends this many bytes after the start of the match.
pub const PREVIEW: usize = 384;

fn line_hit(path: &Path, number: u64, line: &str, matcher: &RegexMatcher) -> Option<Hit> {
    let line = line.trim_end_matches(['\n', '\r']);
    let m = matcher.find(line.as_bytes()).unwrap()?;
    // A user-supplied byte regex can match inside a UTF-8 character.
    let column = line.floor_char_boundary(m.start());
    let start = line.floor_char_boundary(column.saturating_sub(96));
    let end = line.ceil_char_boundary((column + PREVIEW).min(line.len()));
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

pub const RULE_FILE_LIMIT: u64 = 1024 * 1024;

/// Refuse a folder whose rule files could block the walker or fill the memory.
/// The walker opens them itself, so a file can still change after this check.
/// `open` must not wait for the other end of a pipe.
pub fn check_rules(
    folder: &Path,
    parents: bool,
    dot_ignore: bool,
    open: fn(&Path) -> io::Result<File>,
) -> io::Result<()> {
    let check_file = |path: &Path, pointer: bool| -> io::Result<Option<String>> {
        let Ok(m) = fs::metadata(path) else {
            return Ok(None);
        };
        if m.is_dir() {
            return Ok(None);
        }
        let kind = io::ErrorKind::InvalidData;
        let invalid = || io::Error::new(kind, format!("{}: {kind}", path.display()));
        if !m.is_file() || m.len() > RULE_FILE_LIMIT {
            return Err(invalid());
        }
        if !pointer && m.len() != 0 {
            return Ok(None);
        }
        let Ok(mut file) = open(path) else {
            return Ok(None);
        };
        // A virtual file can report zero bytes even when it produces data.
        if m.len() == 0 {
            return match file.read(&mut [0])? {
                0 => Ok(None),
                _ => Err(invalid()),
            };
        }
        let mut lines = io::BufReader::new(file.take(RULE_FILE_LIMIT)).lines();
        Ok(lines.next().and_then(Result::ok))
    };

    let check = |dir: &Path| {
        check_file(&dir.join(".gitignore"), false)?;
        if dot_ignore {
            check_file(&dir.join(".ignore"), false)?;
        }
        // Match ignore's resolve_git_commondir, including its relative paths.
        let mut git = dir.join(".git");
        if let Some(line) = check_file(&git, true)?
            && let Some(real) = line.strip_prefix("gitdir: ").map(Path::new)
            && let Some(common) = check_file(&real.join("commondir"), true)?
        {
            git = if common.starts_with('.') {
                real.join(common)
            } else {
                common.into()
            };
        }
        check_file(&git.join("info/exclude"), false)?;
        Ok(())
    };
    if parents {
        folder.canonicalize()?.ancestors().try_for_each(check)
    } else {
        check(folder)
    }
}

/// Folders of the system that hold no files of a project.
pub fn is_virtual(folder: &Path) -> bool {
    ["/proc", "/sys", "/dev"]
        .iter()
        .any(|base| folder.starts_with(base))
}

/// Do not enter other file systems or `.git`. A mounted folder can still be the
/// root. `wanted` can leave out more, and learns whether an entry is a folder.
pub fn walk(
    root: &Path,
    hidden: bool,
    ignored: bool,
    skipped: Arc<AtomicUsize>,
    open: fn(&Path) -> io::Result<File>,
    wanted: impl Fn(&Path, bool) -> bool + Send + Sync + 'static,
) -> WalkBuilder {
    let rules = !ignored;
    if rules && check_rules(root, true, true, open).is_err() {
        skipped.fetch_add(1, Relaxed);
        return WalkBuilder::empty();
    }
    let mut walk = WalkBuilder::new(root);
    walk.standard_filters(rules)
        .require_git(false)
        .hidden(!hidden)
        .same_file_system(true)
        .filter_entry(move |entry: &DirEntry| {
            let path = entry.path();
            let folder = entry.file_type().is_some_and(|kind| kind.is_dir());
            if entry.file_name() == ".git" || !wanted(path, folder) {
                return false;
            }
            if folder && rules && check_rules(path, false, true, open).is_err() {
                skipped.fetch_add(1, Relaxed);
                return false;
            }
            true
        });
    walk
}

/// Where the text of a file comes from.
pub enum Source<'a> {
    File(File),
    Text(Box<dyn Read + 'a>),
    /// The caller knows that nothing matches.
    Skip,
}

/// Match everything in `walk`, which starts at `root`. `open` gets each path and
/// the part of it below the root. Returning false from `emit` stops all workers.
#[allow(clippy::too_many_arguments)]
pub fn scan<'a>(
    walk: &mut WalkBuilder,
    root: &Path,
    query: &Query,
    filter: Option<&Glob>,
    skipped: &AtomicUsize,
    cancelled: &(dyn Fn() -> bool + Sync),
    open: &(dyn Fn(&Path, &Path) -> io::Result<Source<'a>> + Sync),
    emit: &mut (impl FnMut(Hit) -> bool + Send),
) {
    let done = AtomicBool::new(false);
    let stopped = || cancelled() || done.load(Relaxed);
    let emit = Mutex::new(emit);
    let publish = |hit| {
        let mut send = emit.lock().unwrap();
        if stopped() || !send(hit) {
            done.store(true, Relaxed);
            return false;
        }
        true
    };
    let walker = walk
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
        // Keep the regex engine's scratch space local to this worker.
        let query = query.clone();
        let mut scratch = Vec::new();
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
            let result = open(path, relative).and_then(|source| {
                let mut file = match source {
                    Source::File(file) => file,
                    Source::Text(input) => {
                        return reader.search_reader(matcher, Reader { input, stopped }, sink);
                    }
                    Source::Skip => return Ok(()),
                };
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
            });
            if result.is_err() {
                skipped.fetch_add(1, Relaxed);
            }
            WalkState::Continue
        })
    });
}
