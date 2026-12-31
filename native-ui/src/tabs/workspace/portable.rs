//! Layouts that a person or an agent saves with a name, for `gladterm layout`.
//! The format is that of last-window.json plus the folder of each terminal.
//! Never save or run the command of a program: its arguments can be secrets.
use super::{SLEEPING, SavedWindow, Tab, Workspace, docks::Item};
use crate::{
    tabs::Tabs,
    wire::{self, Access},
};
use anyhow::{Result, anyhow, bail, ensure};
use futures_util::FutureExt;
use gladterm_control::commands::layout::{Restored, RestoredPane, RestoredWindow};
use gpui::{App, AppContext, Context, Task, Window};
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
};

const WINDOWS: usize = 16;
const PANES: usize = 200;

/// All windows of one layout, at least one.
pub(in crate::tabs) struct Layouts(Vec<Workspace>);

/// What the user or an agent wants from `layout restore`.
#[derive(Clone, Copy)]
pub(in crate::tabs) struct Wish {
    pub dry_run: bool,
    pub only: Option<usize>,
    /// Use this window for the only window of the layout.
    pub here: bool,
    /// And remove what it had.
    pub replace: bool,
    pub focus: bool,
    /// Also show sessions whose program has ended.
    pub finished: bool,
}

enum How {
    /// The pane with this key is here already.
    Keep(u64),
    Attach,
    Resume,
    Start,
}

struct Step {
    how: How,
    tab: Tab,
    pane: RestoredPane,
}

/// One window whose terminals are ready.
struct Ready {
    layout: Workspace,
    keys: HashMap<u64, u64>,
    sessions: Vec<wire::Session>,
    report: RestoredWindow,
}

impl Workspace {
    fn panes(&self) -> usize {
        self.tabs.len() + self.tools.len() + self.docks.items().count()
    }

    fn views(&self, docks: bool) -> usize {
        self.tools.len() + if docks { self.docks.items().count() } else { 0 }
    }

    /// Remove what a layout must not have and what a wrong file could break.
    fn clean(&mut self) {
        self.window = self.window.filter(|window| window.plausible());
        self.docks.check();
        self.docks.forget_recent();
        let mut seen = HashSet::new();
        self.tabs.retain(|tab| seen.insert(tab.id));
        for group in &mut self.groups {
            group.name = group
                .name
                .take()
                .filter(|name| crate::worker::caption(name, 80));
        }
        for tab in &mut self.tabs {
            // A program chooses this command itself. It can have a token in it.
            tab.agent = tab
                .agent
                .take()
                .filter(|agent| agent.argv.is_empty() && agent.valid());
            tab.directory = tab.directory.take().filter(|path| path.is_absolute());
        }
    }

    /// Give every view a new number. The saved window can still be open.
    fn rename_views(&mut self) {
        let items = self.tools.iter().map(|(_, item)| item);
        let names: HashMap<Item, Item> = items
            .chain(self.docks.items())
            .map(|item| (item.clone(), item.fresh()))
            .collect();
        for (_, item) in &mut self.tools {
            item.clone_from(&names[item]);
        }
        self.docks.rename(&names);
    }

    /// Decide what becomes of each terminal.
    fn plan(
        &mut self,
        instance: &str,
        live: &[wire::Entry],
        resume: bool,
        finished: bool,
        here: &HashMap<(String, u64), u64>,
        exists: impl Fn(&Path) -> bool,
    ) -> Vec<Step> {
        let saved = std::mem::replace(&mut self.instance, instance.to_owned());
        let steps = std::mem::take(&mut self.tabs).into_iter().map(|tab| {
            let mut note = None;
            let running = (saved == instance && tab.id < SLEEPING)
                .then(|| live.iter().find(|entry| entry.id == tab.id))
                .flatten()
                .filter(|entry| finished || entry.exit.is_none());
            let how = if let Some(key) = here.get(&(saved.clone(), tab.id)) {
                How::Keep(*key)
            } else if running.is_some_and(|entry| !entry.controlled || tab.access == Access::Watch)
            {
                How::Attach
            } else if running.is_some() {
                note = Some(format!("Session {} is open in a window", tab.id));
                How::Start
            } else if tab.agent.is_some() && resume {
                How::Resume
            } else {
                if tab.agent.is_some() {
                    note = Some("Settings do not continue conversations".into());
                }
                How::Start
            };
            let agent = tab.agent.as_ref().filter(|_| !matches!(how, How::Start));
            let mut directory = match agent {
                Some(agent) if matches!(how, How::Resume) => Some(agent.directory.clone()),
                _ => tab
                    .directory
                    .clone()
                    .or_else(|| Some(tab.agent.as_ref()?.directory.clone())),
            };
            if matches!(how, How::Start) && !directory.as_deref().is_some_and(&exists) {
                if directory.is_some() {
                    note = Some("The folder is missing, so it starts in the home folder".into());
                }
                directory = std::env::home_dir();
            }
            let session = matches!(how, How::Keep(_) | How::Attach).then_some(tab.id);
            let pane = RestoredPane {
                action: match how {
                    How::Keep(_) => "keep",
                    How::Attach => "attach",
                    How::Resume => "resume",
                    How::Start => "start",
                }
                .into(),
                session,
                directory: directory.map(|path| path.to_string_lossy().into_owned()),
                agent: agent.map(|agent| agent.agent.clone()),
                note,
            };
            Step { how, tab, pane }
        });
        steps.collect()
    }
}

