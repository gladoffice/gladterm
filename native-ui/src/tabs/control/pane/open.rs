//! Put a new terminal, a tool or an existing session beside a pane. The program
//! starts first, without a panel. The tab changes in one step afterwards.
use super::{
    Answer, Order, narrow,
    queue::Turn,
    size::{NEW, NEW_WATCH},
    split, when_free,
};
use crate::{
    tabs::{
        Access, LaunchOrigin, Quiet, Route, Tabs,
        docks::Item,
        layout::{NEW_TOOL, Tile},
        pane_drag::Source,
        surface::divisible,
    },
    views::{Follow, Kind},
    wire,
};
use anyhow::{Result, anyhow, ensure};
use gladterm_control::{
    Direction,
    commands::{
        Failure,
        pane::{Size, Tool, split_size, variables},
    },
    permission::Level,
};
use gpui::{App, Context, Window};

#[derive(Clone, Copy)]
pub(in crate::tabs::control) struct New {
    pub beside: u64,
    pub side: Direction,
    pub size: Option<Size>,
    /// Divide the whole tab of `beside`.
    pub whole: bool,
    pub focus: bool,
}

impl New {
    fn divide(self, tree: &mut Tile, key: u64) {
        let (axis, before) = split(self.side);
        if self.whole {
            tree.split_root(key, axis, before);
        } else {
            tree.split(self.beside, key, axis, before);
        }
    }
}

/// Stands for the new pane while its place is tried.
fn new_key(access: Option<Access>) -> u64 {
    match access {
        Some(Access::Watch) => NEW_WATCH,
        _ => NEW,
    }
}

pub(super) struct Program {
    pub directory: Option<String>,
    pub env: Vec<String>,
    pub agent: Option<String>,
    pub argv: Vec<String>,
}

impl Program {
    fn check(&self, tool: bool) -> Result<(), Failure> {
        variables(&self.env)?;
        if self.agent.is_some() && !(self.argv.is_empty() && self.env.is_empty()) {
            return Err(Failure::usage(
                "--agent starts its own program. Leave out --env and the program.",
            ));
        }
        if tool
            && !(self.argv.is_empty()
                && self.env.is_empty()
                && self.agent.is_none()
                && self.directory.is_none())
        {
            return Err(Failure::usage(
                "--tool opens no terminal. Leave out --directory, --env, --agent and the program.",
            ));
        }
        Ok(())
    }

    /// `env` sets the variables and then becomes the program.
    fn with_variables(self, shell: impl FnOnce() -> Vec<String>) -> Result<Vec<String>> {
        if self.env.is_empty() {
            return Ok(self.argv);
        }
        ensure!(
            !cfg!(windows),
            Failure::usage("--env does not work on Windows yet. Set the variable in the shell.")
        );
        let argv = if self.argv.is_empty() {
            shell()
        } else {
            self.argv
        };
        let program = argv
            .first()
            .ok_or_else(|| Failure::usage("--env needs a program here. Add -- and your shell."))?;
        ensure!(
            !program.contains('='),
            Failure::usage(
                "--env does not work with a program whose name contains an equals sign."
            )
        );
        Ok(std::iter::once("/usr/bin/env".to_owned())
            .chain(self.env)
            .chain(argv)
            .collect())
    }
}

