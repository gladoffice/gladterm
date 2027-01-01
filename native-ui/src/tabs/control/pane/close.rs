//! Close a pane without a question. What the interface would ask needs an option.
use super::{Answer, Order, queue::Turn, when_free};
use crate::{
    chat_view::lasting_folder,
    tabs::{Mode, Tabs, close::all_ended, unsaved::Going},
    theme::{ClosePolicy, Preferences},
    views::Views,
    wire::End,
};
use anyhow::{Result, anyhow, bail, ensure};
use futures_lite::future;
use gladterm_control::{commands::Failure, permission::Level};
use gpui::{App, AsyncWindowContext, Context, Entity, WeakEntity, Window};
use std::{collections::HashSet, time::Duration};

#[derive(Clone, Copy)]
pub(super) struct How {
    pub keep: bool,
    pub end: bool,
    pub force: bool,
    pub save: bool,
    pub discard: bool,
}

impl How {
    fn check(self) -> Result<(), Failure> {
        if self.keep && self.end {
            return Err(Failure::usage("Use --keep or --end."));
        }
        if self.save && self.discard {
            return Err(Failure::usage("Use --save or --discard."));
        }
        if self.force && self.keep {
            return Err(Failure::usage("--force belongs to --end."));
        }
        Ok(())
    }

    /// Whether to end the session. `finished` sessions have no program.
    fn ends(self, finished: bool, policy: ClosePolicy) -> Result<bool, Failure> {
        if self.keep || self.end {
            return Ok(self.end);
        }
        if finished {
            return Ok(false);
        }
        match policy {
            ClosePolicy::Keep => Ok(false),
            ClosePolicy::End => Ok(true),
            ClosePolicy::Ask => Err(Failure::usage(
                "Use --keep to leave the session in the background or --end to end it.",
            )),
        }
    }
}

/// What has to happen before the pane can close.
enum Step {
    Save(Entity<Views>),
    Detach {
        keep_draft: bool,
        /// Unsaved work gets lost, as the caller wants.
        loses: bool,
    },
    End,
}

