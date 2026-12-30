//! The window for checksums: of one file, of many files as a list, and a list
//! compared with the files on disk.
use super::{Entry as File, Views, button, data::same_version, display_path, filename, tr};
use crate::{
    chat_view::Draft,
    checksums::{
        self, Algorithm, Checked, Entry, Item, Safety, Verdict, ed2k_link, file_name, folder_of,
        gather, of_file, pasted, read_list, verify,
    },
    fonts::Face,
    i18n::msg,
    platform::{
        files::{self, Metadata},
        process::{self, CancelOnDrop},
        text::copied,
    },
    tabs::{
        dialog::{Dialog, Outcome, Prompt},
        path_end, tip,
    },
    theme::{Preferences, Theme, UiColors},
};
use async_channel::Sender;
use gpui::{
    AnyElement, App, ClipboardItem, Context, Div, Entity, MouseButton, PathPromptOptions, Render,
    Role, ScrollHandle, Stateful, Subscription, Task, UniformListScrollHandle, Window, div,
    prelude::*, px, relative, rgb, uniform_list,
};
use serde::{Deserialize, Serialize};
use std::{
    cell::Cell,
    collections::BTreeMap,
    io::{self, Write as _},
    ops::Range,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering::Relaxed},
    },
    time::Duration,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    One,
    Many,
    Verify,
}

/// The algorithms that the user calculated last.
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
struct Memory {
    one: Vec<String>,
    many: Vec<String>,
}

impl Default for Memory {
    fn default() -> Self {
        Self {
            one: ["SHA-256", "SHA-1", "MD5"].map(Into::into).into(),
            many: vec!["SHA-256".into()],
        }
    }
}

impl Memory {
    fn path() -> io::Result<PathBuf> {
        Ok(files::state_dir()?.join("checksums.json"))
    }

    fn read(path: &Path) -> Self {
        let read = || serde_json::from_slice(&std::fs::read(path).ok()?).ok();
        read().unwrap_or_default()
    }

    /// Another dialog may have saved its own list since this one opened.
    fn write(path: &Path, mode: Mode, names: Vec<String>) -> io::Result<()> {
        let mut latest = Self::read(path);
        *latest.list(mode) = names;
        let folder = path.parent().unwrap();
        std::fs::create_dir_all(folder)?;
        let mut file = tempfile::NamedTempFile::new_in(folder)?;
        file.write_all(&serde_json::to_vec(&latest)?)?;
        files::publish(file, path)
    }

    fn algorithms(&mut self, mode: Mode) -> Vec<Algorithm> {
        let names = self.list(mode).iter();
        let mut chosen: Vec<_> = names.filter_map(|name| Algorithm::named(name)).collect();
        chosen.sort_unstable();
        chosen.dedup();
        chosen
    }

    fn list(&mut self, mode: Mode) -> &mut Vec<String> {
        if mode == Mode::One {
            &mut self.one
        } else {
            &mut self.many
        }
    }
}

/// What the background tells.
enum Update {
    Files(Vec<Item>),
    Values(usize, Result<Vec<String>, String>),
    One(Known),
    /// The files in the list, and the lines that nobody can read.
    List(usize, usize),
    Checked(Checked),
}

struct Work {
    read: Arc<AtomicU64>,
    _task: Task<()>,
    _cancel: CancelOnDrop,
}

/// What the pasted text says about the file.
enum Match {
    Unknown,
    Checking,
    Same(Algorithm),
    Different,
}

struct Tool {
    mode: Mode,
    /// Several files can also be verified.
    tabs: bool,
    paths: Vec<PathBuf>,
    folder: PathBuf,
    memory: Memory,
    chosen: Vec<Algorithm>,
    work: Option<Work>,
    error: Option<String>,
    note: Option<String>,
    /// The last work came to its end.
    complete: bool,
    /// The value that was copied last.
    copied: Option<usize>,

    field: Entity<Draft>,
    _typing: Subscription,
    /// What the field says about the file. A long list is read only once.
    pasted: Option<(Vec<Algorithm>, String)>,
    /// What the window shows for one file.
    known: BTreeMap<Algorithm, String>,
    /// The last values, which count again if the file is still the same.
    cache: Option<Known>,

    /// What is being calculated, or was.
    algorithms: Vec<Algorithm>,
    files: Vec<Item>,
    /// Of all these files in bytes.
    size: u64,
    values: Vec<Option<Result<Vec<String>, String>>>,

    list: Option<PathBuf>,
    listed: usize,
    unknown: usize,
    checked: Vec<Checked>,
    /// Places of the files that are not the same.
    problems: Vec<usize>,
    all: bool,

    /// The button in the title shows a short guide.
    help: Rc<Cell<bool>>,
    scroll: ScrollHandle,
    rows: UniformListScrollHandle,
}

/// The checksums of one file and the version of the file that has them.
#[derive(Clone)]
struct Known {
    version: Metadata,
    values: BTreeMap<Algorithm, String>,
}

