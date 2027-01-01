//! `gladterm search`
use super::{Answer, Order, settings::found};
use crate::{
    file_index::manager::{self, Action as Index, Catalog},
    history::{self, Filter, Role},
    platform::{files, process},
    project_search,
    tabs::{
        Tabs,
        find::{CHANGED, Id, pattern_hits},
        project::Preset,
        search_window::{Request, Section as Shows},
    },
    views::editor_views,
    wire::{SessionList, Transcript},
};
use anyhow::{Result, ensure};
use crop::Rope;
use futures_util::{StreamExt, stream};
use gladterm_control::{
    Action as Cmd,
    commands::{
        Code, Failure, FilePath,
        search::{
            ConversationHit, ConversationHits, FileHit, FileHits, InWindow, IndexInfo, IndexList,
            Period, Section, Shown, Speaker, State, TerminalHit, TerminalHits,
        },
    },
    permission::Level,
};
use gpui::{AppContext as _, Context, Window};
use serde::Serialize;
use std::{
    collections::HashMap,
    io::Read,
    path::{Path, PathBuf},
    sync::{Arc, atomic::AtomicBool},
};

const MOST: usize = 10_000;
/// One reply stays below this as JSON, even with much context.
const MOST_BYTES: usize = 8 * 1024 * 1024;
/// Room for everything in a reply but its matches, such as a long path.
const REST_BYTES: usize = 64 * 1024;
/// A minified file or a wrapped line can be as long as it wants.
const LINE_BYTES: usize = 2000;
const CONTEXT: usize = 20;
/// Context from larger files is left out.
const FILE_BYTES: u64 = 16 * 1024 * 1024;

fn at_most(value: Option<usize>, usual: usize, most: usize, name: &str) -> Result<usize> {
    let value = value.unwrap_or(usual);
    if value > most {
        return Err(Failure::usage(format!("Use at most {most} for {name}.")).into());
    }
    Ok(value)
}

fn limit(value: Option<usize>, usual: usize) -> Result<usize> {
    let limit = at_most(value, usual, MOST, "--limit")?;
    if limit == 0 {
        return Err(Failure::usage("Use at least 1 for --limit.").into());
    }
    Ok(limit)
}

fn not_empty(query: &str) -> Result<()> {
    if query.trim().is_empty() {
        return Err(Failure::usage("Enter a text to search for.").into());
    }
    Ok(())
}

fn pattern(query: &str, case: bool, word: bool, regex: bool) -> Result<regex::Regex> {
    not_empty(query)?;
    project_search::pattern(query, case, word, regex).map_err(|e| invalid(&e).into())
}

fn invalid(error: &regex::Error) -> Failure {
    let text = error.to_string();
    let reason = text.lines().last().unwrap_or_default();
    Failure::usage(format!(
        "Invalid pattern: {}",
        reason.trim_start_matches("error: ")
    ))
}

/// The part of a line around a byte.
fn cut(line: &str, at: usize) -> &str {
    if line.len() <= LINE_BYTES {
        return line;
    }
    let start = line.floor_char_boundary(at.saturating_sub(LINE_BYTES / 4));
    &line[start..line.floor_char_boundary(start + LINE_BYTES)]
}

/// The lines around one, by index.
fn around<'a>(
    line: usize,
    count: usize,
    total: usize,
    get: impl Fn(usize) -> &'a str,
) -> [Vec<String>; 2] {
    let take = |range: std::ops::Range<usize>| range.map(|i| cut(get(i), 0).to_owned()).collect();
    [
        take(line.saturating_sub(count)..line.min(total)),
        take((line + 1).min(total)..(line + 1 + count).min(total)),
    ]
}

/// How much of a reply this takes. Quotes and control characters grow.
fn size(value: &impl Serialize) -> usize {
    serde_json::to_vec(value).map_or(0, |json| json.len() + 1)
}

/// Ends the list at the limit and says whether anything is missing.
struct Budget {
    left: usize,
    bytes: usize,
    truncated: bool,
}

impl Budget {
    fn new(limit: usize) -> Self {
        Self {
            left: limit,
            bytes: MOST_BYTES - REST_BYTES,
            truncated: false,
        }
    }

    fn take(&mut self, bytes: usize) -> bool {
        self.truncated |= self.left == 0 || bytes > self.bytes;
        if !self.truncated {
            self.left -= 1;
            self.bytes -= bytes;
        }
        !self.truncated
    }
}

/// A terminal to search.
struct Place {
    id: Id,
    path: String,
    host: Option<String>,
    pane: Option<u64>,
    tab: Option<usize>,
    title: String,
}

