//! What the hooks of Claude Code cannot report, from its transcript. The event
//! file only names a message by a check, and nothing in it tells of one that the
//! user took back.
use super::*;
use std::ops::Range;

/// Messages without an event. One can be read before its event, and commands of
/// Claude Code never have one.
const LOOSE: usize = 32;

/// The new rows of a transcript.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Told {
    pub session: String,
    /// What was read so far. Nobody knows what stands before it.
    pub read: Range<u64>,
    pub rows: Vec<Row>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Row {
    /// Its first byte in the file.
    pub start: u64,
    pub typed: Typed,
}

/// A message to Claude.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Typed {
    pub check: String,
    /// The turn that this message started. An older launcher records only that.
    pub turn: Option<String>,
    pub text: String,
    pub step: Step,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Step {
    Sent,
    Queued,
    /// Claude took it from the queue.
    Read,
    Withdrawn,
}

struct Written {
    start: u64,
    typed: Typed,
    prompt: Option<usize>,
}

/// A prompt without its row.
struct Waiting {
    name: Name,
    /// The size of the transcript when the hook ran. The row stands behind it.
    at: Option<u64>,
    prompt: usize,
}

#[derive(PartialEq)]
enum Name {
    Check(String),
    Turn(String),
}

impl Name {
    fn fits(&self, typed: &Typed) -> bool {
        match self {
            Self::Check(check) => *check == typed.check,
            Self::Turn(turn) => typed.turn.as_ref() == Some(turn),
        }
    }
}

#[derive(Default)]
pub(super) struct Script {
    /// The turn that an older launcher named last.
    turn: Option<String>,
    new: Told,
    read: Range<u64>,
    written: Vec<Written>,
    waiting: Vec<Waiting>,
    /// The size of the transcript and the number of prompts when a turn ended.
    over: Option<(u64, usize)>,
}

impl Script {
    /// The program shows another conversation. Its rows can be here already.
    pub fn leave(&mut self) {
        *self = Self {
            new: std::mem::take(&mut self.new),
            ..Self::default()
        };
    }

    /// The number of a message that the journal reports.
    pub fn submitted(&mut self, record: &Value, prompt: usize) {
        let name = if let Some(check) = record["check"].as_str() {
            Some(Name::Check(check.into()))
        } else {
            // A message that waits names the turn that runs, which belongs to the
            // one before it. Nobody knows that where a shortened file starts.
            let turn = record["turn"].as_str().map(str::to_owned);
            let last = std::mem::replace(&mut self.turn, turn.clone());
            let own = turn != last && (last.is_some() || prompt == 0);
            turn.filter(|_| own).map(Name::Turn)
        };
        if let Some(name) = name {
            self.waiting.push(Waiting {
                name,
                at: record["at"].as_u64(),
                prompt,
            });
        }
    }

    pub fn ended(&mut self, record: &Value, prompts: usize) {
        self.over = record["at"].as_u64().map(|at| (at, prompts));
    }

    pub fn forget(&mut self, prompt: usize) {
        self.written.retain(|row| row.prompt != Some(prompt));
        self.waiting.retain(|waits| waits.prompt != prompt);
    }

    /// Whether the user took this message back before Claude read it.
    pub fn unsent(&self, prompt: usize) -> bool {
        let withdrawn =
            |row: &Written| row.prompt == Some(prompt) && row.typed.step == Step::Withdrawn;
        self.written.iter().any(withdrawn)
            || (self.waiting.iter()).any(|waits| waits.prompt == prompt && self.missing(waits))
    }

    /// One taken back at once never gets a row. Whatever follows shows that.
    fn missing(&self, waits: &Waiting) -> bool {
        let Some(at) = waits.at.filter(|at| *at >= self.read.start) else {
            return false;
        };
        let passed = self
            .written
            .iter()
            .any(|row| row.prompt > Some(waits.prompt))
            || (self.over)
                .is_some_and(|(end, prompts)| waits.prompt < prompts && end <= self.read.end);
        // A row that no message has could still be this one.
        passed && !(self.written.iter()).any(|row| row.prompt.is_none() && row.start >= at)
    }

    fn add(&mut self, typed: Typed, start: u64) {
        let waits =
            |row: &&mut Written| row.typed.check == typed.check && row.typed.step == Step::Queued;
        let queued = self.written.iter_mut().find(waits);
        match (typed.step, queued) {
            (Step::Read | Step::Withdrawn, Some(row)) => row.typed.step = typed.step,
            (Step::Withdrawn, None) => {}
            _ => self.written.push(Written {
                start,
                typed,
                prompt: None,
            }),
        }
    }