impl Known {
    /// Values of another version never stay beside new ones.
    fn read(
        path: &Path,
        wanted: &[Algorithm],
        old: Option<Self>,
        read: &AtomicU64,
    ) -> io::Result<Self> {
        let version = files::link_info(path)?;
        if let Some(old) = old
            && same_version(&old.version, &version)
            && wanted.iter().all(|one| old.values.contains_key(one))
        {
            return Ok(old);
        }
        // This refuses a folder or a link that took the place of the file.
        let values = of_file(path, wanted, read)?;
        Ok(Self {
            version,
            values: wanted.iter().copied().zip(values).collect(),
        })
    }
}

impl Tool {
    fn new(mode: Mode, paths: Vec<PathBuf>, list: Option<PathBuf>, cx: &mut Context<Self>) -> Self {
        let field = cx.new(|cx| {
            let label = tr("Paste a checksum or an ed2k:// link to compare");
            let mut field = Draft::field(label, label, cx);
            field.keep_breaks = true;
            field.focus = field.focus.tab_stop(true);
            field
        });
        let mut last = field.read(cx).text().to_owned();
        let typing = cx.observe(&field, move |tool: &mut Self, field, cx| {
            let text = field.read(cx).text();
            if text != last {
                text.clone_into(&mut last);
                tool.pasted = tool.pasted(cx);
                tool.compare(cx);
            }
        });
        let mut tool = Self {
            mode,
            tabs: mode != Mode::One && !paths.is_empty(),
            folder: folder_of(&paths).unwrap_or(Path::new("")).to_owned(),
            paths,
            memory: Memory::path()
                .map(|path| Memory::read(&path))
                .unwrap_or_default(),
            chosen: Vec::new(),
            work: None,
            error: None,
            note: None,
            complete: false,
            copied: None,
            field,
            _typing: typing,
            pasted: None,
            known: BTreeMap::new(),
            cache: None,
            algorithms: Vec::new(),
            files: Vec::new(),
            size: 0,
            values: Vec::new(),
            list,
            listed: 0,
            unknown: 0,
            checked: Vec::new(),
            problems: Vec::new(),
            all: false,
            help: Rc::default(),
            scroll: ScrollHandle::new(),
            rows: UniformListScrollHandle::new(),
        };
        tool.recall();
        tool.start(cx);
        tool
    }

    /// The algorithms of the last time.
    fn recall(&mut self) {
        self.chosen = self.memory.algorithms(self.mode);
    }

    /// What the button at the bottom does.
    fn start(&mut self, cx: &mut Context<Self>) {
        match self.mode {
            Mode::One => {
                self.cache = None;
                let mut wanted = self.chosen.clone();
                wanted.extend(self.candidates());
                self.calculate(wanted, cx);
            }
            Mode::Many => self.calculate(self.chosen.clone(), cx),
            Mode::Verify => self.verify(cx),
        }
    }

    fn remember(&mut self) {
        let names: Vec<_> = self
            .chosen
            .iter()
            .map(|one| one.name().to_owned())
            .collect();
        let list = self.memory.list(self.mode);
        if *list == names {
            return;
        }
        list.clone_from(&names);
        let mode = self.mode;
        // Only the window thread writes this small file, so two dialogs cannot
        // overwrite the choice of each other.
        let saved = Memory::path().and_then(|path| Memory::write(&path, mode, names));
        if let Err(e) = saved {
            eprintln!("Cannot save the chosen checksums. {e}");
        }
    }

    fn candidates(&self) -> Vec<Algorithm> {
        let pasted = self.pasted.as_ref();
        pasted.map_or_else(Vec::new, |(algorithms, _)| algorithms.clone())
    }

    fn pasted(&self, cx: &App) -> Option<(Vec<Algorithm>, String)> {
        let name = self
            .paths
            .first()?
            .file_name()?
            .to_str()
            .unwrap_or_default();
        pasted(self.field.read(cx).text(), name)
    }

    /// The pasted text can need values that were not chosen.
    fn compare(&mut self, cx: &mut Context<Self>) {
        let mut wanted = self.candidates();
        let waits = |one| self.work.is_some() && self.algorithms.contains(one);
        if !wanted.iter().all(waits) {
            // The file can be another one since the last comparison.
            wanted.extend(&self.algorithms);
            self.calculate(wanted, cx);
        }
        cx.notify();
    }

    fn matching(&self, cx: &App) -> Option<Match> {
        let text = self.field.read(cx).text();
        if text.trim().is_empty() {
            return None;
        }
        let Some((algorithms, value)) = &self.pasted else {
            return Some(Match::Unknown);
        };
        let same = algorithms.iter().find(|one| {
            let known = self.known.get(one);
            known.is_some_and(|known| known.eq_ignore_ascii_case(value))
        });
        Some(match same {
            Some(one) => Match::Same(*one),
            None if algorithms.iter().all(|one| self.known.contains_key(one)) => Match::Different,
            None if self.work.is_none() => return None,
            None => Match::Checking,
        })
    }

