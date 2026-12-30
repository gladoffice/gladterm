//! The menu, the buttons, the dialogs and the progress of [`Work`].
use super::{
    super::{
        Entry, Kind, UiColors, Views, button, display_path, filename, files_views, msg, notice,
        project::menu::pick, tr, transfer,
    },
    work::{Done, Failure, Work, common_folder, default_name, look, stem},
};
use crate::{
    chat_view::Draft,
    platform::{
        archive::{Format, Level, staging::LeftOut},
        process::CancelOnDrop,
    },
    tabs::dialog::{Dialog, Outcome, Prompt},
    theme::Theme,
};
use gladterm_control::commands;
use gpui::{
    AnyWindowHandle, AsyncApp, ClickEvent, Context, Div, Entity, Role, SharedString, Task, Window,
    div, prelude::*, rgb,
};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
};

/// Where the contents of an archive go.
#[derive(Clone, Copy)]
pub(in crate::views) enum Extract {
    Named,
    Here,
    To,
}

impl Extract {
    pub const ALL: [Self; 3] = [Self::Named, Self::Here, Self::To];

    pub fn label(self, archive: &Path) -> String {
        match self {
            Self::Named => {
                let name = stem(archive.file_name().unwrap_or_default());
                msg("Extract to “{}” folder", &[&display_path(name.as_ref())])
            }
            Self::Here => tr("Extract here").into(),
            Self::To => tr("Extract to…").into(),
        }
    }
}

/// Whether the menu offers to extract it. The contents decide later.
pub(in crate::views) fn named_like_one(item: &Entry) -> bool {
    !item.is_dir && crate::worker::archive(&filename(&item.path))
}

/// Ends its work when it goes away.
pub(in crate::views) struct Job {
    id: u64,
    title: String,
    extracts: bool,
    cancel: CancelOnDrop,
    _task: Task<()>,
}

impl Job {
    pub fn cancel(&self) {
        self.cancel.cancel();
    }
}