    /// Give each row to the message whose hook ran last before it. The same text
    /// can wait twice. Then they go in order, one each.
    fn settle(&mut self) -> Vec<(usize, String)> {
        let mut found = Vec::new();
        for row in self.written.iter_mut().filter(|row| row.prompt.is_none()) {
            let fits = |waits: &Waiting| {
                waits.name.fits(&row.typed) && waits.at.is_none_or(|at| at <= row.start)
            };
            let last = (self.waiting.iter().filter(|w| fits(w)))
                .map(|w| w.at)
                .max();
            let first = (self.waiting.iter()).position(|w| fits(w) && Some(w.at) == last);
            if let Some(i) = first {
                let prompt = self.waiting.remove(i).prompt;
                row.prompt = Some(prompt);
                found.push((prompt, std::mem::take(&mut row.typed.text)));
            }
        }
        let loose = self.written.iter().filter(|row| row.prompt.is_none());
        let mut extra = loose.count().saturating_sub(LOOSE);
        self.written.retain(|row| {
            let drop = row.prompt.is_none() && extra > 0;
            extra -= usize::from(drop);
            !drop
        });
        found
    }
}

impl EventLog {
    /// Add rows of the transcript. It can show another conversation before the
    /// journal does, so they wait for their own.
    pub(crate) fn tell(&mut self, told: Told) {
        let new = &mut self.script.new;
        if new.session == told.session {
            new.read = told.read;
            new.rows.extend(told.rows);
        } else if !told.session.is_empty() {
            *new = told;
        }
        if self.session.as_ref() != Some(&new.session) {
            return;
        }
        self.script.read = new.read.clone();
        let rows = std::mem::take(&mut new.rows);
        // The event of an earlier row can be here now.
        self.settle();
        for row in rows {
            self.script.add(row.typed, row.start);
            self.settle();
        }
    }