    fn calculate(&mut self, mut wanted: Vec<Algorithm>, cx: &mut Context<Self>) {
        wanted.sort_unstable();
        wanted.dedup();
        self.files.clear();
        self.values.clear();
        self.algorithms.clone_from(&wanted);
        if wanted.is_empty() {
            self.work = None;
            return;
        }
        let (folder, paths) = (self.folder.clone(), self.paths.clone());
        if self.mode == Mode::One {
            self.known.clear();
            let cache = self.cache.clone();
            return self.run(cx, move |read, updates| {
                let path = &paths[0];
                let _ = updates.try_send(Update::Files(vec![Item {
                    path: path.clone(),
                    name: name_of(path),
                    size: files::link_info(path)?.len(),
                    error: None,
                }]));
                let known = Known::read(path, &wanted, cache, read)?;
                let _ = updates.try_send(Update::One(known));
                Ok(())
            });
        }
        self.run(cx, move |read, updates| {
            let files = gather(&folder, &paths)?;
            let _ = updates.try_send(Update::Files(files.clone()));
            for (index, file) in files.iter().enumerate() {
                let values = match file.error.clone() {
                    Some(error) => Err(error),
                    None => match of_file(&file.path, &wanted, read) {
                        Err(e) if e.kind() == io::ErrorKind::Interrupted => return Err(e),
                        values => values.map_err(|e| e.to_string()),
                    },
                };
                let _ = updates.try_send(Update::Values(index, values));
            }
            Ok(())
        });
    }

    fn verify(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.list.clone() else {
            return;
        };
        self.checked.clear();
        self.problems.clear();
        self.unknown = 0;
        self.listed = 0;
        let chosen = self.paths.clone();
        self.run(cx, move |read, updates| {
            let list = read_list(&path)?;
            let mut names: Vec<_> = list.lines.iter().map(|line| &line.name).collect();
            names.sort_unstable();
            names.dedup();
            let _ = updates.try_send(Update::List(names.len(), list.unknown.len()));
            verify(&path, &list, &chosen, read, |checked| {
                let _ = updates.try_send(Update::Checked(checked));
            })
        });
    }

    /// Dropping the work of before cancels it.
    fn run(
        &mut self,
        cx: &mut Context<Self>,
        job: impl FnOnce(&AtomicU64, &Sender<Update>) -> io::Result<()> + Send + 'static,
    ) {
        self.error = None;
        self.note = None;
        self.complete = false;
        self.copied = None;
        let cancel = CancelOnDrop::default();
        let flag = cancel.flag();
        let read = Arc::new(AtomicU64::new(0));
        let (send, updates) = async_channel::unbounded();
        let progress = read.clone();
        let job = cx.background_spawn(async move {
            process::cancelable(flag, || job(&progress, &send)).map_err(|e| e.to_string())
        });
        let task = cx.spawn(async move |this, cx| {
            let mut open = true;
            while open {
                // Many small files must not draw the window for each one.
                async_io::Timer::after(Duration::from_millis(60)).await;
                let mut news = Vec::new();
                loop {
                    match updates.try_recv() {
                        Ok(update) => news.push(update),
                        Err(e) => {
                            open = !e.is_closed();
                            break;
                        }
                    }
                }
                let shown = this.update(cx, |tool, cx| {
                    news.into_iter().for_each(|update| tool.take(update));
                    cx.notify();
                });
                if shown.is_err() {
                    return;
                }
            }
            let result = job.await;
            let _ = this.update(cx, |tool, cx| {
                tool.work = None;
                // An error of the file itself is there already.
                match result {
                    Ok(()) => tool.complete = true,
                    Err(error) => tool.error = Some(error),
                }
                cx.notify();
            });
        });
        self.work = Some(Work {
            read,
            _task: task,
            _cancel: cancel,
        });
        cx.notify();
    }

    fn take(&mut self, update: Update) {
        match update {
            Update::Files(files) => {
                self.size = files.iter().map(|file| file.size).sum();
                self.values = files.iter().map(|_| None).collect();
                self.files = files;
            }
            Update::Values(index, values) => {
                if let Some(place) = self.values.get_mut(index) {
                    *place = Some(values);
                }
            }
            Update::One(known) => {
                self.known.clone_from(&known.values);
                self.cache = Some(known);
            }
            Update::List(files, unknown) => (self.listed, self.unknown) = (files, unknown),
            Update::Checked(checked) => {
                if !matches!(checked.verdict, Verdict::Same(_)) {
                    self.problems.push(self.checked.len());
                }
                self.checked.push(checked);
            }
        }
    }

    fn progress(&self) -> Option<String> {
        let work = self.work.as_ref()?;
        if self.mode == Mode::Verify {
            let done = self.checked.len().min(self.listed);
            return Some(format!("{done} / {}", self.listed));
        }
        let part = work.read.load(Relaxed).saturating_mul(100) / self.size.max(1);
        Some(format!("{} %", part.min(100)))
    }

    fn show(&mut self, mode: Mode, cx: &mut Context<Self>) {
        if self.mode == mode {
            return;
        }
        self.work = None;
        self.error = None;
        self.note = None;
        self.mode = mode;
        self.complete = false;
        self.recall();
        if mode == Mode::Many || self.list.is_some() {
            self.start(cx);
        }
        cx.notify();
    }

    /// The files with values and their places on the disk.
    fn entries(&self) -> Vec<(PathBuf, Entry)> {
        let both = self.files.iter().zip(&self.values);
        let entries = both.filter_map(|(file, values)| {
            let Some(Ok(values)) = values else {
                return None;
            };
            let entry = Entry {
                name: file.name.clone(),
                size: file.size,
                values: values.clone(),
            };
            Some((file.path.clone(), entry))
        });
        entries.collect()
    }