impl Layouts {
    pub fn parse(data: &[u8]) -> Result<Self> {
        // The error of serde could quote the file. It can be any file.
        let Ok(SavedWindow::Layout { layout, windows }) = serde_json::from_slice(data) else {
            bail!("This is not a layout of gladterm layout save.");
        };
        let mut all = vec![*layout];
        all.extend(windows);
        ensure!(
            all.len() <= WINDOWS && all.iter().map(Workspace::panes).sum::<usize>() <= PANES,
            "This layout has more than {WINDOWS} windows or {PANES} panes."
        );
        all.iter_mut().for_each(Workspace::clean);
        // An old layout can have a window that held only notifications.
        let mut first = true;
        all.retain(|layout| std::mem::take(&mut first) || layout.panes() > 0);
        Ok(Self(all))
    }

    /// Read what `describe_layouts` wrote for the next process of this program.
    pub fn own(data: &[u8]) -> Result<Self> {
        let SavedWindow::Layout { layout, windows } = serde_json::from_slice(data)? else {
            bail!("This file has no layout.");
        };
        Ok(Self(std::iter::once(*layout).chain(windows).collect()))
    }

    pub fn placement(&self) -> Option<super::WindowPlacement> {
        self.0[0].window
    }

    /// The first window and the others.
    pub fn split(mut self) -> (Self, Option<Self>) {
        let others = self.0.split_off(1);
        (self, (!others.is_empty()).then_some(Self(others)))
    }

    /// Whether another client still controls a terminal that belongs here.
    pub fn held(&self, list: &wire::SessionList) -> bool {
        self.0
            .iter()
            .filter(|layout| layout.instance == list.instance)
            .flat_map(|layout| &layout.tabs)
            .filter(|tab| tab.access == Access::Control)
            .any(|tab| {
                let found = list.entries.binary_search_by_key(&tab.id, |e| e.id);
                found.is_ok_and(|i| list.entries[i].controlled)
            })
    }

    pub fn json(self) -> Result<Value> {
        let mut all = self.0.into_iter();
        let first = all.next().ok_or_else(|| anyhow!("Nothing to save."))?;
        Ok(serde_json::to_value(SavedWindow::Layout {
            layout: Box::new(first),
            windows: all.collect(),
        })?)
    }

    pub fn windows(&self) -> usize {
        self.0.len()
    }

    pub fn panes(&self) -> usize {
        self.0.iter().map(Workspace::panes).sum()
    }
}

/// Start or attach the terminals of one window. `started` collects the new
/// sessions, so that a failure can end them again.
async fn connect(
    path: &str,
    dims: (usize, usize),
    shell: &[String],
    (mut layout, steps, mut report): (Workspace, Vec<Step>, RestoredWindow),
    started: &mut Vec<u64>,
) -> Result<Ready> {
    let instance = Some(layout.instance.as_str());
    let (mut keys, mut sessions, mut tabs) = (HashMap::new(), vec![], vec![]);
    let shell: Vec<_> = shell.iter().map(String::as_str).collect();
    for Step { how, tab, mut pane } in steps {
        match how {
            How::Keep(key) => {
                keys.insert(tab.id, key);
            }
            How::Resume => layout.sleeping.push(tab),
            How::Attach => {
                sessions.push(wire::Session::connect(path, tab.id, tab.access, instance).await?);
                tabs.push(tab);
            }
            How::Start => {
                let folder = pane.directory.as_deref();
                let session =
                    wire::Session::spawn(path, dims, instance, None, &shell, None, folder).await?;
                started.push(session.id);
                pane.session = Some(session.id);
                sessions.push(session);
                tabs.push(Tab {
                    agent: None,
                    chat: false,
                    ..tab
                });
            }
        }
        report.panes.push(pane);
    }
    layout.tabs = tabs;
    Ok(Ready {
        layout,
        keys,
        sessions,
        report,
    })
}