impl Views {
    /// Work in a thread of its own, because it can take long. A command also
    /// says where it may write, and can cancel the work with the result.
    pub(crate) fn start_work(
        &mut self,
        work: Work,
        allowed: impl Fn(&Path) -> Result<(), commands::Failure> + Send + 'static,
        cx: &mut Context<Self>,
        done: impl FnOnce(&mut Self, Result<Done, Failure>, &mut Context<Self>) + 'static,
    ) -> Arc<AtomicBool> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        self.say(None, false);
        let title = work.title();
        let extracts = matches!(work, Work::Extract { .. });
        let cancel = CancelOnDrop::default();
        let flag = cancel.flag();
        let canceled = flag.clone();
        let (tx, rx) = async_channel::bounded(1);
        std::thread::spawn(move || {
            let _ = tx.send_blocking(work.run(&canceled, &allowed));
        });
        let task = cx.spawn(async move |this, cx| {
            let result = rx.recv().await.unwrap_or(Err(Failure::Canceled));
            let _ = this.update(cx, |v, cx| {
                v.archives.retain(|job| job.id != id);
                if let Ok(done) = &result {
                    v.show_made(done, extracts, cx);
                }
                done(v, result, cx);
                cx.notify();
            });
        });
        self.archives.push(Job {
            id,
            title,
            extracts,
            cancel,
            _task: task,
        });
        cx.notify();
        flag
    }

    /// Editor has a line for errors, and shows the rest on the archive.
    fn say(&mut self, text: Option<String>, error: bool) {
        if self.kind == Kind::Editor {
            self.nav.file_error = text.clone().filter(|_| error);
            self.notice = text.filter(|_| !error);
        } else {
            self.notice = text;
        }
    }

    /// Select the result here, or in a Files pane that shows its folder.
    fn show_made(&mut self, done: &Done, extracts: bool, cx: &mut Context<Self>) {
        let Some(first) = done.paths.first() else {
            return self.say(left_out(&done.removed), true);
        };
        let Some(folder) = first.parent() else { return };
        let files = self.kind == Kind::Files;
        self.show_changed(HashSet::from([folder]), files.then_some(folder), cx);
        let shown = files && first.starts_with(&self.root);
        if shown {
            self.reveal_made(first.clone());
        } else if !files {
            let other = files_views(cx).into_iter().find(|files| {
                let view = files.read(cx);
                view.visible && view.dirs.contains_key(folder)
            });
            if let Some(other) = other {
                other.update(cx, |v, cx| {
                    v.reveal_made(first.clone());
                    cx.notify();
                });
            }
        }
        let place = (!shown).then(|| {
            if extracts && done.paths.len() == 1 {
                msg("Extracted to {}", &[&display_path(first)])
            } else if extracts {
                msg("Extracted to {}", &[&display_path(folder)])
            } else {
                msg("Created {}", &[&display_path(first)])
            }
        });
        let text: Vec<_> = place.into_iter().chain(left_out(&done.removed)).collect();
        self.say((!text.is_empty()).then(|| text.join(" ")), false);
    }

    fn reveal_made(&mut self, path: PathBuf) {
        self.multi.clear();
        self.selection = Some(path);
        self.revealing = true;
        self.finish_reveal();
    }

    pub(in crate::views) fn extract(
        &mut self,
        archive: PathBuf,
        how: Extract,
        w: &Window,
        cx: &mut Context<Self>,
    ) {
        let window = w.window_handle();
        let to = match how {
            Extract::Named => None,
            Extract::Here => archive.parent().map(Path::to_owned),
            Extract::To => {
                let path = archive.clone();
                // The user chose the file that is there before the question.
                let look = cx.background_spawn(async move { look(&path) });
                let ask = async move |cx: &mut AsyncApp| {
                    let seen = look.await.map_err(Failure::text)?;
                    let folder = cx.update(|cx| pick(cx)).await;
                    let folder =
                        folder.map_err(|e| Some(msg("Cannot choose a folder. {}", &[&e])))?;
                    Ok(folder.map(|folder| Work::Extract {
                        archive,
                        to: Some(folder),
                        password: None,
                        seen: Arc::new(seen.into()),
                    }))
                };
                return cx
                    .spawn(async move |this, cx| {
                        let asked = ask(cx).await;
                        let _ = this.update(cx, |v, cx| match asked {
                            Ok(Some(work)) => v.work(work, window, cx),
                            Ok(None) => {}
                            Err(error) => {
                                v.say(error, true);
                                cx.notify();
                            }
                        });
                    })
                    .detach();
            }
        };
        let work = Work::Extract {
            archive,
            to,
            password: None,
            seen: Arc::default(),
        };
        self.work(work, window, cx);
    }

    fn work(&mut self, work: Work, window: AnyWindowHandle, cx: &mut Context<Self>) {
        let again = work.clone();
        self.start_work(
            work,
            |_| Ok(()),
            cx,
            move |v, result, cx| match result {
                Ok(_) => {}
                Err(Failure::Password { wrong }) => v.ask_password(again, wrong, window, cx),
                Err(error) => v.say(error.text(), true),
            },
        );
    }

    fn ask_password(
        &mut self,
        work: Work,
        wrong: bool,
        window: AnyWindowHandle,
        cx: &mut Context<Self>,
    ) {
        let title = work.title();
        let views = cx.weak_entity();
        let asked = window.update(cx, |_, w, cx| {
            // Do not take away what somebody writes in another dialog.
            if Dialog::is_open(w, cx) {
                return false;
            }
            let label = tr("Password");
            let field = password_field(label, cx);
            let detail = if wrong {
                msg("Wrong password for {}. Try again.", &[&title])
            } else {
                msg("{} needs a password.", &[&title])
            };
            let prompt = Prompt::Form {
                action: tr("Extract"),
                fields: vec![field.clone()],
                view: field.clone().into(),
            };
            Dialog::open(label, detail, prompt, w, cx, move |_, _, w, cx| {
                let text = field.read(cx).text().to_owned();
                anyhow::ensure!(!text.is_empty(), tr("Enter the password."));
                let mut work = work.clone();
                if let Work::Extract { password, .. } = &mut work {
                    *password = Some(text);
                }
                let window = w.window_handle();
                views.update(cx, |v, cx| v.work(work, window, cx))?;
                Ok(Outcome::Done)
            });
            true
        });
        if !asked.unwrap_or(false) {
            let text = msg("{} needs a password. Extract it again.", &[&title]);
            self.say(Some(text), true);
        }
    }

    pub(in crate::views) fn ask_compress(
        &mut self,
        entries: Vec<Entry>,
        w: &Window,
        cx: &mut Context<Self>,
    ) {
        let paths: Vec<_> = entries.iter().map(|item| item.path.clone()).collect();
        let Some(folder) = common_folder(&paths) else {
            return;
        };
        let name = default_name(&paths);
        let detail = msg(
            "Put {} into a new archive in {}.",
            &[&transfer::names(&entries), &display_path(folder)],
        );
        let end = name.len();
        let form = cx.new(|cx| Form::new(name.clone(), cx));
        let fields = vec![form.read(cx).name.clone(), form.read(cx).password.clone()];
        let first = fields[0].clone();
        let prompt = Prompt::Form {
            action: tr("Compress"),
            fields,
            view: form.clone().into(),
        };
        let views = cx.weak_entity();
        Dialog::open(tr("Compress"), detail, prompt, w, cx, move |_, _, w, cx| {
            let work = form.read(cx).work(entries.clone(), cx);
            work.check().map_err(anyhow::Error::msg)?;
            let window = w.window_handle();
            views.update(cx, |v, cx| v.work(work, window, cx))?;
            Ok(Outcome::Done)
        });
        w.defer(cx, move |w, cx| {
            first.update(cx, |field, cx| field.select_prefix(end, w, cx));
        });
    }

    /// Extract the archive in Editor.
    pub(in crate::views) fn extract_buttons(
        &self,
        ui: UiColors,
        cx: &Context<Self>,
    ) -> Option<Div> {
        let path = self.file.clone().filter(|_| self.kind == Kind::Editor)?;
        let row = div().flex().flex_none().flex_wrap().gap_1().p_2();
        Some(row.children(Extract::ALL.map(|how| {
            let label = how.label(&path);
            let path = path.clone();
            choice(("extract", how as usize), label, false, ui)
                .on_click(cx.listener(move |v, _, w, cx| v.extract(path.clone(), how, w, cx)))
        })))
    }

    pub(in crate::views) fn archive_status(&self, ui: UiColors, cx: &Context<Self>) -> Option<Div> {
        if self.archives.is_empty() {
            return None;
        }
        Some(
            div()
                .flex_none()
                .flex()
                .flex_col()
                .children(self.archives.iter().map(|job| {
                    let canceled = job.cancel.canceled();
                    let label = match (canceled, job.extracts) {
                        (true, _) => tr("Canceling…").to_owned(),
                        (_, true) => msg("Extracting {}…", &[&job.title]),
                        (_, false) => msg("Compressing {}…", &[&job.title]),
                    };
                    let id = job.id;
                    let cancel = cx.listener(move |v: &mut Self, _, _, cx| {
                        if let Some(job) = v.archives.iter().find(|job| job.id == id) {
                            job.cancel();
                        }
                        cx.notify();
                    });
                    div()
                        .id(("archive", id))
                        .flex()
                        .items_center()
                        .pr_2()
                        .child(notice(ui, &label).flex_1().min_w_0())
                        .when(!canceled, |row| {
                            row.child(button(ui, "Cancel", false).flex_none().on_click(cancel))
                        })
                })),
        )
    }
}