    /// Files that could not be read are not in the list.
    fn left_out(&self) -> Option<String> {
        let count = self
            .values
            .iter()
            .filter(|v| matches!(v, Some(Err(_))))
            .count();
        (count > 0).then(|| {
            msg(
                "{} files cannot be read and are not in the list.",
                &[&count],
            )
        })
    }

    fn copy_list(&mut self, cx: &mut Context<Self>) {
        let entries = self.entries().into_iter().map(|(_, entry)| entry);
        let text = checksums::write(&self.algorithms, &entries.collect::<Vec<_>>(), None);
        self.note = Some(if copied(ClipboardItem::new_string(text), cx) {
            let parts = [Some(tr("Copied").to_owned()), self.left_out()];
            parts.into_iter().flatten().collect::<Vec<_>>().join(". ")
        } else {
            tr("The clipboard is busy. Copy again.").into()
        });
        cx.notify();
    }

    fn save_list(&mut self, cx: &mut Context<Self>) {
        let picker = cx.prompt_for_new_path(&self.folder, Some(&file_name(&self.algorithms)));
        // The user can calculate again while the dialog is open.
        let (entries, algorithms) = (self.entries(), self.algorithms.clone());
        let (folder, left_out) = (self.folder.clone(), self.left_out());
        let job = cx.background_spawn(async move {
            let picked = picker.await.ok().transpose().map_err(|e| e.to_string())?;
            let Some(path) = picked.flatten() else {
                return Ok(None);
            };
            let fits = checksums::save(&path, &folder, entries, &algorithms, true);
            Ok::<_, String>(Some((path, fits.map_err(|e| e.to_string())?)))
        });
        cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |tool, cx| {
                match result {
                    Ok(None) => return,
                    Ok(Some((path, fits))) => {
                        let mut note = msg("Created {}", &[&display_path(&path)]);
                        if !fits {
                            let folder = display_path(&tool.folder);
                            note.push_str(". ");
                            note.push_str(&msg("Move it to {} to verify it.", &[&folder]));
                        }
                        note.extend(left_out.map(|text| format!(". {text}")));
                        tool.note = Some(note);
                        tool.error = None;
                        tool.list = Some(path);
                    }
                    Err(error) => tool.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn choose_list(&mut self, cx: &mut Context<Self>) {
        let picker = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(tr("Choose list…").into()),
        });
        cx.spawn(async move |this, cx| {
            let picked = picker.await;
            let _ = this.update(cx, |tool, cx| {
                match picked {
                    Ok(Ok(Some(mut paths))) => {
                        tool.list = paths.pop();
                        tool.verify(cx);
                    }
                    Ok(Err(error)) => tool.error = Some(error.to_string()),
                    _ => return,
                }
                cx.notify();
            });
        })
        .detach();
    }
}

fn copy_text(place: usize, text: String, tool: &mut Tool, cx: &mut Context<Tool>) {
    let done = copied(ClipboardItem::new_string(text), cx);
    tool.copied = done.then_some(place);
    tool.note = (!done).then(|| tr("The clipboard is busy. Copy again.").into());
    cx.notify();
}

impl Tool {
    fn checkbox(&self, one: Algorithm, ui: UiColors, cx: &Context<Self>) -> Stateful<Div> {
        let checked = self.chosen.contains(&one);
        let warning = match one.safety() {
            Safety::Safe => None,
            Safety::Broken => Some(tr("Not secure. Use it only to compare.")),
            Safety::Accidents => Some(tr("Not secure. It only finds accidental damage.")),
        };
        let label = [Some(one.name()), warning];
        let label: Vec<_> = label.into_iter().flatten().collect();
        crate::button::button(one.name(), label.join(". "))
            .role(Role::CheckBox)
            .aria_toggled(checked.into())
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .when_some(warning, |s, warning| s.tooltip(tip(warning)))
            .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
            .on_click(cx.listener(move |tool, _, _, cx| {
                match tool.chosen.iter().position(|other| *other == one) {
                    Some(place) => {
                        tool.chosen.remove(place);
                    }
                    None => tool.chosen.push(one),
                }
                tool.chosen.sort_unstable();
                cx.notify();
            }))
            .child(crate::icons::checkbox(checked, ui))
            .child(one.name())
            .when(warning.is_some(), |s| {
                s.child(crate::icon!("shield-off", 14.).text_color(rgb(ui.warning)))
            })
    }

    /// Calculate with the algorithms that a new user sees selected here.
    fn reset(&self, ui: UiColors, cx: &Context<Self>) -> Stateful<Div> {
        let usual = Memory::default().algorithms(self.mode);
        let changed = self.chosen != usual;
        crate::button::button("reset", tr("Reset"))
            .flex()
            .flex_none()
            .items_center()
            .gap_1()
            .text_color(rgb(ui.link))
            .tooltip(tip(tr("Restore defaults")))
            .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
            .child(crate::icon!("rotate-ccw", 14.))
            .child(tr("Reset"))
            .map(|s| match changed {
                true => s.on_click(cx.listener(move |tool, _, _, cx| {
                    tool.chosen.clone_from(&usual);
                    tool.remember();
                    tool.start(cx);
                })),
                false => crate::button::disabled(s).opacity(0.35),
            })
    }

