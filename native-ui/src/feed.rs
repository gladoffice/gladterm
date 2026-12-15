//! Only a tab with an explicit local binding can open a feed. The reader task
//! owns the watcher and the worker. Neither depends on PTY repaint cadence.
use crate::{
    Client, Foreground, Frame, Mode, Projection, Worker,
    worker::{Prompt, Reply, Request, Update, acp},
};
use anyhow::{Context as _, Result};
use gpui::{AppContext, Context, Window};
use std::path::{Path, PathBuf};

#[derive(Clone)]
pub struct Source {
    pub path: PathBuf,
    pub plugin: String,
    pub installed_adapter: bool,
    pub draft: bool,
}

pub(super) use crate::platform::log::Revision;

type Document = (
    Update,
    Option<Revision>,
    Option<crate::worker::PromptFilter>,
    Option<acp::Review>,
);

impl Prompt {
    // The grid may trim trailing blanks. Check their physical width via
    // the cursor, and never match a fragment of a soft-wrapped input line.
    pub fn matches(&self, target: &Foreground, frame: &Frame) -> bool {
        self.program == target.program && exact_prompt(&self.prompt, frame)
    }
}

pub(super) fn exact_prompt(prompt: &str, frame: &Frame) -> bool {
    let Some((x, row)) = frame.cursor else {
        return false;
    };
    if x != prompt.len()
        || x >= frame.cols
        || frame.wraps.binary_search(&row).is_ok()
        || (row > 0 && frame.wraps.binary_search(&(row - 1)).is_ok())
    {
        return false;
    }
    let Some(line) = frame.lines.get(row) else {
        return false;
    };
    let mut rest = prompt;
    for run in line.iter() {
        if run.0 != x - rest.len() || run.5 != run.1.len() {
            return false;
        }
        let Some(tail) = rest.strip_prefix(run.1.as_str()) else {
            return false;
        };
        rest = tail;
    }
    rest.trim_end_matches(' ').is_empty()
}

impl Client {
    pub(super) fn event_draft(&self) -> Option<bool> {
        if self.observe
            || self.view.watching()
            || !matches!(self.mode, Mode::Reader(Projection::Events { .. }))
        {
            return None;
        }
        Some(self.feed.as_ref()?.draft)
    }

    pub(super) fn toggle_event_draft(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(open) = self.event_draft() {
            self.feed.as_mut().unwrap().draft = !open;
            self.configure_draft(!open, window, cx);
            self.event_hint(cx);
        }
    }

    fn configure_draft(&mut self, open: bool, window: &mut Window, cx: &mut Context<Self>) {
        if let Mode::Reader(Projection::Events {
            composer, input, ..
        }) = &self.mode
        {
            self.reader.local_draft(
                open,
                composer.clone(),
                input.as_deref(),
                self.active.then_some(window),
                cx,
            );
        }
    }

    fn event_hint(&mut self, cx: &mut Context<Self>) {
        if self.in_chat() && self.chat.as_ref().unwrap().harness.is_acp() {
            return self.status(
                "ACP   ·   F6   Diagnostics   ·   Ctrl Shift E   Composer   ·   Ctrl R   History",
                cx,
            );
        }
        if self.in_chat() {
            self.status(
                "F6   Original terminal   ·   Ctrl Shift E   Composer   ·   Ctrl R   History",
                cx,
            );
            return;
        }
        let hint = match self.event_draft() {
            Some(true) => {
                "Local draft   ·   Ctrl Shift E to hide   ·   F6 for terminal input and permissions"
            }
            Some(false) => "Local event log   ·   Ctrl Shift E to draft   ·   F6 for permissions",
            None => "Local event log   ·   Read only   ·   F6 for Terminal",
        };
        self.status(hint, cx);
    }