/// Which terminals to search and how.
struct Terminals {
    current: bool,
    panes: Vec<u64>,
    tabs: Vec<usize>,
    sessions: Vec<u64>,
    all: bool,
    regex: regex::Regex,
    limit: usize,
    context: usize,
}

fn terminal_hits(
    place: &Place,
    transcript: &Transcript,
    ask: &Terminals,
    budget: &mut Budget,
    matches: &mut Vec<TerminalHit>,
) {
    let lines = &transcript.lines;
    for hit in pattern_hits(transcript, &ask.regex) {
        let line = &lines[hit.line].1;
        let text = cut(line, hit.first.start).to_owned();
        let [before, after] = around(hit.line, ask.context, lines.len(), |i| &lines[i].1);
        let hit = TerminalHit {
            session: place.id.1,
            instance: place.id.0.clone(),
            host: place.host.clone(),
            pane: place.pane,
            tab: place.tab,
            title: place.title.clone(),
            line: hit.line + 1,
            column: line[..hit.first.start].chars().count() + 1,
            text,
            before,
            after,
        };
        if !budget.take(size(&hit)) {
            return;
        }
        matches.push(hit);
    }
}

/// Read and search the terminals four at a time, in the given order.
async fn read_terminals(places: Vec<Place>, ask: Terminals) -> Result<TerminalHits> {
    let mut found = TerminalHits {
        matches: vec![],
        searched: 0,
        unavailable: vec![],
        truncated: false,
    };
    let mut budget = Budget::new(ask.limit);
    let mut transcripts = stream::iter(places)
        .map(|place| async move {
            let transcript = Transcript::load(&place.path, &place.id.0, place.id.1).await;
            (place, transcript)
        })
        .buffered(4);
    while let Some((place, transcript)) = transcripts.next().await {
        match transcript {
            Ok(transcript) => {
                found.searched += 1;
                terminal_hits(&place, &transcript, &ask, &mut budget, &mut found.matches);
                if budget.truncated {
                    break;
                }
            }
            Err(e) => {
                let reason = format!("Session {}: {e}", place.id.1);
                budget.bytes = budget.bytes.saturating_sub(size(&reason));
                found.unavailable.push(reason);
            }
        }
    }
    found.truncated = budget.truncated;
    if found.searched == 0
        && let Some(reason) = found.unavailable.first()
    {
        return Err(Failure::new(Code::Failed, reason).into());
    }
    Ok(found)
}

/// The session with this number in a pane. A pane can still show a terminal of a
/// service that ended, and the new one uses the same path and numbers.
fn local_place<'a>(
    places: &'a [Place],
    number: u64,
    path: &str,
    instance: Option<&str>,
) -> Option<&'a Place> {
    places.iter().find(|place| {
        place.id.1 == number && place.path == path && instance.is_none_or(|own| place.id.0 == own)
    })
}

/// Add sessions without a pane in this window.
async fn add_sessions(
    places: &mut Vec<Place>,
    services: &[(String, Option<String>)],
    wanted: &[u64],
    all: bool,
) -> Result<()> {
    for (i, (path, host)) in services.iter().enumerate() {
        let list = match SessionList::load(path).await {
            Ok(list) => list,
            // The local service comes first. A host can be offline.
            Err(_) if i > 0 => continue,
            Err(e) => return Err(e.into()),
        };
        for entry in list.entries {
            let id = (list.instance.clone(), entry.id);
            if !(all || wanted.contains(&entry.id)) || places.iter().any(|p| p.id == id) {
                continue;
            }
            places.push(Place {
                id,
                path: path.clone(),
                host: host.clone(),
                pane: None,
                tab: None,
                title: entry
                    .name
                    .or(entry.agent)
                    .or(entry.program)
                    .unwrap_or_default(),
            });
        }
    }
    if let Some(missing) = wanted
        .iter()
        .find(|id| !places.iter().any(|p| p.id.1 == **id && p.host.is_none()))
    {
        let error = format!("Session {missing} does not exist. See terminal list.");
        return Err(Failure::missing(error).into());
    }
    Ok(())
}

/// The lines of one file, from an editor if it has unsaved changes.
#[derive(Default)]
struct Lines {
    path: PathBuf,
    lines: Vec<String>,
}

impl Lines {
    fn load(&mut self, path: &Path, open: &HashMap<PathBuf, Rope>) {
        if self.path == path {
            return;
        }
        path.clone_into(&mut self.path);
        let text = if let Some(rope) = open.get(path) {
            (rope.byte_len() as u64 <= FILE_BYTES).then(|| rope.to_string())
        } else {
            let mut text = String::new();
            files::open_no_follow(path)
                .and_then(|file| file.take(FILE_BYTES + 1).read_to_string(&mut text))
                .is_ok_and(|bytes| bytes as u64 <= FILE_BYTES)
                .then_some(text)
        };
        self.lines = text
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect();
    }

