//! Edit a file of the host and save it. The text stays here until the host has
//! said that it is saved, or the user gives it up. Nothing is sent twice.
use super::{HostView, open, plain, preview::Got};
use crate::{
    chat_view::Draft,
    i18n::{msg, tr},
    tabs::{
        Tabs,
        dialog::{Dialog, Outcome, Prompt},
    },
    theme::UiColors,
    views::{button, notice},
    wire::host::{HostPath, Saved},
};
use gladterm_control::files::Version;
use gpui::{App, Context, Div, Entity, EntityId, Subscription, Task, Window, div, prelude::*};
use sha2::{Digest, Sha256};
use std::{
    io,
    sync::atomic::{AtomicU64, Ordering},
};

pub(super) fn hash(bytes: &[u8]) -> String {
    let digits = Sha256::digest(bytes).into_iter();
    digits.map(|byte| format!("{byte:02x}")).collect()
}

/// What to say where unsaved text is in the way.
pub(super) fn first() -> String {
    tr("Save or discard your edits first.").into()
}

/// A text on its way to the host.
struct Sent {
    revision: u64,
    sha256: String,
}

enum State {
    Idle,
    Saving {
        _work: Task<()>,
    },
    /// The connection ended after the last part. Only the file itself can tell
    /// whether it was saved.
    Unknown(Sent),
    /// The file on the host is not the one that was read.
    Changed,
}

/// The state of a text that can be edited.
pub(super) struct Edit {
    /// Another one for each text that was read, because revisions start again.
    generation: u64,
    /// The revision that the host has.
    revision: u64,
    state: State,
    _edited: Subscription,
}

impl Edit {
    pub fn new(code: &Entity<Draft>, cx: &mut Context<HostView>) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        code.update(cx, |code, _| code.release());
        Self {
            generation: NEXT.fetch_add(1, Ordering::Relaxed),
            revision: code.read(cx).revision(),
            state: State::Idle,
            _edited: cx.observe(code, |_, _, cx| cx.notify()),
        }
    }
}

/// Unsaved text exactly as the user sees it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Stamp {
    text: EntityId,
    generation: u64,
    version: Option<Version>,
    revision: u64,
    composing: bool,
}

/// What a file that was read again says about unsaved text.
#[derive(Debug, PartialEq)]
enum Verdict {
    /// It still is what the user has edited.
    Same,
    /// It has the text that was sent.
    Saved,
    Changed,
}

fn judge(known: Option<&Version>, sent: Option<&str>, found: Option<&Version>) -> Verdict {
    let Some(found) = found else {
        return Verdict::Changed; // Nobody can save it any more.
    };
    // A save makes another file, so only its bytes can tell.
    if sent == Some(&found.sha256) {
        Verdict::Saved
    } else if known == Some(found) {
        Verdict::Same
    } else {
        Verdict::Changed
    }
}

impl HostView {
    fn edit(&self) -> Option<(&Edit, &Entity<Draft>)> {
        let file = self.file.as_ref()?;
        let (_, code) = file.text.as_ref()?;
        Some((file.edit.as_ref()?, code))
    }

    pub(super) fn editable(&self) -> bool {
        self.edit().is_some()
    }

    pub(crate) fn composing(&self, cx: &App) -> bool {
        self.edit()
            .is_some_and(|(_, code)| code.read(cx).canceling_composition())
    }

    pub(crate) fn saving(&self) -> bool {
        self.edit().is_some_and(|(edit, _)| match edit.state {
            State::Saving { .. } => true,
            // It is about to become known.
            State::Unknown(_) => self.reading.is_some(),
            _ => false,
        })
    }

    /// Whether the last save may have reached the file, now or later.
    pub(super) fn unknown(&self) -> bool {
        let edit = self.edit();
        edit.is_some_and(|(edit, _)| matches!(edit.state, State::Unknown(_)))
    }