    fn mono(cx: &App) -> gpui::Font {
        Face::Status.font(cx.global::<Preferences>())
    }

    fn one(&self, ui: UiColors, cx: &Context<Self>) -> Div {
        let matching = self.matching(cx);
        let same = match matching {
            Some(Match::Same(one)) => Some(one),
            _ => None,
        };
        let verdict = matching.map(|matching| {
            let row = |icon: Div, color, text: String| {
                let icon = icon.flex_none().text_color(rgb(color));
                div().flex().items_center().gap_2().child(icon).child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_color(rgb(color))
                        .child(crate::speech::news(text)),
                )
            };
            match matching {
                Match::Same(one) => row(
                    crate::icon!("check", 16.),
                    ui.link,
                    msg("The same: {}", &[&one.name()]),
                ),
                Match::Different => row(
                    crate::icon!("x", 16.),
                    ui.error,
                    tr("Different. This is not the same file.").into(),
                ),
                Match::Unknown => row(
                    crate::icon!("triangle-exclamation-point", 16.),
                    ui.warning,
                    tr("This is not a known checksum. Copy all of it.").into(),
                ),
                Match::Checking => {
                    row(crate::icon!("clock", 16.), ui.muted, tr("Checking…").into())
                }
            }
        });
        let progress = self.progress();
        let rows = Algorithm::ALL.iter().enumerate().map(|(place, &one)| {
            let value = self.known.get(&one).cloned();
            let waits = self.work.is_some() && self.algorithms.contains(&one);
            let shown = match (&value, waits) {
                (Some(value), _) => value.clone(),
                (None, true) => progress.clone().unwrap_or_default(),
                _ => String::new(),
            };
            let copied = self.copied == Some(place);
            div()
                .flex()
                .items_center()
                .gap_2()
                .px_2()
                .min_h(px(28.))
                .rounded_sm()
                .when(same == Some(one), |s| s.bg(rgb(ui.selected)))
                .child(self.checkbox(one, ui, cx).w(relative(0.24)))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .font(Self::mono(cx))
                        .when(value.is_none(), |s| s.text_color(rgb(ui.muted)))
                        .child(shown),
                )
                .children(value.map(|value| {
                    let label = tr(if copied { "Copied" } else { "Copy" });
                    let name = format!("{label} · {}", one.name());
                    self.icon_button(("copy", place), name, label, ui)
                        .child(if copied {
                            crate::icon!("check", 14.)
                        } else {
                            crate::icon!("copy", 14.)
                        })
                        .on_click(cx.listener(move |tool, _, _, cx| {
                            copy_text(place, value.clone(), tool, cx);
                        }))
                }))
        });
        div()
            .flex()
            .flex_col()
            .min_h_0()
            .gap_2()
            .child(div().flex_none().child(self.field.clone()))
            .children(verdict.map(|row| row.flex_none()))
            .child(
                div()
                    .id("checksums")
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .pr_3()
                    .flex()
                    .flex_col()
                    .children(rows.map(|row| row.flex_none())),
            )
            .child(div().flex().flex_none().px_2().child(self.reset(ui, cx)))
            .children(crate::scrollbar::vertical(&self.scroll, cx))
    }

    fn icon_button(
        &self,
        id: impl Into<gpui::ElementId>,
        name: String,
        label: &'static str,
        ui: UiColors,
    ) -> Stateful<Div> {
        crate::button::button(id, name)
            .flex_none()
            .p_1()
            .rounded_sm()
            .hover(move |s| s.bg(rgb(ui.hover)))
            .tooltip(tip(label))
            .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
    }

    fn many(&self, ui: UiColors, cx: &Context<Self>) -> Div {
        let boxes = Algorithm::ALL.iter().map(|&one| self.checkbox(one, ui, cx));
        div()
            .flex()
            .flex_col()
            .min_h_0()
            .gap_3()
            .child(
                div()
                    .id("algorithms")
                    .min_h(px(28.))
                    .overflow_y_scroll()
                    .flex()
                    .flex_wrap()
                    .gap_x_4()
                    .gap_y_2()
                    .children(boxes)
                    .child(self.reset(ui, cx)),
            )
            .child(self.table(
                self.values.len() * self.algorithms.len(),
                cx.processor(move |tool, range, _: &mut Window, cx| tool.value_rows(range, ui, cx)),
                ui,
                cx,
            ))
    }

    fn table(
        &self,
        count: usize,
        rows: impl Fn(Range<usize>, &mut Window, &mut App) -> Vec<Stateful<Div>> + 'static,
        ui: UiColors,
        cx: &Context<Self>,
    ) -> Div {
        div()
            .relative()
            .flex()
            .flex_col()
            .h(px(300.))
            .min_h(px(60.))
            .border_1()
            .border_color(rgb(ui.border))
            .rounded_md()
            .child(crate::speech::list(
                tr("Checksums"),
                count,
                uniform_list("checksum-rows", count, rows)
                    .track_scroll(&self.rows)
                    .flex_1()
                    .min_h_0(),
            ))
            .children(crate::scrollbar::vertical(&self.rows, cx))
    }

    fn row(index: usize, whole: String, ui: UiColors) -> Stateful<Div> {
        div()
            .id(("row", index))
            .role(Role::ListItem)
            .aria_label(whole.clone())
            .aria_position_in_set(index)
            .min_h(px(28.))
            .w_full()
            .px_2()
            .flex()
            .items_center()
            .gap_3()
            .hover(move |s| s.bg(rgb(ui.hover)))
            .tooltip(tip(whole))
    }

    fn value_rows(
        &self,
        range: Range<usize>,
        ui: UiColors,
        cx: &Context<Self>,
    ) -> Vec<Stateful<Div>> {
        let count = self.algorithms.len().max(1);
        range
            .filter_map(|index| {
                let (file, place) = (index / count, index % count);
                let (item, one) = (self.files.get(file)?, self.algorithms.get(place)?);
                let (text, color, value) = match self.values.get(file)? {
                    Some(Ok(values)) => (values[place].clone(), ui.text, Some(&values[place])),
                    Some(Err(error)) => (error.clone(), ui.error, None),
                    None => (String::new(), ui.muted, None),
                };
                let copied = self.copied == Some(index);
                let copy = value.map(|value| match one {
                    // With the name and size, eMule can open it.
                    Algorithm::Ed2k => ed2k_link(&filename(&item.path), item.size, value),
                    _ => value.clone(),
                });
                let whole = format!("{} · {}: {text}", item.name, one.name());
                Some(
                    Self::row(index, whole, ui)
                        .child(div().flex_1().min_w_0().child(path_end(item.name.clone())))
                        .when(count > 1, |s| {
                            s.child(div().flex_none().w(px(90.)).child(one.name()))
                        })
                        .child(
                            div()
                                .w(relative(0.5))
                                .flex_none()
                                .truncate()
                                .font(Self::mono(cx))
                                .text_color(rgb(color))
                                .child(text),
                        )
                        .child(div().flex_none().w(px(16.)).when(copy.is_some(), |s| {
                            s.child(if copied {
                                crate::icon!("check", 14.)
                            } else {
                                crate::icon!("copy", 14.)
                            })
                        }))
                        .when_some(copy, |s, copy| {
                            s.cursor_pointer()
                                .on_click(cx.listener(move |tool, _, _, cx| {
                                    copy_text(index, copy.clone(), tool, cx);
                                }))
                        }),
                )
            })
            .collect()
    }

    fn verdict_rows(&self, range: Range<usize>, ui: UiColors) -> Vec<Stateful<Div>> {
        range
            .filter_map(|index| {
                let place = if self.all {
                    index
                } else {
                    *self.problems.get(index)?
                };
                Some((self.checked.get(place)?, index))
            })
            .map(|(one, index)| {
                let (icon, color, text) = match &one.verdict {
                    Verdict::Same(algorithms) => {
                        let names: Vec<_> = algorithms.iter().map(|one| one.name()).collect();
                        (crate::icon!("check", 16.), ui.link, names.join(", "))
                    }
                    Verdict::Different => {
                        (crate::icon!("x", 16.), ui.error, tr("Different").into())
                    }
                    Verdict::Missing => (
                        crate::icon!("triangle-exclamation-point", 16.),
                        ui.error,
                        tr("Missing").into(),
                    ),
                    Verdict::Unreadable(error) => (
                        crate::icon!("triangle-exclamation-point", 16.),
                        ui.error,
                        error.clone(),
                    ),
                    Verdict::Outside => (
                        crate::icon!("ban", 16.),
                        ui.warning,
                        tr("Outside of the folder of the list").into(),
                    ),
                    Verdict::Unlisted => (
                        crate::icon!("plus", 16.),
                        ui.warning,
                        tr("Not in the list").into(),
                    ),
                };
                Self::row(index, format!("{}: {text}", one.name), ui)
                    .child(icon.flex_none().text_color(rgb(color)))
                    .child(div().flex_1().min_w_0().child(path_end(one.name.clone())))
                    .child(
                        div()
                            .flex_none()
                            .max_w(relative(0.5))
                            .truncate()
                            .text_color(rgb(color))
                            .child(text),
                    )
            })
            .collect()
    }

    fn verifying(&self, ui: UiColors, cx: &Context<Self>) -> Div {
        let count = |wanted: fn(&Verdict) -> bool| {
            let problems = self.problems.iter().map(|place| &self.checked[*place]);
            problems.filter(|one| wanted(&one.verdict)).count()
        };
        let part = |text, count: usize| (count > 0).then(|| msg(text, &[&count]));
        let parts = [
            part("{} the same", self.checked.len() - self.problems.len()),
            part("{} different", count(|v| *v == Verdict::Different)),
            part("{} missing", count(|v| *v == Verdict::Missing)),
            part(
                "{} not readable",
                count(|v| matches!(v, Verdict::Unreadable(_))),
            ),
            part("{} outside", count(|v| *v == Verdict::Outside)),
            part("{} not in the list", count(|v| *v == Verdict::Unlisted)),
            part("{} lines are not checksums", self.unknown),
        ];
        let summary: Vec<_> = parts.into_iter().flatten().collect();
        let bad = !self.problems.is_empty() || self.unknown > 0;
        let color = match (self.complete, bad) {
            (true, true) => ui.error,
            (true, false) => ui.link,
            _ => ui.text,
        };
        let list = match &self.list {
            Some(path) => path_end(display_path(path)),
            None => div()
                .text_color(rgb(ui.muted))
                .child(crate::speech::text(tr(
                    "Choose a list of checksums, such as SHA256SUMS.",
                ))),
        };
        let shown = if self.all {
            self.checked.len()
        } else {
            self.problems.len()
        };
        let all = self.all;
        div()
            .flex()
            .flex_col()
            .min_h_0()
            .gap_3()
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_2()
                    .child(div().flex_1().min_w_0().child(list))
                    .child(
                        button(ui, "Choose list…", false)
                            .flex_none()
                            .on_click(cx.listener(|tool, _, _, cx| tool.choose_list(cx))),
                    ),
            )
            .when(!summary.is_empty(), |s| {
                let label = tr("Show all files");
                s.child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap_3()
                        .child(div().flex_1().min_w_0().text_color(rgb(color)).child(
                            if self.complete {
                                crate::speech::news(summary.join(" · ")).into_any_element()
                            } else {
                                crate::speech::text(summary.join(" · ")).into_any_element()
                            },
                        ))
                        .child(
                            crate::button::button("all-files", label)
                                .role(Role::CheckBox)
                                .aria_toggled(all.into())
                                .flex()
                                .flex_none()
                                .items_center()
                                .gap_2()
                                .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                                .on_click(cx.listener(|tool, _, _, cx| {
                                    tool.all = !tool.all;
                                    cx.notify();
                                }))
                                .child(crate::icons::checkbox(all, ui))
                                .child(label),
                        ),
                )
            })
            .when(shown > 0, |s| {
                s.child(self.table(
                    shown,
                    cx.processor(move |tool, range, _: &mut Window, _| {
                        tool.verdict_rows(range, ui)
                    }),
                    ui,
                    cx,
                ))
            })
    }

    fn footer(&self, ui: UiColors, cx: &Context<Self>) -> Div {
        let message = match (&self.error, &self.note) {
            (Some(error), _) => Some((error.clone(), ui.error)),
            (_, Some(note)) => Some((note.clone(), ui.muted)),
            _ if self.mode == Mode::One => None,
            _ => self.progress().map(|text| (text, ui.muted)),
        };
        let ready = self.complete && self.values.iter().any(|v| matches!(v, Some(Ok(_))));
        // GPUI takes only one hover style, so a main button has its own colors.
        let main_colors = UiColors {
            control: ui.accent,
            text: ui.on_accent,
            hover: ui.accent_hover,
            ..ui
        };
        let act = |label, enabled: bool, press: fn(&mut Self, &mut Context<Self>)| {
            let main = matches!(label, "Calculate" | "Verify");
            button(if main { main_colors } else { ui }, label, false)
                .flex_none()
                .map(|s| match enabled {
                    true => s.on_click(cx.listener(move |tool, _, _, cx| press(tool, cx))),
                    false => crate::button::disabled(s).opacity(0.35),
                })
        };
        let main = if self.work.is_some() {
            act("Cancel", true, |tool, cx| {
                tool.work = None;
                cx.notify();
            })
        } else if self.mode == Mode::Verify {
            act("Verify", self.list.is_some(), Self::start)
        } else {
            act("Calculate", !self.chosen.is_empty(), |tool, cx| {
                tool.remember();
                tool.start(cx);
            })
        };
        div()
            .flex()
            .flex_none()
            .flex_wrap()
            .items_center()
            .justify_end()
            .gap_2()
            .child(
                div()
                    .flex_1()
                    .min_w(px(120.))
                    .children(message.map(|(text, color)| {
                        let text = if self.error.is_some() || self.note.is_some() {
                            crate::speech::news(text).into_any_element()
                        } else {
                            // The progress changes all the time.
                            crate::speech::text(text).into_any_element()
                        };
                        div().text_color(rgb(color)).child(text)
                    })),
            )
            .when(self.mode == Mode::Many, |s| {
                s.child(act("Copy list", ready, Self::copy_list)).child(act(
                    "Save list…",
                    ready,
                    Self::save_list,
                ))
            })
            .child(main)
    }

    fn guide(&self, ui: UiColors) -> Div {
        let compare = tr(
            "Paste a checksum or an ed2k:// link to compare it with the file. GladTerm recognizes the algorithm by the length and calculates it even if it is not selected.",
        );
        let choose =
            tr("Select algorithms and click Calculate. GladTerm remembers your selection.");
        let create = tr(
            "Create makes a list of all files, also of those in folders. Save it beside them to verify them later.",
        );
        let verify = tr(
            "Verify compares files with a list, such as SHA256SUMS or an .sfv file. Files outside of its folder are never read.",
        );
        let shield = tr(
            "A crossed-out shield marks algorithms that are not secure: anyone can make a different file with the same value. Use SHA-256 if you have the choice.",
        );
        let lines = match self.mode {
            Mode::One => vec![compare, choose, shield],
            Mode::Many => vec![create, choose, shield],
            Mode::Verify => vec![verify],
        };
        div()
            .flex()
            .flex_col()
            .flex_none()
            .gap_1()
            .text_color(rgb(ui.muted))
            .children(lines.into_iter().map(|line| div().child(line)))
    }

    fn contents(&self, cx: &Context<Self>) -> AnyElement {
        let ui = Theme::get(cx).ui();
        let tab = |mode, label: &'static str| {
            let selected = self.mode == mode;
            crate::button::button(label, tr(label))
                .role(Role::Tab)
                .aria_selected(selected)
                .px_3()
                .py_1()
                .rounded_md()
                .when(selected, |s| {
                    s.bg(rgb(ui.selected)).text_color(rgb(ui.link))
                })
                .hover(move |s| s.bg(rgb(ui.hover)))
                .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                .on_click(cx.listener(move |tool, _, _, cx| tool.show(mode, cx)))
                .child(tr(label))
        };
        div()
            .flex()
            .flex_col()
            .min_h_0()
            .gap_3()
            .when(self.tabs, |s| {
                s.child(
                    div()
                        .flex()
                        .flex_none()
                        .gap_1()
                        .child(tab(Mode::Many, "Create"))
                        .child(tab(Mode::Verify, "Verify")),
                )
            })
            .when(self.help.get(), |s| s.child(self.guide(ui)))
            .child(match self.mode {
                Mode::One => self.one(ui, cx),
                Mode::Many => self.many(ui, cx),
                Mode::Verify => self.verifying(ui, cx),
            })
            .child(self.footer(ui, cx))
            .into_any_element()
    }
}