impl Tabs {
    pub(super) fn close_command(
        &mut self,
        pane: u64,
        how: How,
        mut turn: Turn,
        order: &Order,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Answer> {
        how.check()?;
        let order = order.clone();
        Answer::later(
            cx.spawn_in(w, async move |this, cx| {
                turn.wait().await;
                let mut step =
                    when_free(&this, cx, |tabs, _, cx| tabs.close_step(pane, how, cx)).await?;
                if matches!(step, Step::Save(_)) {
                    turn = permitted(&this, &order, Level::Input, None, turn, cx).await?;
                    step =
                        when_free(&this, cx, |tabs, _, cx| tabs.close_step(pane, how, cx)).await?;
                }
                if let Step::Save(view) = step {
                    // A slow disk can take a while. Others go first.
                    drop(turn);
                    save(&this, &view, cx).await?;
                    turn = this.update(cx, |tabs, _| tabs.layout_queue.enter())?;
                    turn.wait().await;
                    step =
                        when_free(&this, cx, |tabs, _, cx| tabs.close_step(pane, how, cx)).await?;
                }
                let ends = matches!(step, Step::End);
                let loses = matches!(step, Step::Detach { loses: true, .. });
                // The options answer for what is unsaved now, not for later edits.
                let going = Going::Panes(HashSet::from([pane]));
                let agreed = this.read_with(cx, |tabs, cx| tabs.unsaved(&going, cx))?;
                if ends || loses {
                    // The question names a terminal of this computer.
                    let object = this
                        .read_with(cx, |tabs, cx| {
                            tabs.terminal_in(pane)
                                .is_some_and(|page| page.read(cx).route.host().is_none())
                        })?
                        .then_some(pane)
                        .filter(|_| ends);
                    turn = permitted(&this, &order, Level::Manage, object, turn, cx).await?;
                }
                when_free(&this, cx, |_, _, _| Ok(())).await?;
                if ends {
                    let agents = this.update(cx, |tabs, cx| {
                        tabs.read_closing_agents(&HashSet::from([pane]), cx)
                    })?;
                    agents.await;
                }
                // Nothing may wait after this check, or a program can start.
                let mut mode = End::Explicit;
                if ends && !how.force {
                    // Typed at the prompt of this pane, the command itself is
                    // the program in the foreground.
                    let own = (order.caller == Some(pane)).then_some(order.pid);
                    mode = idle(&this, pane, own, cx).await?;
                }
                // Look again. The user can have typed a draft while this waited.
                this.update_in(cx, move |tabs, w, cx| {
                    tabs.free(w, cx)?;
                    let step = tabs.close_step(pane, how, cx)?;
                    ensure!(
                        ends || !matches!(step, Step::End),
                        "The setting for closing changed. Use --keep or --end."
                    );
                    ensure!(
                        !tabs.unsaved_since(&agreed, &going, cx),
                        "The user changed something in this pane. Try again."
                    );
                    tabs.close_now(pane, step, mode, turn, w, cx)
                })??
                .await
            }),
            cx,
        )
    }

    fn close_step(&self, pane: u64, how: How, cx: &Context<Self>) -> Result<Step> {
        self.movable(pane, cx)?;
        let Some(client) = self.terminal_in(pane) else {
            let item = self.tools.get(&pane);
            let editor = item.and_then(|item| self.editor(item));
            let mut loses = self.commit_messages(item, cx).is_some();
            ensure!(
                !loses || how.discard,
                "The user wrote a commit message in this pane. Commit it first or use --discard to lose it."
            );
            if let Some(view) = editor
                && self.needs_save(std::slice::from_ref(&view), cx)
            {
                if how.save {
                    return Ok(Step::Save(view));
                }
                ensure!(
                    how.discard,
                    "A file in this pane has unsaved changes. Use --save or --discard."
                );
                loses = true;
            }
            if !self.unsaved_hosts(item, cx).is_empty() {
                ensure!(
                    how.discard,
                    "A file of the host has unsaved changes in this pane. Save it there or use --discard."
                );
                loses = true;
            }
            return Ok(Step::Detach {
                keep_draft: false,
                loses,
            });
        };
        let page = client.read(cx);
        ensure!(
            !page.composing(cx),
            "The user is entering text in this pane. Try again."
        );
        let end = how.ends(
            page.frame.exit.is_some(),
            cx.global::<Preferences>().close_tab,
        )?;
        if end {
            ensure!(
                !page.view.watching(),
                "This pane only watches the session. Use --keep or take control first."
            );
            ensure!(
                !matches!(page.mode, Mode::Disconnected),
                "This pane is offline. Use --keep or reconnect first."
            );
        }
        let draft = page.conversation.has_draft(cx);
        // An earlier pane of this session can have left a draft in the window.
        let lost = draft || end && self.kept_draft(&page.view.instance, page.view.id);
        if lost && !how.discard {
            if end {
                bail!(
                    "The user wrote a message here and has not sent it. Use --keep --save to keep it or --discard to lose it."
                );
            }
            ensure!(
                how.save,
                "The user wrote a message here and has not sent it. Use --save to keep it for later or --discard to lose it."
            );
            ensure!(
                self.can_keep_drafts(&HashSet::from([pane]), cx),
                "This draft cannot be kept. Send it or use --discard."
            );
        }
        Ok(if end {
            Step::End
        } else {
            Step::Detach {
                keep_draft: draft && !how.discard,
                loses: lost && how.discard,
            }
        })
    }

    /// The last step. It finishes even if it closes the caller's own terminal.
    fn close_now(
        &mut self,
        pane: u64,
        step: Step,
        mode: End,
        turn: Turn,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<gpui::Task<Result<()>>> {
        let keys = HashSet::from([pane]);
        // What is unsaved now is in the options of the command.
        let going = Going::Panes(keys.clone());
        let agreed = self.unsaved(&going, cx);
        let requests = match step {
            Step::Save(_) => bail!("The file changed again. Try again."),
            Step::Detach { keep_draft, .. } => {
                if keep_draft {
                    self.keep_drafts(&keys, cx);
                }
                self.close_pane(&keys, w, cx);
                return Ok(gpui::Task::ready(Ok(())));
            }
            Step::End => self.end_panes(&keys, mode, cx),
        };
        let work = cx.spawn_in(w, async move |this, cx| {
            let _turn = turn;
            let (ended, failed) = requests.await;
            all_ended(&failed)?;
            this.update_in(cx, |tabs, w, cx| {
                let new = tabs.unsaved_since(&agreed, &going, cx);
                tabs.forget_ended(&ended, cx);
                ensure!(
                    !new,
                    "The session ended, but the user wrote something in this pane meanwhile. It stays open."
                );
                tabs.close_pane(&ended, w, cx);
                Ok(())
            })?
        });
        Ok(Self::settle(work, cx))
    }

    fn close_pane(&mut self, keys: &HashSet<u64>, w: &mut Window, cx: &mut Context<Self>) {
        let dialog = self.panel.is_some();
        let before = self.before(w, cx);
        self.remember_closed(keys, cx);
        self.remove_pages(keys, w, cx);
        if self.panel.is_some() {
            // It opened while the session ended, and keeps the keyboard.
            return self.refresh_layout(w, cx);
        }
        // So does a menu, or the place without text after either closed.
        let keyboard = w.focused(cx).filter(|focus| {
            let menu = self.view_menu.as_ref().map(|menu| &menu.focus);
            *focus == self.nowhere || menu == Some(focus)
        });
        // The pane is gone, so there is none to select in its place.
        self.restore(before, 0, false, w, cx);
        if dialog {
            self.show(w, cx);
        }
        if let Some(keyboard) = keyboard {
            w.focus(&keyboard, cx);
        }
    }
}

/// Ask for a permission. The user can take a minute to answer, so others go
/// first meanwhile.
async fn permitted(
    this: &WeakEntity<Tabs>,
    order: &Order,
    level: Level,
    object: Option<u64>,
    turn: Turn,
    cx: &mut AsyncWindowContext,
) -> Result<Turn> {
    drop(turn);
    this.update_in(cx, |tabs, w, cx| tabs.permit(order, level, object, w, cx))??
        .await?;
    let turn = this.update(cx, |tabs, _| tabs.layout_queue.enter())?;
    turn.wait().await;
    Ok(turn)
}

/// Save every changed file in an editor pane, as Save in its question does.
async fn save(
    this: &WeakEntity<Tabs>,
    view: &Entity<Views>,
    cx: &mut AsyncWindowContext,
) -> Result<()> {
    let (tx, changes) = async_channel::bounded(1);
    let _watch = this.update(cx, |_, cx| {
        cx.observe(view, move |_, _, _| {
            let _ = tx.try_send(());
        })
    })?;
    let editors = [view.clone()];
    let pending = this.update(cx, |_, cx| view.read(cx).documents_to_confirm(&editors, cx))?;
    for document in pending {
        this.update_in(cx, |_, w, cx| {
            view.update(cx, |view, cx| {
                view.select_buffer(&document, cx);
                ensure!(
                    view.file().is_some_and(|file| lasting_folder(file, cx).is_none()),
                    "A new file in this pane has no name yet. Save it in the editor or use --discard."
                );
                view.save(w, cx);
                Ok(())
            })
        })??;
        let saved = async {
            loop {
                let (saving, dirty) = this.update(cx, |_, cx| {
                    let view = view.read(cx);
                    (
                        view.document_saving(&document),
                        view.document_protected(&document, cx),
                    )
                })?;
                if !saving {
                    if !dirty {
                        return Ok(());
                    }
                    let reason = this.update(cx, |_, cx: &mut Context<Tabs>| {
                        view.read(cx).document_error(&document).map(str::to_owned)
                    })?;
                    bail!(
                        "The file was not saved. {}",
                        reason.as_deref().unwrap_or("Finish editing it first.")
                    );
                }
                changes.recv().await?;
            }
        };
        saved.await?;
    }
    Ok(())
}

/// Only an idle shell or a finished program can end without --force. Returns how
/// to end it, because a program can still start after this.
async fn idle(
    this: &WeakEntity<Tabs>,
    pane: u64,
    own: Option<u32>,
    cx: &mut AsyncWindowContext,
) -> Result<End> {
    let check = this.update(cx, |tabs, cx: &mut Context<Tabs>| {
        let cx: &App = cx;
        let client = tabs.terminal_in(pane).ok_or_else(super::closed)?;
        client
            .read(cx)
            .view
            .check_idle()
            .map_err(anyhow::Error::msg)
    })??;
    let reply = future::or(
        async { check.recv().await.ok().and_then(Result::ok) },
        async {
            async_io::Timer::after(Duration::from_secs(5)).await;
            None
        },
    )
    .await;
    let reply = reply.ok_or_else(|| {
        anyhow!("Cannot tell whether a program runs in this pane. Use --force to end it anyway.")
    })?;
    if reply.exit.is_some() {
        return Ok(End::Explicit);
    }
    let target = reply.target.as_ref().map(|target| target.group);
    if reply.idle_shell || own.is_some() && target == own {
        return Ok(End::Idle { caller: own });
    }
    let program = reply
        .target
        .map_or("A program".into(), |target| target.program);
    bail!(
        "{program} is running in this pane. Use --keep to leave it running or --end --force to stop it."
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONE: How = How {
        keep: false,
        end: false,
        force: false,
        save: false,
        discard: false,
    };

    #[test]
    fn the_setting_decides_only_without_an_option() {
        use ClosePolicy::*;
        for policy in ClosePolicy::ALL {
            assert_eq!(How { keep: true, ..NONE }.ends(false, policy), Ok(false));
            assert_eq!(How { end: true, ..NONE }.ends(true, policy), Ok(true));
            assert_eq!(NONE.ends(true, policy), Ok(false));
        }
        assert_eq!(NONE.ends(false, Keep), Ok(false));
        assert_eq!(NONE.ends(false, End), Ok(true));
        assert!(NONE.ends(false, Ask).is_err());
    }

    #[test]
    fn contradictions_are_refused() {
        assert!(NONE.check().is_ok());
        for wrong in [
            How {
                keep: true,
                end: true,
                ..NONE
            },
            How {
                save: true,
                discard: true,
                ..NONE
            },
            How {
                keep: true,
                force: true,
                ..NONE
            },
        ] {
            assert!(wrong.check().is_err());
        }
    }
}