    pub(super) fn follow_events(
        &mut self,
        target: Option<Foreground>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(source) = self.feed.clone() else {
            return self.pause(
                "Attach with --events FILE to read a local event log.",
                window,
                cx,
            );
        };
        let adapter = source.plugin.ends_with(".adapter.lua");
        let installed = source.installed_adapter;
        let rules = self.plugins.as_ref().unwrap().rules.clone();
        let (sender, receiver) = async_channel::bounded(1);
        let helper = target
            .as_ref()
            .filter(|t| t.acp_helper() && self.chat.as_ref().is_some_and(|c| c.harness.is_acp()))
            .map(|t| t.group);
        let work = cx.background_spawn(async move {
            if let Err(e) = source.follow(rules, helper, &sender).await {
                let _ = sender.send(Err(format!("{e:#}"))).await;
            }
        });
        let task = cx.spawn_in(window, async move |this, cx| {
            let _work = work;
            let mut initial = true;
            while let Ok(update) = receiver.recv().await {
                let result = this.update_in(cx, |this, window, cx| match update {
                    Ok((update, revision, hooks, approval)) => {
                        let Update { reply, lines, input: bindings, conversation, profile, live, .. } = update;
                        let Reply::Screen(mut doc) = reply else {
                            return this.pause("Return a screen for an events request.", window, cx);
                        };
                        let Mode::Reader(Projection::Events {
                            review,
                            filter,
                            composer,
                            input,
                            ..
                        }) = &mut this.mode
                        else {
                            return;
                        };
                        *review = if doc.readonly { None } else { revision };
                        if initial {
                            *filter = hooks;
                        }
                        if let Some(profile) = profile && let Some(chat) = &mut this.chat {
                            chat.harness = profile;
                            *composer = Some(chat.open());
                        }
                        if initial && adapter {
                            *composer = doc.composer.take();
                            if installed {
                                *input = bindings;
                            }
                        }
                        // Event data can describe a task, never an editor action.
                        for section in &mut doc.sections {
                            section.actions.clear();
                        }
                        if let Some(state) = conversation && this.in_chat() {
                            if state.permission && live.is_none() {
                                this.pause(
                                    "Permission requested. Click the terminal to review. Draft kept in this tab.",
                                    window, cx,
                                );
                                return;
                            }
                            let chat = this.chat.as_mut().unwrap();
                            chat.live = live;
                            chat.review = approval;
                            this.receive_chat(state, &mut doc, cx);
                        }
                        this.reader.document(doc.blocks, doc.sections, lines);
                        if initial && this.in_chat() {
                            this.reader.follow_chat();
                        }
                        if initial {
                            // Never move the editor under the user's caret on a live update.
                            if (adapter || this.in_chat()) && this.event_draft() == Some(true) {
                                this.configure_draft(true, window, cx);
                            }
                            this.event_hint(cx);
                            initial = false;
                        }
                        cx.notify();
                    }
                    Err(e) => this.pause(&e, window, cx),
                });
                if result.is_err() {
                    break;
                }
            }
        });
        let composer = self.chat.as_mut().map(|c| c.open());
        self.switch(
            Mode::Reader(Projection::Events {
                _task: task,
                target,
                review: None,
                filter: None,
                checking: None,
                composer,
                input: None,
            }),
            window,
            cx,
        );
        if self.event_draft() == Some(true) {
            self.configure_draft(true, window, cx);
        }
        self.status("Opening local event log…", cx);
    }
}

impl Source {
    async fn follow(
        self,
        rules: Vec<String>,
        helper: Option<u32>,
        sender: &async_channel::Sender<Result<Document, String>>,
    ) -> Result<()> {
        let mut tail = log::Tail::open(&self.path)?;
        let (worker, replies) = Worker::start(&self.plugin, rules)?;
        let mut initial = true;
        let mut approval: Option<acp::Review> = None;
        loop {
            let (records, revision) = tail.read()?;
            if initial || !records.is_empty() {
                worker
                    .enqueue(Request::Events { initial, records })
                    .map_err(anyhow::Error::msg)?;
                let mut update = replies.recv().await?.map_err(anyhow::Error::msg)?;
                if let Some(live) = &mut update.live
                    && live.review != approval.as_ref().map(|p| p.key)
                {
                    approval = None;
                    if let (Some(key), Some(pid)) = (live.review, helper) {
                        // Only the active helper can supply a review. Replaying a
                        // transcript must never recreate a past approval action.
                        match crate::wire::acp(&self.path, pid, &acp::Command::Inspect { key })
                            .await
                        {
                            Ok(acp::Reply::Review(p)) if p.key == key => approval = Some(p),
                            _ => live.issue = Some(
                                crate::i18n::tr(
                                    "Cannot verify this request. Reload with F5 or stop the turn.",
                                )
                                .into(),
                            ),
                        }
                    }
                }
                let filter = (initial && update.hooked).then(|| worker.prompt_filter());
                if sender
                    .send(Ok((update, revision, filter, approval.clone())))
                    .await
                    .is_err()
                {
                    return Ok(());
                }
                initial = false;
            }
            tail.changed().await?;
        }
    }
}

mod log {
    use super::*;
    use crate::platform::log::LogFile;
    use anyhow::ensure;

    pub struct Tail<'a> {
        file: LogFile<'a>,
        partial: Vec<u8>,
        line: usize,
    }

    impl<'a> Tail<'a> {
        pub fn open(path: &'a Path) -> Result<Self> {
            Ok(Self {
                file: LogFile::open(path)?,
                partial: vec![],
                line: 0,
            })
        }

        pub fn read(&mut self) -> Result<(Vec<serde_json::Value>, Option<Revision>)> {
            let start = self.partial.len();
            let revision = self.file.append_to(&mut self.partial)?;
            let mut rows = Vec::new();
            if let Some(last) = self.partial[start..].iter().rposition(|b| *b == b'\n') {
                let end = start + last;
                for line in self.partial[..end].split(|b| *b == b'\n') {
                    self.line += 1;
                    let row: serde_json::Value = serde_json::from_slice(line)
                        .with_context(|| format!("Check event log line {}", self.line))?;
                    ensure!(
                        row.is_object(),
                        "Use a JSON object at event log line {}.",
                        self.line
                    );
                    rows.push(row);
                }
                self.partial.drain(..=end);
            }
            Ok((rows, self.partial.is_empty().then_some(revision)))
        }

        pub async fn changed(&mut self) -> Result<()> {
            self.file.changed().await
        }
    }
}