    /// Whether text would be lost without this view, or without this file.
    pub(crate) fn protected(&self, cx: &App) -> bool {
        self.edit().is_some_and(|(edit, code)| {
            matches!(edit.state, State::Saving { .. } | State::Unknown(_))
                || code.read(cx).canceling_composition()
                || code.read(cx).revision() != edit.revision
        })
    }

    pub(crate) fn stamp(&self, cx: &App) -> Option<Stamp> {
        let (edit, code) = self.edit().filter(|_| self.protected(cx))?;
        Some(Stamp {
            text: code.entity_id(),
            generation: edit.generation,
            version: self.file.as_ref()?.version.clone(),
            revision: code.read(cx).revision(),
            composing: code.read(cx).canceling_composition(),
        })
    }

    /// Whether nothing may take the place of the text. `given_up` is what the
    /// user has agreed to lose.
    pub(super) fn keeps(&self, given_up: Option<&Stamp>, cx: &App) -> bool {
        let sending = |(edit, _): (&Edit, _)| matches!(edit.state, State::Saving { .. });
        self.protected(cx)
            && (self.edit().is_some_and(sending) || self.stamp(cx).as_ref() != given_up)
    }

    /// The name and the whole path of the file, to show them.
    pub(crate) fn document(&self) -> Option<(String, String)> {
        let path = &self.file.as_ref()?.path;
        Some((plain(path.name()), self.label(path)))
    }

    /// Why the text is not saved.
    pub(crate) fn save_error(&self) -> Option<String> {
        self.file_error.clone().or_else(|| self.trouble())
    }

    fn trouble(&self) -> Option<String> {
        match self.edit()?.0.state {
            State::Unknown(_) if self.reading.is_none() => Some(msg(
                "The connection ended while saving. Press F5 to check the file on {}.",
                &[&self.host],
            )),
            State::Changed => Some(msg(
                "The file changed on {}. Your text is still here and not saved.",
                &[&self.host],
            )),
            _ => None,
        }
    }

    /// Ask about unsaved text, and then go on with what the user has given up.
    pub(super) fn leave(
        &mut self,
        w: &mut Window,
        cx: &mut Context<Self>,
        next: impl FnOnce(&mut Self, Option<Stamp>, &mut Context<Self>) + 'static,
    ) {
        if !self.protected(cx) {
            return next(self, None, cx);
        }
        let view = cx.entity();
        let Some(tabs) = w.root::<Tabs>().flatten() else {
            return;
        };
        w.defer(cx, move |w, cx| {
            tabs.update(cx, |tabs, cx| tabs.ask_save_host(view, w, cx, next));
        });
    }

    pub(super) fn leave_file(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.leave(w, cx, |view, given_up, cx| {
            if !view.keeps(given_up.as_ref(), cx) {
                view.close_file(cx);
                cx.notify();
            }
        });
    }

    /// Read the file again in the place of the text, after a question.
    fn discard(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.file.as_ref().map(|file| file.path.clone()) else {
            return;
        };
        let Some(seen) = self.stamp(cx) else {
            return self.read(path, None, cx);
        };
        let view = cx.weak_entity();
        Dialog::open(
            tr("Discard edits"),
            self.label(&path),
            Prompt::Confirm {
                action: tr("Discard"),
                warning: Some(tr("Changes you haven’t saved will be discarded.").into()),
            },
            w,
            cx,
            move |_, _, _, cx| {
                view.update(cx, |view, cx| {
                    anyhow::ensure!(
                        !view.keeps(Some(&seen), cx),
                        tr("The open file changed. Nothing was discarded.")
                    );
                    // The text goes once the one of the host is here.
                    view.read(path.clone(), Some(seen.clone()), cx);
                    Ok(Outcome::Done)
                })?
            },
        );
    }