fn left_out(removed: &LeftOut) -> Option<String> {
    let text = |text, paths: &[PathBuf]| {
        let names = paths.iter().map(|path| display_path(path)).collect();
        (!paths.is_empty()).then(|| msg(text, &[&transfer::some(names)]))
    };
    let outside = text(
        "Left out {}. Such links and devices can reach files outside of the folder.",
        &removed.outside,
    );
    let names = text(
        "Left out {}. Windows does not allow such names.",
        &removed.names,
    );
    let texts: Vec<_> = outside.into_iter().chain(names).collect();
    (!texts.is_empty()).then(|| texts.join(" "))
}

fn password_field(label: &str, cx: &mut gpui::App) -> Entity<Draft> {
    cx.new(|cx| {
        let mut field = Draft::field(label, label, cx).secret();
        field.focus = field.focus.tab_stop(true);
        field
    })
}

fn choice(
    id: impl Into<gpui::ElementId>,
    label: impl Into<SharedString>,
    selected: bool,
    ui: UiColors,
) -> gpui::Stateful<Div> {
    let label = label.into();
    crate::button::button(id, label.clone())
        .max_w_full()
        .px_2()
        .py_1()
        .rounded_md()
        .bg(rgb(if selected { ui.selected } else { ui.control }))
        .text_color(rgb(if selected { ui.link } else { ui.text }))
        .hover(move |s| s.bg(rgb(ui.hover)))
        .on_mouse_down(gpui::MouseButton::Left, |_, w, _| w.prevent_default())
        .child(div().truncate().child(label))
}