/// Exercise the same parser, event reducer, filters and layout as F5. No PTY,
/// launcher, GPUI application or delivery target is created during a replay.
pub(crate) fn replay(adapter: &str, path: &Path) -> Result<()> {
    let (records, revision) = log::Tail::open(path)?.read()?;
    anyhow::ensure!(
        revision.is_some(),
        "End the last JSONL record with a newline."
    );
    let (worker, rx) = Worker::start(adapter, vec![])?;
    worker
        .enqueue(Request::Events {
            initial: true,
            records,
        })
        .map_err(anyhow::Error::msg)?;
    let update = rx.recv_blocking()?.map_err(anyhow::Error::msg)?;
    let state = update.conversation.context("Select a Chat adapter")?;
    let Reply::Screen(doc) = update.reply else {
        anyhow::bail!("Expected a Chat document.");
    };
    println!(
        "{}",
        serde_json::to_string_pretty(&serde_json::json!({
            "status": state.status, "prompts": state.prompts, "permission": state.permission,
            "idle": state.idle, "blocks": doc.blocks, "sections": doc.sections
        }))?
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{Foreground, Frame, Prompt, log::Tail};
    use crate::wire::Run;
    use std::{fs, io::Write, os::unix::fs::symlink};

    #[test]
    fn review_requires_the_whole_unwrapped_prompt_and_its_cursor() {
        let rule = Prompt {
            program: "bash".into(),
            prompt: "status$ ".into(),
        };
        let bash = Foreground {
            group: 7,
            program: "bash".into(),
        };
        let mut frame = Frame {
            seq: 1,
            cols: 20,
            rows: 2,
            offset: 0,
            history: 0,
            cursor: Some((8, 1)),
            modes: vec!["bracketed".into()],
            wraps: vec![],
            exit: None,
            lines: vec![
                vec![].into(),
                vec![
                    Run(0, "status".into(), 0, 0, 0, 6, [None; 2]),
                    Run(6, "$".into(), 0, 0, 1, 1, [None; 2]),
                ]
                .into(),
            ],
        };
        assert!(rule.matches(&bash, &frame));
        assert!(!rule.matches(
            &Foreground {
                group: 8,
                program: "sh".into()
            },
            &frame
        ));
        for col in [7, 9] {
            frame.cursor = Some((col, 1));
            assert!(!rule.matches(&bash, &frame));
        }
        frame.cursor = Some((8, 1));
        for row in [0, 1] {
            frame.wraps = vec![row];
            assert!(!rule.matches(&bash, &frame));
        }
        frame.wraps.clear();
        frame.lines[1] = vec![Run(0, "status$ yes".into(), 0, 0, 0, 11, [None; 2])].into();
        assert!(!rule.matches(&bash, &frame));
    }

    #[test]
    fn initial_read_then_only_new_complete_records() {
        let mut file = tempfile::NamedTempFile::new().unwrap();
        file.write_all(b"{\"a\":1}\n{\"b\":").unwrap();
        let path = file.path().to_owned();
        let mut tail = Tail::open(&path).unwrap();
        let (records, revision) = tail.read().unwrap();
        assert_eq!(records, [serde_json::json!({"a":1})]);
        assert!(revision.is_none());
        file.write_all(b"2}").unwrap();
        assert!(tail.read().unwrap().0.is_empty());
        file.write_all(b"\n[]\n").unwrap();
        assert!(tail.read().unwrap_err().to_string().contains("line 3"));
    }

    #[test]
    fn paste_requires_the_same_complete_event_log() {
        let mut file = tempfile::NamedTempFile::new().unwrap();
        file.write_all(b"{}\n").unwrap();
        let path = file.path().to_owned();
        let mut tail = Tail::open(&path).unwrap();
        let reviewed = tail.read().unwrap().1.unwrap();
        assert!(reviewed.matches(&path));
        file.write_all(b"{").unwrap();
        assert!(!reviewed.matches(&path));
        file.write_all(b"}\n").unwrap();
        let updated = tail.read().unwrap().1.unwrap();
        assert!(updated.matches(&path));
        fs::remove_file(&path).unwrap();
        assert!(!updated.matches(&path));
        fs::write(&path, b"{}\n{}\n").unwrap();
        assert!(!updated.matches(&path));
    }

    #[test]
    fn reject_oversized_and_indirect_sources() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("log");
        fs::File::create(&path)
            .unwrap()
            .set_len(1024 * 1024 + 1)
            .unwrap();
        assert!(
            Tail::open(&path)
                .unwrap()
                .read()
                .unwrap_err()
                .to_string()
                .contains("1 MiB")
        );
        let link = dir.path().join("link");
        symlink(&path, &link).unwrap();
        assert!(Tail::open(&link).is_err());
        assert!(Tail::open(dir.path()).is_err());
    }
}