    /// Send the text once, if it replaces what was read.
    pub(crate) fn save(&mut self, cx: &mut Context<Self>) {
        if self.saving() || self.composing(cx) || !self.protected(cx) {
            return;
        }
        let (Some(tree), Some(file)) = (&self.tree, &mut self.file) else {
            return;
        };
        let path = file.path.clone();
        let (Some(edit), Some((encoding, code)), Some(expected)) =
            (&mut file.edit, &file.text, file.version.clone())
        else {
            return;
        };
        if let State::Unknown(_) = edit.state {
            // First find out what became of the text that was sent.
            return self.read(path, None, cx);
        }
        code.update(cx, |code, _| code.finish_typing());
        let (text, revision) = (code.read(cx).file().clone(), code.read(cx).revision());
        let (encoding, route, root) = (*encoding, self.route.clone(), tree.root.clone());
        let to = path.clone();
        let work = cx.background_spawn(async move {
            let Some(bytes) = encoding.encode(&text.to_string()) else {
                let error = msg(
                    "Some characters of this text do not exist in {}.",
                    &[&encoding.label()],
                );
                return (Saved::Failed(io::Error::other(error)), None);
            };
            let sent = Sent {
                revision,
                sha256: hash(&bytes),
            };
            let saved = match open(&route, &root).await {
                Ok(mut files) => files.write(&to, expected, &bytes).await,
                Err(error) => Saved::Failed(error),
            };
            (saved, Some((sent, bytes)))
        });
        edit.state = State::Saving {
            _work: cx.spawn(async move |this, cx| {
                let (saved, sent) = work.await;
                let _ = this.update(cx, |view, cx| view.saved(saved, sent, cx));
            }),
        };
        self.file_error = None;
        file.choosing = None;
        // A read that is on its way can still have the old text.
        self.reading = None;
        self.asked = Some(path);
        cx.notify();
    }

    fn saved(&mut self, saved: Saved, sent: Option<(Sent, Vec<u8>)>, cx: &mut Context<Self>) {
        cx.notify();
        self.reached(match &saved {
            Saved::Failed(error) | Saved::Unknown(error) => Some(error),
            _ => None,
        });
        let error = match &saved {
            Saved::Failed(error) => {
                let (_, path) = self.document().unwrap_or_default();
                Some(msg("Cannot save {}. {}", &[&path, &self.explain(error)]))
            }
            _ => None,
        };
        // Nothing takes the place of the file during a save.
        let Some(file) = &mut self.file else {
            return;
        };
        let Some(edit) = &mut file.edit else {
            return;
        };
        edit.state = match (saved, sent) {
            (Saved::Done(id), Some((sent, bytes))) => {
                edit.revision = sent.revision;
                file.size = bytes.len() as u64;
                file.bytes = bytes;
                let sha256 = sent.sha256;
                file.version = Some(Version { id, sha256 });
                State::Idle
            }
            (Saved::Unknown(_), Some((sent, _))) => State::Unknown(sent),
            (Saved::Changed, _) => State::Changed,
            _ => State::Idle,
        };
        self.file_error = error;
    }

    /// The file on screen was read again. This never changes unsaved text.
    pub(super) fn compare(&mut self, got: Got) {
        let Some(file) = &mut self.file else {
            return;
        };
        let Some(edit) = &mut file.edit else {
            return;
        };
        let sent = match &edit.state {
            State::Saving { .. } => return,
            State::Unknown(sent) => Some(sent),
            _ => None,
        };
        let asked = sent.is_some();
        let hash = sent.map(|sent| sent.sha256.as_str());
        match judge(file.version.as_ref(), hash, got.version.as_ref()) {
            Verdict::Saved => {
                edit.revision = sent.map_or(edit.revision, |sent| sent.revision);
                file.size = got.start.size;
                file.bytes = got.start.bytes;
                file.version = got.version;
                edit.state = State::Idle;
            }
            Verdict::Same => {
                file.version = got.version;
                edit.state = State::Idle;
                if asked {
                    let text = tr("Your text was not saved. Save it again.");
                    self.file_error = Some(text.into());
                }
            }
            Verdict::Changed => edit.state = State::Changed,
        }
    }