/// What the dialog for a new archive asks.
struct Form {
    name: Entity<Draft>,
    password: Entity<Draft>,
    formats: Vec<Format>,
    format: Format,
    level: Level,
    hide_names: bool,
}

impl Form {
    fn new(name: String, cx: &mut Context<Self>) -> Self {
        Self {
            name: cx.new(|cx| {
                let label = tr("File name");
                let mut field = Draft::field(label, label, cx);
                field.focus = field.focus.tab_stop(true);
                field.set_text(name, cx);
                field
            }),
            password: password_field(tr("Password (optional)"), cx),
            formats: Format::available(),
            format: Format::Zip,
            level: Level::default(),
            hide_names: false,
        }
    }

    fn work(&self, entries: Vec<Entry>, cx: &gpui::App) -> Work {
        let password = self.password.read(cx).text();
        let locked = self.format.encrypts() && !password.is_empty();
        Work::Compress {
            entries,
            name: self.name.read(cx).text().into(),
            format: self.format,
            level: self.level,
            password: locked.then(|| password.into()),
            hide_names: self.hide_names && self.format == Format::SevenZip,
        }
    }
}

impl Render for Form {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::button::in_reach(&*cx, || self.contents(cx))
    }
}

impl Form {
    fn contents(&self, cx: &Context<Self>) -> Div {
        let ui = Theme::get(cx).ui();
        let formats = self.formats.iter().map(|&format| {
            let selected = format == self.format;
            choice(format.extension(), format.label(), selected, ui)
                .aria_selected(selected)
                .on_click(cx.listener(move |form, e: &ClickEvent, w, cx| {
                    form.format = format;
                    // The field or box with the focus may go with the old
                    // format, and the dialog would get no more keys. A
                    // password that is being typed stays in its field.
                    let password = form.password.read(cx).focus.is_focused(w);
                    if matches!(e, ClickEvent::Mouse(_)) && !(password && format.encrypts()) {
                        w.focus(&form.name.read(cx).focus.clone(), cx);
                    }
                    cx.notify();
                }))
        });
        let levels = Level::ALL.map(|level| {
            let selected = level == self.level;
            choice(level.label(), tr(level.label()), selected, ui)
                .aria_selected(selected)
                .on_click(cx.listener(move |form, _, _, cx| {
                    form.level = level;
                    cx.notify();
                }))
        });
        let hide = self.hide_names;
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(div().flex_1().min_w_0().child(self.name.clone()))
                    .child(
                        div()
                            .flex_none()
                            .text_color(rgb(ui.muted))
                            .child(format!(".{}", self.format.extension())),
                    ),
            )
            .child(div().flex().flex_wrap().gap_1().children(formats))
            .child(div().flex().flex_wrap().gap_1().children(levels))
            .when(self.format.encrypts(), |s| s.child(self.password.clone()))
            .when(self.format == Format::SevenZip, |s| {
                let label = tr("Hide file names");
                s.child(
                    crate::button::button("hide-names", label)
                        .role(Role::CheckBox)
                        .aria_toggled(hide.into())
                        .flex()
                        .items_center()
                        .gap_2()
                        .on_mouse_down(gpui::MouseButton::Left, |_, w, _| w.prevent_default())
                        .on_click(cx.listener(|form, _, _, cx| {
                            form.hide_names = !form.hide_names;
                            cx.notify();
                        }))
                        .child(crate::icons::checkbox(hide, ui))
                        .child(label),
                )
            })
    }
}