    /// The file can have changed since the search, or have another encoding.
    fn around(&self, hit: &FileHit, count: usize) -> [Vec<String>; 2] {
        let Some(line) = hit.line.and_then(|line| line.checked_sub(1)) else {
            return [vec![], vec![]];
        };
        if !self.lines.get(line).is_some_and(|s| s.contains(&hit.text)) {
            return [vec![], vec![]];
        }
        around(line, count, self.lines.len(), |i| &self.lines[i])
    }
}

fn search_files(
    options: project_search::Options,
    open: HashMap<PathBuf, Rope>,
    limit: usize,
    context: usize,
    cancelled: &AtomicBool,
) -> Result<FileHits> {
    let directory = (!options.all_indexed).then(|| options.root.display().to_string());
    if directory.is_some() && !options.root.is_dir() {
        let error = format!("{} is not a folder.", options.root.display());
        return Err(Failure::missing(error).into());
    }
    let mut budget = Budget::new(limit);
    let mut hits = vec![];
    let summary = project_search::search(options, open.clone(), cancelled, |hit| {
        let path = hit.path;
        let hit = FileHit {
            path: path.display().to_string(),
            directory: hit.directory,
            line: hit.line,
            column: hit.line.map(|_| hit.character + 1),
            text: hit.text,
            before: vec![],
            after: vec![],
        };
        let more = budget.take(size(&hit));
        if more {
            hits.push((path, hit));
        }
        more
    })
    .map_err(Failure::usage)?;
    let mut lines = Lines::default();
    let mut matches = Vec::with_capacity(hits.len());
    // The first ones with their context matter more than the last ones.
    let mut full = Budget::new(limit);
    for (path, mut hit) in hits {
        if context > 0 && hit.line.is_some() {
            lines.load(&path, &open);
            [hit.before, hit.after] = lines.around(&hit, context);
        }
        if !full.take(size(&hit)) {
            break;
        }
        matches.push(hit);
    }
    Ok(FileHits {
        directory,
        matches,
        skipped: summary.skipped,
        indexed: summary.indexed,
        truncated: budget.truncated || full.truncated,
    })
}

fn conversations(
    limit: usize,
    search: impl FnOnce(&mut dyn FnMut(history::Hit) -> bool) -> Result<history::Report>,
) -> Result<ConversationHits> {
    let mut hits: Vec<history::Hit> = vec![];
    let report = search(&mut |hit| {
        hits.push(hit);
        // Newer results replace earlier ones. Drop those now and then.
        if hits.len() >= 2 * limit {
            history::newest_first(&mut hits, limit, |hit| hit.time);
        }
        true
    })?;
    history::newest_first(&mut hits, limit, |hit| hit.time);
    let mut budget = Budget::new(limit);
    let matches = hits
        .into_iter()
        .map(|hit| ConversationHit {
            agent: hit.saved_by().map_or("", |agent| agent.program()).into(),
            speaker: match hit.role {
                Role::User => "user",
                Role::Assistant => "assistant",
            }
            .into(),
            at: hit.at(),
            conversation: hit.session,
            time: hit.timestamp,
            directory: hit.cwd.map(|path| path.display().to_string()),
            text: hit.excerpt.text,
        })
        .take_while(|hit| budget.take(size(hit)))
        .collect();
    Ok(ConversationHits {
        matches,
        skipped: report.skipped,
        truncated: report.limited || budget.truncated,
        warning: report.problem.map(|problem| problem.to_string()),
    })
}

fn index_list(catalog: Catalog) -> IndexList {
    IndexList {
        indexes: catalog
            .entries
            .into_iter()
            .map(|entry| IndexInfo {
                directory: entry.root.display().to_string(),
                contents: entry.contents,
                entries: entry.stats.entries,
                bytes: entry.stats.bytes,
                skipped: entry.stats.skipped as u64,
            })
            .collect(),
        excluded: catalog
            .excluded
            .iter()
            .map(|path| path.display().to_string())
            .collect(),
        refresh: catalog.automatic,
    }
}

/// Run a blocking search off the UI thread. It stops when the caller leaves.
fn blocking<T: Serialize + Send + 'static>(
    work: impl FnOnce(&AtomicBool) -> Result<T> + Send + 'static,
    cx: &mut Context<Tabs>,
) -> Result<Answer> {
    let task = cx.spawn(async move |_, cx| {
        let running = process::CancelOnDrop::default();
        let cancelled: Arc<AtomicBool> = running.flag();
        let result = cx.background_spawn(async move { work(&cancelled) }).await;
        drop(running);
        result
    });
    Answer::later(task, cx)
}