impl Render for Tool {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let contents = crate::button::in_reach(&*cx, || self.contents(cx));
        div().flex().flex_col().min_h_0().child(contents)
    }
}

impl Views {
    pub(super) fn show_checksums(
        &mut self,
        entries: &[File],
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let paths: Vec<_> = entries.iter().map(|entry| entry.path.clone()).collect();
        let one = matches!(entries, [one] if !one.is_dir);
        let mode = if one { Mode::One } else { Mode::Many };
        let detail = match entries {
            [one] => name_of(&one.path),
            _ => super::transfer::names(entries),
        };
        // A list among the chosen files is what they get compared with.
        let mut lists = paths.iter().filter(|path| checksums::named_like_one(path));
        let list = lists.next().filter(|_| !one && lists.next().is_none());
        let list = list.cloned();
        Self::open_checksums(mode, paths, list, detail, w, cx);
    }

    pub(super) fn verify_checksums(&mut self, list: PathBuf, w: &mut Window, cx: &mut App) {
        let detail = name_of(&list);
        Self::open_checksums(Mode::Verify, Vec::new(), Some(list), detail, w, cx);
    }

    fn open_checksums(
        mode: Mode,
        paths: Vec<PathBuf>,
        list: Option<PathBuf>,
        detail: String,
        w: &mut Window,
        cx: &mut App,
    ) {
        let view = cx.new(|cx| Tool::new(mode, paths, list, cx));
        let fields = match mode {
            Mode::One => vec![view.read(cx).field.clone()],
            _ => Vec::new(),
        };
        let help = view.read(cx).help.clone();
        let prompt = Prompt::Tool {
            fields,
            view: view.into(),
            help,
        };
        Dialog::open(tr("Checksums"), detail, prompt, w, cx, |_, _, _, _| {
            Ok(Outcome::Done)
        });
    }
}