    /// Whether the text on screen already is this version. Then its place and its
    /// undo steps stay.
    pub(super) fn has(&mut self, path: &HostPath, got: &Got) -> bool {
        let Some(file) = self.file.as_mut().filter(|file| file.path == *path) else {
            return false;
        };
        let (Some(edit), Some((encoding, _))) = (&mut file.edit, &file.text) else {
            return false;
        };
        // Without edits, another file with the same text is as good.
        let hash = |version: &Option<Version>| version.as_ref().map(|v| v.sha256.clone());
        let same = got.version.is_some()
            && hash(&file.version) == hash(&got.version)
            && got
                .text
                .as_ref()
                .is_some_and(|(found, _)| found == encoding);
        if same {
            // The encoding on screen is the one that was asked for.
            file.undecoded = None;
            file.version.clone_from(&got.version);
            edit.state = State::Idle;
        }
        same
    }

    /// They stand below the text, so that the first edit does not move it.
    pub(super) fn save_buttons(&self, ui: UiColors, cx: &Context<Self>) -> Option<Div> {
        let (edit, _) = self.edit()?;
        let changed = matches!(edit.state, State::Changed);
        if !self.protected(cx) || self.saving() || changed {
            return None;
        }
        // Before the next save, F5 has to find out about the last one.
        let unknown = matches!(edit.state, State::Unknown(_));
        let save = button(ui, "Save", true).on_click(cx.listener(|view, _, _, cx| view.save(cx)));
        let discard = button(ui, "Discard", false)
            .on_click(cx.listener(|view, _, w, cx| view.discard(w, cx)));
        Some(
            div()
                .flex()
                .gap_2()
                .child(discard)
                .children((!unknown).then_some(save)),
        )
    }

    pub(super) fn save_notice(&self, ui: UiColors, cx: &Context<Self>) -> Option<impl IntoElement> {
        let text = self.trouble()?;
        let (edit, _) = self.edit()?;
        let changed = matches!(edit.state, State::Changed);
        let buttons = changed.then(|| {
            div()
                .flex()
                .flex_wrap()
                .gap_2()
                .px_3()
                .pb_2()
                .child(
                    button(ui, "Copy", false)
                        .on_click(cx.listener(|view, _, _, cx| view.copy_text(cx))),
                )
                .child(
                    button(ui, "Reload", false)
                        .on_click(cx.listener(|view, _, w, cx| view.discard(w, cx))),
                )
        });
        let notice = notice(ui, &text);
        // The bar above has a button with the same name.
        let pane = div().id("save-notice").flex_none();
        Some(pane.child(notice).children(buttons))
    }

    /// Whether only the age of the host keeps the user from editing.
    pub(super) fn outdated(&self) -> Option<String> {
        let file = self.file.as_ref()?;
        (!file.saves && !file.is_partial() && file.text.is_some()).then(|| self.too_old())
    }

    /// What the status bar says about the file.
    pub(super) fn mode(&self, cx: &App) -> Option<&'static str> {
        if self.file.is_none() && self.git.patch.is_none() {
            return None;
        }
        if !self.editable() {
            return Some(tr("Read only"));
        }
        if self.saving() {
            return Some(tr("Saving…"));
        }
        self.protected(cx).then(|| tr("Edited"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_read_after_an_unknown_save_decides_by_the_contents() {
        let version = |id, text: &str| Version {
            id: [1, id],
            sha256: hash(text.as_bytes()),
        };
        let (old, sent) = (version(1, "old"), hash(b"new"));
        let judge = |sent, found: Option<&Version>| judge(Some(&old), sent, found);
        for sent in [None, Some(&*sent)] {
            assert_eq!(judge(sent, Some(&old)), Verdict::Same);
            assert_eq!(judge(sent, Some(&version(2, "old"))), Verdict::Changed);
            assert_eq!(judge(sent, Some(&version(1, "other"))), Verdict::Changed);
            assert_eq!(judge(sent, None), Verdict::Changed);
        }
        let new = version(2, "new");
        assert_eq!(judge(Some(&sent), Some(&new)), Verdict::Saved);
        assert_eq!(judge(None, Some(&new)), Verdict::Changed);
        let empty = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
        assert_eq!(hash(b""), empty);
    }
}