impl Tabs {
    pub(super) fn search_command(
        &mut self,
        request: InWindow,
        order: &Order,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Answer> {
        match request {
            InWindow::Terminals {
                query,
                current,
                pane,
                tab,
                session,
                all,
                case,
                word,
                regex,
                limit: most,
                context,
            } => {
                let ask = Terminals {
                    current,
                    panes: pane,
                    tabs: tab,
                    sessions: session,
                    all,
                    regex: pattern(&query, case, word, regex)?,
                    limit: limit(most, 200)?,
                    context: at_most(context, 0, CONTEXT, "--context")?,
                };
                self.search_terminals(ask, order, w, cx)
            }
            InWindow::Files {
                query,
                directory,
                all,
                names,
                contents,
                case,
                word,
                regex,
                glob,
                hidden,
                ignored,
                indexed,
                limit: most,
                context,
            } => {
                not_empty(&query)?;
                let limit = limit(most, 200)?;
                let context = at_most(context, 0, CONTEXT, "--context")?;
                if names && contents || all && directory.is_some() {
                    let error =
                        "Use only one of --names and --contents, and of --all and --directory.";
                    return Err(Failure::usage(error).into());
                }
                let root = match directory {
                    Some(FilePath(path)) => path.into(),
                    None if all => PathBuf::new(),
                    None => process::working_directory(order.pid)
                        .map_err(|_| Failure::usage("Choose a folder with --directory DIR."))?,
                };
                let options = project_search::Options {
                    root,
                    query,
                    contents: !names,
                    include_names: !names && !contents,
                    case_sensitive: case,
                    whole_word: word,
                    regex,
                    hidden,
                    ignored,
                    indexed: indexed || all,
                    all_indexed: all,
                    glob: glob.unwrap_or_default(),
                };
                let mut open = HashMap::new();
                if options.contents {
                    for views in editor_views(cx) {
                        open.extend(views.read(cx).unsaved_documents(cx));
                    }
                }
                blocking(
                    move |cancelled| search_files(options, open, limit, context, cancelled),
                    cx,
                )
            }
            InWindow::Conversations {
                query,
                directory,
                agent,
                speaker,
                time,
                conversation,
                case,
                word,
                regex,
                limit: most,
            } => {
                // Report a wrong expression before the search starts.
                pattern(&query, case, word, regex)?;
                let limit = limit(most, 50)?;
                let query = history::Query {
                    text: query,
                    case_sensitive: case,
                    whole_word: word,
                    regex,
                    filter: Filter {
                        agent: agent.map(super::agent::saved_agent),
                        role: speaker.map(|speaker| match speaker {
                            Speaker::User => Role::User,
                            Speaker::Assistant => Role::Assistant,
                        }),
                        since: time.and_then(|time| {
                            let period = match time {
                                Period::Today => history::Period::Today,
                                Period::Week => history::Period::Week,
                                Period::Month => history::Period::Month,
                                Period::Year => history::Period::Year,
                            };
                            period.start(&jiff::Zoned::now())
                        }),
                        session: conversation.unwrap_or_default(),
                    },
                };
                blocking(
                    move |cancelled| {
                        let root = directory.as_ref().map(|path| Path::new(&path.0));
                        conversations(limit, |emit| {
                            history::search(&query, root, limit, cancelled, emit)
                                .map_err(|e| invalid(&e).into())
                        })
                    },
                    cx,
                )
            }
            InWindow::Edits { file, limit: most } => {
                let limit = limit(most, 50)?;
                blocking(
                    move |cancelled| {
                        conversations(limit, |emit| {
                            let file = Path::new(&file.0);
                            Ok(history::related_file(file, limit, cancelled, emit))
                        })
                    },
                    cx,
                )
            }
            InWindow::Go { line, column, text } => {
                if line == 0 || column == Some(0) {
                    return Err(Failure::usage("Lines and columns count from 1.").into());
                }
                self.search_go(line - 1, column.map_or(0, |c| c - 1), text, order, w, cx)
            }
            request @ InWindow::Window { .. } => self.search_window(request, order, w, cx),
            InWindow::Close {} => {
                let window = self
                    .search
                    .window()
                    .ok_or_else(|| Failure::missing("The search window is not open."))?;
                // Drawing and closing it must not read this window meanwhile.
                let closed = cx.spawn(async move |_, cx| {
                    window.update(cx, |search, w, _| {
                        ensure!(
                            !search.section.saving(),
                            "The search window is saving files. Try again when it is done."
                        );
                        w.remove_window();
                        Ok(())
                    })?
                });
                Answer::later(closed, cx)
            }
            InWindow::Indexes {} => blocking(|_| Ok(index_list(manager::load()?)), cx),
            InWindow::Index {
                directory: FilePath(path),
                contents,
                delete,
            } => index(
                if delete {
                    Index::Delete(path.into(), contents)
                } else {
                    Index::Build(path.into(), contents)
                },
                cx,
            ),
            InWindow::Exclude {
                directory: FilePath(path),
                undo,
            } => index(
                if undo {
                    Index::Include(path.into())
                } else {
                    Index::Exclude(path.into())
                },
                cx,
            ),
            InWindow::Refresh { state } => index(Index::Automatic(state == State::On), cx),
        }
    }

    fn search_terminals(
        &mut self,
        ask: Terminals,
        order: &Order,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Answer> {
        let mut known: Vec<Place> = self
            .find_sources(cx)
            .0
            .into_iter()
            .map(|source| {
                let tab = source.key.and_then(|pane| self.tab_with(pane));
                Place {
                    id: source.id,
                    path: source.path,
                    host: source.host,
                    pane: source.key,
                    tab: tab.map(|tab| tab + 1),
                    title: tab.map_or_else(String::new, |tab| self.tab_title(tab, cx)),
                }
            })
            .collect();
        let local = self.command_service()?;
        let id_of = |pane: u64| {
            let view = &self.terminal_in(pane)?.read(cx).view;
            Some((view.instance.clone(), view.id))
        };
        let mut wanted: Vec<Id> = Vec::new();
        for pane in &ask.panes {
            wanted.push(id_of(*pane).ok_or_else(|| {
                Failure::missing(format!("Pane {pane} has no terminal. See pane list."))
            })?);
        }
        for tab in &ask.tabs {
            let group = tab
                .checked_sub(1)
                .and_then(|i| self.groups.get(i))
                .ok_or_else(|| {
                    Failure::missing(format!("There is no tab {tab}. See pane list."))
                })?;
            group
                .tree
                .for_each_pane(&mut |pane| wanted.extend(id_of(pane)));
        }
        let caller = order.call.caller.as_deref().and_then(|claim| {
            let (instance, session) = claim.split_once(':')?;
            Some((instance.to_owned(), session.parse().ok()?))
        });
        let chosen =
            ask.all || !ask.panes.is_empty() || !ask.tabs.is_empty() || !ask.sessions.is_empty();
        if ask.current || !chosen {
            let active = || id_of(order.selected?);
            wanted.push(match caller {
                Some(id) => id,
                None if ask.current => {
                    return Err(Failure::missing("The caller has no terminal here.").into());
                }
                None => active().ok_or_else(|| {
                    Failure::missing("Select a terminal or choose one with --pane N.")
                })?,
            });
        }
        // Prefer the panes of this window for sessions of this computer.
        let mut numbers = ask.sessions.clone();
        numbers.retain(|number| {
            let place = local_place(&known, *number, &local, order.instance.as_deref());
            wanted.extend(place.map(|p| p.id.clone()));
            place.is_none()
        });
        // The caller's session can be in another window.
        for id in &wanted {
            if !known.iter().any(|place| place.id == *id) {
                known.push(Place {
                    id: id.clone(),
                    path: local.clone(),
                    host: None,
                    pane: None,
                    tab: None,
                    title: String::new(),
                });
            }
        }
        let mut services = vec![(local, None)];
        if ask.all {
            for place in &known {
                if !services.iter().any(|(path, _)| *path == place.path) {
                    services.push((place.path.clone(), place.host.clone()));
                }
            }
        } else {
            known.retain(|place| wanted.contains(&place.id));
        }
        // One question for everything. The own terminal needs none.
        let allowed = match (&known[..], &numbers[..]) {
            ([place], []) if !ask.all && place.host.is_none() => match place.pane {
                Some(pane) => self.permit(order, Level::Read, Some(pane), w, cx)?,
                None => self.permit_session(order, Level::Read, place.id.1, w, cx)?,
            },
            ([], [session]) if !ask.all => {
                self.permit_session(order, Level::Read, *session, w, cx)?
            }
            _ => self.permit(order, Level::Read, None, w, cx)?,
        };
        Answer::background(
            async move {
                allowed.await?;
                if ask.all || !numbers.is_empty() {
                    add_sessions(&mut known, &services, &numbers, ask.all).await?;
                }
                read_terminals(known, ask).await
            },
            cx,
        )
    }

    fn search_go(
        &mut self,
        line: usize,
        column: usize,
        text: Option<String>,
        order: &Order,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Answer> {
        const MOVED: &str = "The line no longer contains the text. Search again.";
        let pane = order.pane()?;
        let focus = order.focus;
        let id = self.terminal_with(pane, None, cx)?;
        let task = cx.spawn_in(w, async move |this, cx| {
            // New output can move the line between reading it and scrolling.
            for _ in 0..5 {
                let path = this.update(cx, |tabs, cx| {
                    tabs.terminal_with(pane, Some(&id), cx)?;
                    let page = tabs.terminal_in(pane).unwrap().read(cx);
                    Ok::<_, Failure>(page.route.path().to_owned())
                })??;
                let wanted = id.clone();
                let transcript = cx
                    .background_spawn(
                        async move { Transcript::load(&path, &wanted.0, wanted.1).await },
                    )
                    .await?;
                let Some((_, shown)) = transcript.lines.get(line) else {
                    let error = format!("The terminal has {} lines.", transcript.lines.len());
                    return Err(Failure::missing(error).into());
                };
                if text.as_ref().is_some_and(|text| !shown.contains(text)) {
                    return Err(Failure::missing(MOVED).into());
                }
                let byte = shown
                    .char_indices()
                    .nth(column)
                    .map_or(shown.len(), |(at, _)| at);
                let delta = transcript.jump_delta(line, byte);
                let reply = this.update(cx, |tabs, cx| {
                    tabs.terminal_with(pane, Some(&id), cx)?;
                    if focus && let Some(reason) = tabs.cannot_show(cx) {
                        return Err(Failure::denied(reason));
                    }
                    let page = tabs.terminal_in(pane).unwrap().read(cx);
                    page.view
                        .jump(delta, transcript.seq)
                        .map_err(|e| Failure::new(Code::Failed, e))
                })??;
                match reply.recv().await {
                    Ok(Ok(_)) => {}
                    Ok(Err(e)) if e == CHANGED => continue,
                    Ok(Err(e)) => return Err(Failure::new(Code::Failed, e).into()),
                    Err(_) => {
                        let error = "The terminal disconnected.";
                        return Err(Failure::new(Code::Unknown, error).into());
                    }
                }
                if focus {
                    this.update_in(cx, |tabs, w, cx| {
                        tabs.terminal_with(pane, Some(&id), cx)?;
                        if let Some(reason) = tabs.cannot_show(cx) {
                            return Err(Failure::denied(reason));
                        }
                        tabs.reveal(pane, w, cx);
                        w.activate_window();
                        Ok(())
                    })??;
                }
                return Ok(Shown {
                    pane,
                    line: line + 1,
                    text: cut(shown, byte).to_owned(),
                });
            }
            anyhow::bail!("The output changes too fast to scroll. Try again when it is quiet.")
        });
        Answer::later(task, cx)
    }

    /// The session in this pane, still the same one and controlled from here.
    fn terminal_with(&self, pane: u64, id: Option<&Id>, cx: &gpui::App) -> Result<Id, Failure> {
        let Some(page) = self.terminal_in(pane) else {
            return Err(Failure::missing(format!(
                "Pane {pane} has no terminal. See pane list."
            )));
        };
        let view = &page.read(cx).view;
        let found = (view.instance.clone(), view.id);
        if id.is_some_and(|id| *id != found) {
            return Err(Failure::missing("The pane now has another terminal."));
        }
        if view.watching() {
            return Err(Failure::denied(
                "This window only watches the terminal. Take control of it first.",
            ));
        }
        Ok(found)
    }

    fn search_window(
        &mut self,
        request: InWindow,
        order: &Order,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Answer> {
        let InWindow::Window {
            query,
            section,
            directory,
            all,
            case,
            word,
            regex,
            names,
            glob,
            hidden,
            ignored,
            indexed,
            edits,
            conversation,
            at,
        } = request
        else {
            unreachable!()
        };
        let usage = |text: &str| Err(Failure::usage(text).into());
        let saved = edits.is_some() || conversation.is_some();
        let section = section.unwrap_or(if saved {
            Section::Conversations
        } else {
            Section::Terminals
        });
        if edits.is_some() && (conversation.is_some() || query.is_some())
            || conversation.is_none() && at.is_some()
            || saved && section != Section::Conversations
        {
            return usage("--edits and --conversation ID [--at N] do not go with other searches.");
        }
        if section != Section::Files && (names || glob.is_some() || hidden || ignored || indexed) {
            return usage(
                "--names, --glob, --hidden, --ignored and --indexed need --section files.",
            );
        }
        if matches!(section, Section::Commands | Section::Help)
            && (query.is_some() || directory.is_some() || all || case || word || regex)
        {
            return usage("The sections commands and help take no text or other options.");
        }
        if section == Section::Terminals && (word || directory.is_some()) {
            return usage("--word and --directory need --section files or conversations.");
        }
        if all && directory.is_some() {
            return usage("Use only one of --all and --directory.");
        }
        if let Some(query) = &query {
            pattern(query, case, word, regex)?;
            if query.contains('\n') {
                return usage("Search for one line.");
            }
        }
        if self.search.window().is_none() && !order.focus {
            return usage("A new search window takes the keyboard. Add --focus to open it.");
        }
        if let Some(reason) = self.blocked(cx) {
            return Err(Failure::denied(reason).into());
        }
        let focus = order.focus;
        let preset = Preset {
            query,
            folder: directory.map(|path| path.0),
            glob,
            names,
            case,
            word,
            regex,
            hidden,
            ignored,
            all,
            indexed,
        };
        let task = cx.spawn_in(w, async move |this, cx| {
            let hit = match conversation {
                Some(id) => Some(
                    cx.background_spawn(async move { history::locate(&id, at) })
                        .await
                        .map_err(Failure::from)?,
                ),
                None => None,
            };
            let (done, shown) = async_channel::bounded(1);
            this.update_in(cx, |tabs, w, cx| {
                // It can have closed while the conversation was looked up.
                if tabs.search.window().is_none() && !focus {
                    return Err(Failure::missing("The search window closed."));
                }
                // Without any option the section shows its last inputs.
                let given = preset != Preset::default();
                let mut preset = preset;
                if given && preset.folder.is_none() {
                    preset.folder = Some(tabs.project_root(cx).display().to_string());
                }
                let request = match (section, edits) {
                    (_, Some(FilePath(path))) => Request::Related(path.into()),
                    (Section::Terminals, _) if given => Request::Terminal,
                    (Section::Terminals, _) => Request::Section(Cmd::Search),
                    (Section::Files, _) => Request::Section(Cmd::FileSearch),
                    (Section::Conversations, _) => Request::Section(Cmd::HistorySearch),
                    (Section::Commands, _) => Request::Section(Cmd::Palette),
                    (Section::Help, _) => Request::Section(Cmd::Help),
                };
                let related = matches!(request, Request::Related(_));
                let found = hit.is_some();
                tabs.show_search(
                    request,
                    focus,
                    Box::new(move |search, w, cx| {
                        match &mut search.section {
                            Shows::Find(find) if given => {
                                find.preset(preset.query, case, regex, all, cx);
                            }
                            Shows::Project(project) if !related => {
                                if given {
                                    project.preset(preset, cx);
                                } else if found {
                                    project.leave_current(cx);
                                }
                                if let Some(hit) = hit {
                                    project.open_conversation(hit, w, cx);
                                }
                            }
                            _ => {}
                        }
                        search.follow_waiting(cx);
                        if given || found {
                            search.borrow(cx);
                        }
                        let _ = done.try_send(());
                    }),
                    w,
                    cx,
                );
                Ok(())
            })??;
            shown.recv().await.map_err(|_| {
                Failure::new(
                    Code::Failed,
                    "The search window has unfinished work or did not open. Check it and try again.",
                )
            })?;
            Ok(())
        });
        Answer::later(task, cx)
    }
}

fn index(action: Index, cx: &mut Context<Tabs>) -> Result<Answer> {
    blocking(
        move |cancelled| {
            if let Index::Build(path, _) = &action {
                found(&path.to_string_lossy())?;
            }
            Ok(index_list(manager::apply(action, cancelled)?))
        },
        cx,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place() -> Place {
        Place {
            id: ("i".into(), 7),
            path: String::new(),
            host: None,
            pane: Some(2),
            tab: Some(1),
            title: "Build".into(),
        }
    }

    fn ask(query: &str, limit: usize, context: usize) -> Terminals {
        Terminals {
            current: false,
            panes: vec![],
            tabs: vec![],
            sessions: vec![],
            all: false,
            regex: pattern(query, false, true, false).unwrap(),
            limit,
            context,
        }
    }

    fn transcript(lines: &[&str]) -> Transcript {
        Transcript {
            seq: 1,
            offset: 0,
            lines: lines.iter().map(|line| (0, (*line).into())).collect(),
            wraps: vec![],
        }
    }

    #[test]
    fn a_number_means_the_session_of_the_running_service() {
        let of = |instance: &str, pane| Place {
            id: (instance.into(), 1),
            pane: Some(pane),
            ..place()
        };
        let places = [of("ended", 2), of("running", 3)];
        let pane = |places, own| local_place(places, 1, "", own).and_then(|p| p.pane);
        assert_eq!(pane(&places, Some("running")), Some(3));
        // No pane has it, so the running service is asked.
        assert_eq!(pane(&places[..1], Some("running")), None);
        assert_eq!(pane(&places, None), Some(2));
    }

    #[test]
    fn terminal_matches_name_line_column_and_context_newest_first() {
        let text = transcript(&["中文 Error one", "errors", "b", "an error", "end"]);
        let find = |limit, context| {
            let mut budget = Budget::new(limit);
            let mut matches = vec![];
            let ask = ask("error", limit, context);
            terminal_hits(&place(), &text, &ask, &mut budget, &mut matches);
            (matches, budget.truncated)
        };
        let (hits, truncated) = find(9, 1);
        assert!(!truncated);
        let places: Vec<_> = hits.iter().map(|hit| (hit.line, hit.column)).collect();
        assert_eq!(places, [(4, 4), (1, 4)]);
        assert_eq!(hits[0].before, ["b"]);
        assert_eq!(hits[0].after, ["end"]);
        assert_eq!(hits[1].before, Vec::<String>::new());
        let (hits, truncated) = find(1, 0);
        assert!(truncated && hits.len() == 1 && hits[0].line == 4);
        assert!(!find(2, 0).1);
    }

    #[test]
    fn long_lines_are_cut_around_the_match() {
        let line = format!("{}needle{}", "中".repeat(5000), "文".repeat(5000));
        let shown = cut(&line, line.find("needle").unwrap());
        assert!(shown.contains("needle") && shown.len() <= LINE_BYTES);
        assert_eq!(cut("short", 3), "short");
    }

    #[test]
    fn limits_and_patterns_are_checked_first() {
        assert_eq!(limit(None, 50).unwrap(), 50);
        for value in [0, MOST + 1] {
            assert!(limit(Some(value), 50).is_err());
        }
        assert!(pattern("(", false, false, true).is_err());
        assert!(pattern(" ", false, false, false).is_err());
    }

    #[test]
    fn file_context_needs_the_line_that_was_found() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.txt");
        std::fs::write(&path, "one\ntwo needle\nthree\n").unwrap();
        let options = project_search::Options {
            root: dir.path().into(),
            query: "needle".into(),
            contents: true,
            ..Default::default()
        };
        let running = AtomicBool::new(false);
        let found = search_files(options, HashMap::new(), 5, 2, &running).unwrap();
        let hit = &found.matches[0];
        assert_eq!((hit.line, hit.column), (Some(2), Some(5)));
        assert_eq!(
            (&hit.before[..], &hit.after[..]),
            (&["one".into()][..], &["three".into()][..])
        );
        let mut lines = Lines::default();
        lines.load(&path, &HashMap::new());
        let stale = FileHit {
            path: String::new(),
            directory: false,
            line: Some(1),
            column: Some(1),
            text: "gone".into(),
            before: vec![],
            after: vec![],
        };
        assert_eq!(lines.around(&stale, 2), [Vec::<String>::new(), vec![]]);
    }

    #[test]
    fn a_larger_file_gives_no_context() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.txt");
        let count = |text: &str, open: bool| {
            let mut lines = Lines::default();
            let mut editors = HashMap::new();
            if open {
                editors.insert(path.clone(), Rope::from(text));
            } else {
                std::fs::write(&path, text).unwrap();
            }
            lines.load(&path, &editors);
            lines.lines.len()
        };
        let mut text = "one\n".to_owned() + &"a".repeat(FILE_BYTES as usize - 4);
        for open in [false, true] {
            assert_eq!(count(&text, open), 2);
        }
        text.push('a');
        for open in [false, true] {
            assert_eq!(count(&text, open), 0);
        }
    }

    #[test]
    fn the_limit_counts_escaped_text_and_all_fields() {
        let line = "\u{1}\"\\".repeat(LINE_BYTES / 3);
        let text = transcript(&vec![&*line; 3000]);
        let mut budget = Budget::new(MOST);
        let mut matches = vec![];
        let ask = ask("\"", MOST, 1);
        terminal_hits(&place(), &text, &ask, &mut budget, &mut matches);
        assert!(budget.truncated);
        let bytes = serde_json::to_vec(&matches).unwrap().len();
        assert!(
            (MOST_BYTES * 9 / 10..=MOST_BYTES).contains(&bytes),
            "{bytes}"
        );
    }

    #[test]
    fn a_full_file_answer_keeps_matches_with_their_context() {
        let dir = tempfile::tempdir().unwrap();
        let line = format!("needle{}\n", "\"".repeat(378));
        std::fs::write(dir.path().join("a"), line.repeat(MOST)).unwrap();
        for context in [0, 2] {
            let options = project_search::Options {
                root: dir.path().into(),
                query: "needle".into(),
                contents: true,
                ..Default::default()
            };
            let running = AtomicBool::new(false);
            let found = search_files(options, HashMap::new(), MOST, context, &running).unwrap();
            assert!(found.truncated);
            assert_eq!(found.matches[1].before.len(), context.min(1));
            let bytes = serde_json::to_vec(&found).unwrap().len();
            assert!(
                (MOST_BYTES * 9 / 10..=MOST_BYTES).contains(&bytes),
                "{bytes}"
            );
        }
    }
}