fn name_of(path: &Path) -> String {
    match path.file_name() {
        Some(_) => filename(path),
        None => display_path(path),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Algorithm::{Sha256, Sha512};

    #[test]
    fn known_checksums_count_only_for_the_same_version_of_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("file");
        let count = AtomicU64::default();
        let read = |wanted: &[Algorithm], old: &Known| {
            Known::read(&path, wanted, Some(old.clone()), &count)
        };
        std::fs::write(&path, "first").unwrap();
        let first = Known::read(&path, &[Sha256], None, &count).unwrap();
        assert_eq!(read(&[Sha256], &first).unwrap().values, first.values);
        assert_eq!(count.load(Relaxed), 5);
        // The same size, and a rename in place as editors do it.
        std::fs::write(dir.path().join("new"), "other").unwrap();
        std::fs::rename(dir.path().join("new"), &path).unwrap();
        let second = read(&[Sha256], &first).unwrap();
        assert_ne!(second.values[&Sha256], first.values[&Sha256]);
        let both = read(&[Sha256, Sha512], &first).unwrap();
        assert_eq!(both.values[&Sha256], second.values[&Sha256]);
        // A folder with one file must not give the checksum of that file.
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir(&path).unwrap();
        std::fs::write(path.join("inside"), "first").unwrap();
        assert!(read(&[Sha256], &first).is_err());
    }

    #[test]
    fn separate_dialogs_keep_both_algorithm_choices() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("checksums.json");
        let names = |list: &[Algorithm]| list.iter().map(|one| one.name().into()).collect();
        Memory::write(&path, Mode::One, names(&[Sha512])).unwrap();
        Memory::write(&path, Mode::Many, names(&[Sha256, Sha512])).unwrap();
        let mut reopened = Memory::read(&path);
        assert_eq!(reopened.algorithms(Mode::One), [Sha512]);
        assert_eq!(reopened.algorithms(Mode::Many), [Sha256, Sha512]);
    }
}