impl Tabs {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn split_command(
        &mut self,
        new: New,
        program: Program,
        tool: Option<Tool>,
        mut turn: Turn,
        order: &Order,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Answer> {
        split_size(new.size)?;
        program.check(tool.is_some())?;
        let window = order.window;
        if let Some(tool) = tool {
            return Answer::later(
                cx.spawn_in(w, async move |this, cx| {
                    turn.wait().await;
                    when_free(&this, cx, |tabs, w, cx| {
                        let key = tabs.open_tool_beside(new, tool, w, cx)?;
                        tabs.placed(key, window, cx)
                    })
                    .await
                }),
                cx,
            );
        }
        // The level of a program after -- is already checked. An agent is a
        // program too, and a variable can make a shell run one.
        let runs = program.agent.is_some() || !program.env.is_empty();
        let permission = (runs && program.argv.is_empty())
            .then(|| self.permit(order, Level::Input, None, w, cx))
            .transpose()?;
        let launchers = self.launchers.clone();
        let quiet = Quiet {
            origin: Some(self.origin_beside(new.beside, order, cx)?),
            agent: program.agent.clone(),
            cwd: program.directory.clone(),
            argv: program.with_variables(|| {
                launchers.map_or_else(Vec::new, |bin| crate::desktop_shell::argv(&bin))
            })?,
            ..Default::default()
        };
        Answer::later(
            cx.spawn_in(w, async move |this, cx| {
                if let Some(permission) = permission {
                    // The user can take a minute to answer. Others go first.
                    drop(turn);
                    permission.await?;
                    turn = this.update(cx, |tabs, _| tabs.layout_queue.enter())?;
                }
                turn.wait().await;
                if new.focus {
                    when_free(&this, cx, |_, _, _| Ok(())).await?;
                }
                this.update_in(cx, |tabs, w, cx| {
                    tabs.open_beside(new, quiet, turn, window, w, cx)
                })??
                .await
            }),
            cx,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn attach_command(
        &mut self,
        new: New,
        session: u64,
        watch: bool,
        turn: Turn,
        order: &Order,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Answer> {
        split_size(new.size)?;
        let window = order.window;
        let access = if watch {
            Access::Watch
        } else {
            Access::Control
        };
        let mut origin = self.origin_beside(new.beside, order, cx)?;
        origin.instance.clone_from(&order.instance);
        let instance = order.instance.clone();
        let quiet = Quiet {
            origin: Some(origin),
            attach: Some((session, access)),
            ..Default::default()
        };
        Answer::later(
            cx.spawn_in(w, async move |this, cx| {
                turn.wait().await;
                if new.focus {
                    when_free(&this, cx, |_, _, _| Ok(())).await?;
                }
                this.update_in(cx, |tabs, w, cx| {
                    tabs.check_attach(instance.as_deref(), session, cx)?;
                    tabs.open_beside(new, quiet, turn, window, w, cx)
                })??
                .await
            }),
            cx,
        )
    }

    /// The division of the tab with the new pane, or why there is no room.
    pub(in crate::tabs::control) fn divide_for(
        &self,
        new: New,
        key: u64,
        w: &Window,
        cx: &App,
    ) -> Result<(usize, Tile)> {
        let index = self.tab_with(new.beside).ok_or_else(super::closed)?;
        let (axis, _) = split(new.side);
        if new.whole {
            ensure!(
                divisible(self.geometry.center, axis),
                "The tab is too small to divide. Enlarge the window."
            );
        } else {
            ensure!(self.room_for_split(new.beside, axis, w), narrow());
        }
        let mut tree = self.groups[index].tree.clone();
        new.divide(&mut tree, key);
        if let Some(size) = new.size {
            let text = self.text(key, cx);
            self.fit(&mut tree, key, (axis, size), None, text, cx)?;
        }
        if new.whole {
            // All panes of the tab give up some of their space.
            let before = self.divide(&self.groups[index].tree).0;
            let after = self.divide(&tree).0;
            let squeezed = after.iter().any(|(pane, now)| {
                let old = before.iter().find(|(other, _)| other == pane);
                let now = now.length(axis);
                now < axis.minimum() && old.is_some_and(|(_, old)| now < old.length(axis))
            });
            ensure!(
                !squeezed,
                "The other panes of the tab would become too small. Enlarge the window."
            );
        }
        Ok((index, tree))
    }

    /// The terminal beside the new pane, or beside a tool what the request would
    /// use for a tab. Never another host without the user.
    fn origin_beside(&self, pane: u64, order: &Order, cx: &App) -> Result<LaunchOrigin> {
        let origin = self
            .origin_of(pane, cx)
            .unwrap_or_else(|| order.launch.clone());
        if origin.route.host().is_some() {
            return Err(
                Failure::denied("This pane belongs to another host. Use gladterm there.").into(),
            );
        }
        Ok(origin)
    }

    fn open_beside(
        &mut self,
        new: New,
        quiet: Quiet,
        turn: Turn,
        window: u64,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<gpui::Task<Result<super::Placed>>> {
        // Refuse before a program starts.
        let key = new_key(quiet.attach.map(|(_, access)| access));
        let (_, tree) = self.divide_for(new, key, w, cx)?;
        let started = quiet.attach.is_none();
        let quiet = Quiet {
            dims: self.cells(&tree, key, cx),
            ..quiet
        };
        let start = self.start_quietly(quiet, w, cx);
        let work = cx.spawn_in(w, async move |this, cx| {
            let _turn = turn;
            let (route, session) = start.await?;
            this.update_in(cx, |tabs, w, cx| {
                tabs.insert_beside(new, route, session, started, w, cx)
                    .and_then(|key| tabs.placed(key, window, cx))
            })?
        });
        // Without a caller, still show what has started.
        Ok(Self::settle(work, cx))
    }

    pub(in crate::tabs::control) fn insert_beside(
        &mut self,
        new: New,
        route: Route,
        session: wire::Session,
        started: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<u64> {
        // The pane can close or shrink while the program starts.
        let tried = new_key(Some(session.access));
        let (index, mut tree) = match self.divide_for(new, tried, w, cx) {
            Ok(divided) => divided,
            Err(e) if started => {
                let (view, _, updates) = session.start(cx.background_executor());
                let end = view.end(wire::End::Running);
                cx.spawn(async move |_, _| {
                    let _ = end.await;
                    drop((view, updates));
                })
                .detach();
                return Err(anyhow!("{e} The new program was stopped."));
            }
            Err(e) => return Err(e),
        };
        if !started {
            self.check_attach(Some(&session.instance), session.id, cx)?;
        }
        let before = self.before(w, cx);
        let key = self.insert_quietly(route, session, w, cx);
        // The division that was tried above, now with the real pane.
        tree.swap(tried, key);
        self.groups[index].tree = tree;
        // A dialog can have opened since. Leave the keyboard there.
        let focus = new.focus && self.free(w, cx).is_ok();
        self.restore(before, key, focus, w, cx);
        Ok(key)
    }

    fn open_tool_beside(
        &mut self,
        new: New,
        tool: Tool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<u64> {
        let (index, mut tree) = self.divide_for(new, NEW_TOOL, w, cx)?;
        let item = match tool {
            Tool::Files => Item::Builtin(Kind::Files, 0),
            Tool::Editor => Item::Builtin(Kind::Editor, 0),
            Tool::Git => Item::Builtin(Kind::Git, 0),
            Tool::Sessions => Item::Sessions(0),
        }
        .fresh();
        if tool == Tool::Files {
            // Show the folder of the terminal beside it, as Files does.
            self.docks.initial_folder = match self.terminal_in(new.beside) {
                // An explicit socket can be forwarded, so its folders are unknown.
                Some(client)
                    if self.launchers.is_some() && client.read(cx).route.host().is_none() =>
                {
                    Some(Follow::session(&client.read(cx).view))
                }
                _ => self.files_folder(cx),
            };
        }
        let before = self.before(w, cx);
        let key = self
            .relocate(
                Source::Pinned(item),
                Some(new.beside),
                Some(split(new.side)),
                cx,
            )
            .ok_or_else(super::closed)?;
        // The division that was tried above, now with the real pane.
        tree.swap(NEW_TOOL, key);
        self.groups[index].tree = tree;
        self.restore(before, key, new.focus, w, cx);
        Ok(key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn program(env: &[&str], argv: &[&str]) -> Program {
        let list = |items: &[&str]| items.iter().map(ToString::to_string).collect();
        Program {
            directory: None,
            env: list(env),
            agent: None,
            argv: list(argv),
        }
    }

    #[cfg(unix)]
    #[test]
    fn variables_reach_a_program_or_the_shell_literally() {
        let shell = || vec!["sh".to_owned()];
        let argv = |env: &[&str], argv: &[&str]| program(env, argv).with_variables(shell).unwrap();
        assert_eq!(argv(&[], &["make", "-j"]), ["make", "-j"]);
        assert!(argv(&[], &[]).is_empty());
        assert_eq!(
            argv(&["A=1 2"], &["make", "-j"]),
            ["/usr/bin/env", "A=1 2", "make", "-j"]
        );
        assert_eq!(argv(&["A=1"], &[]), ["/usr/bin/env", "A=1", "sh"]);
        assert!(program(&["A=1"], &[]).with_variables(Vec::new).is_err());
        assert!(program(&["A=1"], &["B=2"]).with_variables(shell).is_err());
    }

    #[test]
    fn a_tool_or_an_agent_takes_no_program() {
        assert!(program(&["A=1"], &["make"]).check(false).is_ok());
        assert!(program(&[], &["make"]).check(true).is_err());
        assert!(program(&[], &[]).check(true).is_ok());
        let agent = Program {
            agent: Some("claude".into()),
            ..program(&["A=1"], &[])
        };
        assert!(agent.check(false).is_err());
    }
}