    fn settle(&mut self) {
        for (prompt, written) in self.script.settle() {
            for entry in &mut self.entries {
                if let Entry::User(n, text) = entry
                    && *n == prompt
                {
                    *text = Some(written.clone());
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::transcript::Growing;
    use serde_json::json;

    fn typed(text: &str, source: &str) -> Value {
        json!({"type":"user","sessionId":"s","promptSource":source,
            "origin":{"kind":"human"},"message":{"content":text}})
    }

    fn queue(operation: &str, text: &str) -> Value {
        json!({"type":"queue-operation","operation":operation,"sessionId":"s","content":text})
    }

    fn event(name: &str, at: u64, fields: Value) -> Value {
        let mut row = json!({"event":name,"session_id":"s","at":at});
        row.as_object_mut()
            .unwrap()
            .extend(fields.as_object().unwrap().clone());
        row
    }

    fn submit(text: &str, at: u64) -> Value {
        event("submitted", at, json!({"check":notice::check("s", text)}))
    }

    fn stop(at: u64) -> Value {
        event("hook", at, json!({"name":"Stop"}))
    }

    /// Each section with its title, unless that only says who wrote it.
    fn shown(reader: &mut EventLog) -> Vec<String> {
        let doc = reader.render().unwrap();
        let text = |s: &Section| {
            let blocks = &doc.blocks[s.start..s.start + s.count];
            let lines: Vec<_> = blocks.iter().map(|b| b.text.as_str()).collect();
            lines.join("\n")
        };
        let lines = doc.sections.iter().map(|s| match &*s.title {
            "You" | "Assistant" => text(s),
            title if title == not_sent() => format!("Not sent: {}", text(s)),
            title => format!("{title}: {}", text(s)),
        });
        lines.collect()
    }

    fn chat(records: Vec<Value>, log: &mut Growing) -> EventLog {
        let mut reader = EventLog::default();
        reader.expect(Source::Claude);
        reader.consume(records).unwrap();
        tell(&mut reader, log);
        reader
    }

    fn tell(reader: &mut EventLog, log: &mut Growing) {
        let (details, told) = log.look();
        reader.describe(details);
        reader.tell(told);
    }

    #[test]
    fn a_message_gets_the_text_of_its_row() {
        let unknown = tr("Sent from terminal");
        let mut log = Growing::new("s");
        let mut rows = vec![submit("Explain \"a b\"", 0)];
        log.add(typed("Explain \"a b\"", "typed"));
        let at = log.add(typed("Explain \"ab\"", "typed"));
        rows.push(submit("Explain \"ab\"", at));
        // The same text can wait in the queue twice.
        let at = log.add(queue("enqueue", "two"));
        rows.push(submit("two", at));
        let at = log.add(queue("enqueue", "two"));
        rows.push(submit("two", at));
        // No hook named this command.
        let at = log.add(queue("enqueue", "pwd"));
        rows.push(submit("x", at + 1));
        let mut reader = chat(rows.clone(), &mut log);
        let texts = ["Explain \"a b\"", "Explain \"ab\"", "two", "two"];
        assert_eq!(shown(&mut reader)[..4], texts);
        assert_eq!(shown(&mut reader)[4], unknown);
        // This row is there before its event is read.
        let at = log.add(typed("three", "typed"));
        tell(&mut reader, &mut log);
        reader.consume(vec![submit("three", at)]).unwrap();
        reader.tell(Told::default());
        assert_eq!(shown(&mut reader)[5], "three");
        // A shortened event file keeps the last messages.
        reader
            .resume(&json!({"event":"checkpoint","prompts":3}))
            .unwrap();
        reader.consume(rows.split_off(3)).unwrap();
        let (details, told) = log.again();
        assert!(details.is_empty());
        reader.tell(told);
        assert_eq!(shown(&mut reader)[0], "two");
    }

    #[test]
    fn one_name_of_several_messages_gives_each_its_own_text() {
        let row = |start, text: &str| Row {
            start,
            typed: Typed {
                check: "c".into(),
                turn: None,
                text: text.into(),
                step: Step::Queued,
            },
        };
        let submit = || event("submitted", 0, json!({"check":"c"}));
        let mut reader = EventLog::default();
        reader.consume(vec![submit(), submit(), submit()]).unwrap();
        reader.tell(Told {
            session: "s".into(),
            read: 0..90,
            rows: vec![row(10, "one"), row(50, "two")],
        });
        assert_eq!(shown(&mut reader), ["one", "two", tr("Sent from terminal")]);
    }

    #[test]
    fn records_of_an_older_launcher_still_find_their_text() {
        let mut log = Growing::new("s");
        for (turn, text) in [("t1", "one"), ("t2", "three")] {
            let mut row = typed(text, "typed");
            row["promptId"] = turn.into();
            log.add(row);
        }
        let submit = |turn: &str| json!({"event":"submitted","session_id":"s","turn":turn});
        // The second one waited and names the turn of the first.
        let rows = vec![submit("t1"), submit("t1"), submit("t2"), submit("t3")];
        let unknown = tr("Sent from terminal");
        let now = ["one", unknown, "three", unknown];
        assert_eq!(shown(&mut chat(rows, &mut log)), now);
    }

    #[test]
    fn a_message_taken_back_is_not_shown_as_sent() {
        let mut log = Growing::new("s");
        let mut rows = vec![submit("go", 0)];
        let at = log.add(typed("go", "typed")) + 1;
        rows.push(submit("later", at));
        log.add(queue("enqueue", "later"));
        let mut reader = chat(rows.clone(), &mut log);
        assert_eq!(shown(&mut reader), ["go", "later"]);
        let at = log.add(queue("popAll", "later"));
        tell(&mut reader, &mut log);
        assert_eq!(shown(&mut reader), ["go", "Not sent: later"]);
        // This one was taken back before Claude wrote it down.
        rows.push(submit("quick", at + 1));
        rows.push(submit("later\nquick", at + 2));
        log.add(queue("enqueue", "later\nquick"));
        log.add(json!({"type":"attachment","sessionId":"s","attachment":{
            "type":"queued_command","prompt":"later\nquick"}}));
        reader.consume(rows[2..].to_vec()).unwrap();
        tell(&mut reader, &mut log);
        let unknown = format!("Not sent: {}", tr("Sent from terminal"));
        let now = ["go", "Not sent: later", &unknown, "later\nquick"];
        assert_eq!(shown(&mut reader), now);
        // The same in a window that opens now.
        log.open("s");
        assert_eq!(shown(&mut chat(rows.clone(), &mut log)), now);
        // Without another message the end of the turn tells.
        let at = log.add(typed("more", "typed"));
        let end = log.add(json!({"type":"user"}));
        rows.extend([submit("more", at), submit("gone", at + 1)]);
        log.open("s");
        let mut reader = chat(rows.clone(), &mut log);
        assert_eq!(shown(&mut reader)[5], tr("Sent from terminal"));
        reader.consume(vec![stop(end)]).unwrap();
        assert_eq!(shown(&mut reader)[5], unknown);
    }
}