/// End the shells of a layout that could not open.
async fn discard(path: String, instance: String, started: Vec<u64>) {
    for id in started {
        let _ = wire::Session::end_detached(&path, &instance, id, wire::End::Explicit).await;
    }
}

impl Tabs {
    fn portable(
        &self,
        list: &wire::SessionList,
        own: bool,
        w: &Window,
        cx: &App,
    ) -> (Workspace, usize) {
        let window = super::WindowPlacement::capture(w, cx);
        let mut layout = self.layout(&list.instance, Some(window), cx);
        for tab in &mut layout.tabs {
            tab.directory = if let Ok(i) = list.entries.binary_search_by_key(&tab.id, |e| e.id) {
                list.entries[i].directory.as_ref().map(PathBuf::from)
            } else {
                tab.agent.as_ref().map(|agent| agent.directory.clone())
            };
        }
        if !own {
            layout.clean();
        }
        let remote = self
            .pages
            .iter()
            .filter(|(_, page)| page.read(cx).route != self.primary)
            .count();
        let plugins = self.items().filter(|item| matches!(item, Item::Plugin(_)));
        (layout, remote + plugins.count())
    }

    /// Describe this window, or all of them. Also counts what cannot be saved.
    /// `own` is for the next process of this program: it keeps the commands of
    /// agents and empty windows and begins with the main window.
    pub(in crate::tabs) fn describe_layouts(
        &self,
        all: bool,
        own: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Task<Result<(Layouts, usize)>>> {
        ensure!(
            self.primary.host().is_none(),
            "This window belongs to another host. Save its layout there."
        );
        let agents = self.read_all_agents(false, cx);
        let path = self.primary.path().to_owned();
        let list = cx.background_spawn(async move { wire::SessionList::load(&path).await });
        Ok(cx.spawn_in(w, async move |tabs, cx| {
            agents.await;
            let list = list.await?;
            tabs.update_in(cx, |tabs, w, cx| {
                let (first, mut omitted) = tabs.portable(&list, own, w, cx);
                let mut layouts = vec![(tabs.temporary, first)];
                let this = w.window_handle().window_id();
                let others = cx.windows().into_iter().filter(|_| all);
                for other in others.filter(|other| other.window_id() != this) {
                    let Some(other) = other.downcast::<Self>() else {
                        continue;
                    };
                    let (layout, more) = other.update(cx, |other, w, cx| {
                        if other.primary == tabs.primary {
                            let (layout, more) = other.portable(&list, own, w, cx);
                            (Some((other.temporary, layout)), more)
                        } else {
                            (None, other.pages.len() + other.tools.len())
                        }
                    })?;
                    layouts.extend(layout);
                    omitted += more;
                }
                if own {
                    layouts.sort_by_key(|(temporary, _)| *temporary);
                } else {
                    layouts.retain(|(_, layout)| layout.panes() > 0);
                }
                ensure!(
                    !layouts.is_empty(),
                    "Nothing to save. Open a tab or a view first."
                );
                let layouts = layouts.into_iter().map(|(_, layout)| layout);
                Ok((Layouts(layouts.collect()), omitted))
            })?
        }))
    }

    /// The local terminals that `--replace` can keep, by service and session.
    fn terminals_here(&self, cx: &App) -> HashMap<(String, u64), u64> {
        self.pages
            .iter()
            .filter_map(|(key, page)| {
                let page = page.read(cx);
                let open = page.route == self.primary
                    && !matches!(page.mode, crate::Mode::Disconnected)
                    && page.frame.exit.is_none();
                open.then(|| ((page.view.instance.clone(), page.view.id), *key))
            })
            .collect()
    }

    /// Refuse before anything starts, and again before anything changes.
    fn check_here(&self, wish: Wish, keep: &HashSet<u64>, cx: &App) -> Result<()> {
        if wish.here {
            self.arrangeable(cx)?;
        }
        if wish.replace {
            ensure!(
                keep.iter().all(|key| self.terminal_in(*key).is_some()),
                "A terminal of the layout was closed meanwhile. Try again."
            );
            self.check_reset(keep, cx)?;
        }
        Ok(())
    }

    /// Restore windows. The work continues even if the caller goes away.
    pub(in crate::tabs) fn restore_layouts(
        &mut self,
        Layouts(mut layouts): Layouts,
        wish: Wish,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Task<Result<Restored>>> {
        ensure!(
            self.primary.host().is_none(),
            "This window belongs to another host. Choose a local one with --window."
        );
        if let Some(only) = wish.only {
            let count = layouts.len();
            ensure!(
                (1..=count).contains(&only),
                gladterm_control::commands::Failure::usage(format!(
                    "The layout has {count} windows. Use --only from 1 to {count}."
                ))
            );
            layouts = vec![layouts.swap_remove(only - 1)];
        }
        ensure!(
            !wish.here || layouts.len() == 1,
            gladterm_control::commands::Failure::usage(
                "The layout has several windows. Choose one with --only N."
            )
        );
        let here = if wish.replace {
            self.terminals_here(cx)
        } else {
            HashMap::new()
        };
        if !wish.dry_run && wish.here {
            self.arrangeable(cx)?;
        }
        let resume = self.can_resume(cx);
        let path = self.primary.path().to_owned();
        let shell = self
            .launchers
            .as_deref()
            .map(crate::desktop_shell::argv)
            .unwrap_or_default();
        let dims = crate::grid::Metrics::configured(cx, None).dimensions(w.viewport_size(), cx);
        let own = self.window_number().filter(|_| wish.here);
        let total = self.pages.len()
            + self.tools.len()
            + self
                .docks
                .slots
                .iter()
                .map(|dock| dock.len())
                .sum::<usize>();
        let service = path.clone();
        let plan = cx.background_spawn(async move {
            let list = wire::SessionList::load(&service).await?;
            let plans = layouts.into_iter().map(|mut layout| {
                layout.rename_views();
                let steps = layout.plan(
                    &list.instance,
                    &list.entries,
                    resume,
                    wish.finished,
                    &here,
                    |path| path.is_dir(),
                );
                let kept = steps.iter().filter(|s| matches!(s.how, How::Keep(_)));
                let report = RestoredWindow {
                    window: own,
                    panes: vec![],
                    views: layout.views(wish.replace || !wish.here),
                    closes: if wish.replace {
                        total - kept.count()
                    } else {
                        0
                    },
                };
                (layout, steps, report)
            });
            Ok::<_, anyhow::Error>((list.instance.clone(), plans.collect::<Vec<_>>()))
        });
        let (done, result) = async_channel::bounded(1);
        cx.spawn_in(w, async move |tabs, cx| {
            let work = async {
                let (instance, plans) = plan.await?;
                let keep: HashSet<u64> = plans
                    .iter()
                    .flat_map(|(_, steps, _)| steps)
                    .filter_map(|step| match step.how {
                        How::Keep(key) => Some(key),
                        _ => None,
                    })
                    .collect();
                tabs.read_with(cx, |tabs, cx| tabs.check_here(wish, &keep, cx))??;
                if wish.dry_run {
                    let windows = plans.into_iter().map(|(_, steps, mut report)| {
                        report.panes = steps.into_iter().map(|step| step.pane).collect();
                        report
                    });
                    return Ok(Restored {
                        dry_run: true,
                        windows: windows.collect(),
                    });
                }
                let service = path.clone();
                let ready = cx.background_spawn(async move {
                    let (mut started, mut ready) = (vec![], vec![]);
                    for plan in plans {
                        match connect(&service, dims, &shell, plan, &mut started).await {
                            Ok(window) => ready.push(window),
                            Err(e) => {
                                drop(ready);
                                discard(service, instance, started).await;
                                return Err(e);
                            }
                        }
                    }
                    Ok((ready, started, instance))
                });
                let (ready, mut started, instance) = ready.await?;
                let mut windows = vec![];
                let mut ready = ready.into_iter();
                while let Some(Ready {
                    layout,
                    keys,
                    sessions,
                    mut report,
                }) = ready.next()
                {
                    let new: Vec<_> = report.panes.iter().filter_map(|p| p.session).collect();
                    let opened = if wish.here {
                        tabs.update_in(cx, |tabs, w, cx| {
                            tabs.check_here(wish, &keep, cx)?;
                            tabs.quietly(wish.focus, w, cx, |tabs, w, cx| {
                                if wish.replace {
                                    tabs.keep_only(&keep, false, w, cx);
                                    tabs.groups.clear();
                                    tabs.group = 0;
                                    tabs.current = None;
                                }
                                tabs.adopt(layout, wish.replace, keys, sessions, w, cx);
                                Ok(())
                            })?;
                            if wish.focus {
                                w.activate_window();
                            }
                            Ok(tabs.window_number())
                        })
                        .and_then(|result| result)
                    } else {
                        async {
                            let window = tabs.update(cx, |tabs, cx| {
                                tabs.open_blank(layout.window, wish.focus, cx, |tabs, w, cx| {
                                    tabs.adopt(layout, true, keys, sessions, w, cx);
                                })
                            })??;
                            window.await?.update(cx, |tabs, _, _| tabs.window_number())
                        }
                        .await
                    };
                    match opened {
                        Ok(number) => report.window = number,
                        Err(e) => {
                            // Release the other sessions first, or they cannot end.
                            drop(ready);
                            let count = windows.len();
                            cx.background_spawn(discard(path, instance, started)).await;
                            if count > 0 {
                                bail!("{e} {count} windows of the layout opened before.");
                            }
                            return Err(e);
                        }
                    }
                    // These belong to a window now.
                    started.retain(|id| !new.contains(id));
                    windows.push(report);
                }
                Ok(Restored {
                    dry_run: false,
                    windows,
                })
            };
            let _ = done.send(work.await).await;
        })
        .detach();
        Ok(cx.background_spawn(async move {
            result
                .recv()
                .map(|result| {
                    result.unwrap_or_else(|_| {
                        Err(anyhow!(
                            "The window closed. Check what opened with window list."
                        ))
                    })
                })
                .await
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::views::Kind;
    use serde_json::json;

    const ID: &str = "0198c5a2-7d1e-7c40-9f3a-5b6c7d8e9f01";

    fn layout(tabs: Value) -> Value {
        let slot = json!({"size":252,"items":[],"selected":null});
        json!({"instance":"old","tabs":tabs,"groups":[],"active":null,"tools":[],
            "docks":{"root":"/","slots":[slot, slot, slot]}})
    }

    fn read(value: &Value) -> Workspace {
        let layouts = Layouts::parse(value.to_string().as_bytes()).unwrap();
        layouts.0.into_iter().next().unwrap()
    }

    #[test]
    #[ignore = "run by reader_mutations"]
    fn mutate_reader_layouts() {
        let mut window = layout(json!([{"id":1,"access":"control","font":14}]));
        window["groups"] = json!([{"name":"Work","selected":1,"tree":{"Pane":1}}]);
        let seed = serde_json::to_vec(&window).unwrap();
        crate::platform::mutations::bytes(&seed, |data| {
            let result = Layouts::parse(data);
            if data == seed {
                assert_eq!(result.as_ref().unwrap().0[0].panes(), 1);
            }
            if let Ok(layouts) = result {
                assert!((1..=WINDOWS).contains(&layouts.windows()));
                let saved = layouts.json().unwrap().to_string();
                assert!(Layouts::parse(saved.as_bytes()).is_ok());
            }
        });
    }

    #[test]
    fn commands_of_programs_and_relative_folders_never_pass() {
        let folder = if cfg!(windows) { "C:\\tmp" } else { "/tmp" };
        let program = json!({"agent":"program","argv":["pi","--key=secret"],
            "directory":folder,"launcher":false});
        let claude = json!({"agent":"claude","id":ID,"directory":folder,"launcher":true});
        let mut saved = layout(json!([
            {"id":1,"access":"control","font":14,"agent":program,"directory":folder},
            {"id":2,"access":"control","font":14,"agent":claude,"directory":"../x"},
            {"id":2,"access":"control","font":14},
        ]));
        saved["groups"] = json!([
            {"name":"Work","selected":1,"tree":{"Pane":1}},
            {"name":"two\nlines","selected":2,"tree":{"Pane":2}},
        ]);
        let saved = read(&saved);
        let names: Vec<_> = saved.groups.iter().map(|g| g.name.as_deref()).collect();
        assert_eq!(names, [Some("Work"), None]);
        assert_eq!(saved.tabs.len(), 2);
        assert!(saved.tabs[0].agent.is_none() && saved.tabs[0].directory.is_some());
        assert!(saved.tabs[1].agent.is_some() && saved.tabs[1].directory.is_none());
        let text = Layouts(vec![saved]).json().unwrap().to_string();
        assert!(!text.contains("secret"), "{text}");
    }

    #[test]
    fn a_wrong_file_is_refused_without_its_text() {
        for text in ["password", "{\"password\":1}", "[]", ""] {
            let error = Layouts::parse(text.as_bytes()).err().unwrap().to_string();
            assert!(!error.contains("password"), "{error}");
        }
        let mut many = layout(json!([]));
        many["windows"] = Value::Array(vec![layout(json!([])); WINDOWS]);
        assert!(Layouts::parse(many.to_string().as_bytes()).is_err());
    }

    #[test]
    fn windows_that_held_only_notifications_are_left_out() {
        let mut saved = layout(json!([]));
        let mut old = layout(json!([]));
        old["tools"] = json!([[1, "Inbox"]]);
        let mut files = layout(json!([]));
        files["tools"] = json!([[1, {"Tool":["Files", 7]}]]);
        saved["windows"] = json!([old, files]);
        let layouts = Layouts::parse(saved.to_string().as_bytes()).unwrap();
        let panes: Vec<_> = layouts.0.iter().map(Workspace::panes).collect();
        assert_eq!(panes, [0, 1]);
    }

    #[test]
    fn only_free_sessions_of_the_same_service_are_attached() {
        let (work, a) = if cfg!(windows) {
            ("C:\\work", "C:\\a")
        } else {
            ("/work", "/a")
        };
        let claude = json!({"agent":"claude","id":ID,"directory":work,"launcher":true});
        let tab = |id: u64| json!({"id":id,"access":"control","font":14,"directory":a});
        let mut agent = tab(4);
        agent["agent"] = claude;
        let saved = layout(json!([tab(1), tab(2), tab(3), agent, tab(5)]));
        let live: Vec<wire::Entry> = serde_json::from_value(json!([
            {"id":1,"pid":9,"controlled":false},
            {"id":2,"pid":9,"controlled":true},
            {"id":3,"pid":9,"controlled":false,"exit":"exit status: 0"},
            {"id":5,"pid":9,"controlled":true},
        ]))
        .unwrap();
        let actions = |instance: &str, resume, here: &HashMap<_, _>| {
            read(&saved)
                .plan(instance, &live, resume, false, here, |path| {
                    path == Path::new(a)
                })
                .into_iter()
                .map(|step| step.pane.action)
                .collect::<Vec<_>>()
        };
        let here = HashMap::from([(("old".to_owned(), 5), 77)]);
        assert_eq!(
            actions("old", true, &here),
            ["attach", "start", "start", "resume", "keep"]
        );
        assert_eq!(actions("new", false, &HashMap::new()), ["start"; 5]);
    }

    #[test]
    fn restored_views_get_new_numbers_together_with_their_files() {
        let mut saved = layout(json!([]));
        saved["tools"] = json!([[0, {"Tool":["Files",7000]}]]);
        saved["docks"]["slots"][1] = json!({"size":1e30,"items":[{"Tool":["Editor",7001]}],
            "selected":{"Tool":["Editor",7001]}});
        saved["docks"]["panes"] = json!([[7000,{"root":"/a","file":null,"editor":7001}],
            [7001,{"root":"/a","file":"/a/b","editor":null}]]);
        let mut saved = read(&saved);
        saved.rename_views();
        let Item::Builtin(Kind::Files, files) = saved.tools[0].1 else {
            panic!()
        };
        let Some(Item::Builtin(Kind::Editor, editor)) = saved.docks.items().next() else {
            panic!()
        };
        let json = serde_json::to_value(&saved.docks).unwrap();
        assert!(files != 7000 && *editor != 7001);
        assert_eq!(
            json["panes"][0],
            json!([files,{"root":"/a","file":null,"editor":editor}])
        );
        assert_eq!(json["panes"][1][0], json!(editor));
        assert_eq!(json["slots"][1]["size"], 10_000.);
    }
}
