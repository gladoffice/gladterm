//! What the hooks of Claude Code cannot report, from its transcript. The event
//! file only names a message by a check, and nothing in it tells of one that the
//! user took back. Commands of Claude Code and calls that it refuses run no hook.
use super::*;
use std::{
    collections::{BTreeMap, HashMap},
    ops::Range,
};

/// Messages without an event. One can be read before its event, and commands of
/// Claude Code never have one.
const LOOSE: usize = 32;
/// Messages that no hook counted have numbers from here on, by their place in the
/// transcript. Nothing that a tab sent has such a number.
const UNCOUNTED: usize = usize::MAX / 2;

/// The new rows of a transcript.
#[derive(Debug, Default)]
pub(crate) struct Told {
    pub session: String,
    /// What was read so far. Nobody knows what stands before it.
    pub read: Range<u64>,
    pub rows: Vec<Row>,
}

#[derive(Debug, Default)]
pub(crate) struct Row {
    /// Its bytes in the file.
    pub place: Range<u64>,
    pub time: Option<jiff::Timestamp>,
    pub typed: Option<Typed>,
    /// What Chat shows for this row without an event file.
    pub shown: Vec<(Event, calls::Detail)>,
    /// No hook ran for this message of the user.
    pub unreported: bool,
    /// Where the first message ends that this one took back with `/rewind`.
    pub back: Option<u64>,
}

impl Row {
    /// The pictures of a message that a hook reports.
    fn pictures(&mut self) -> Vec<Picture> {
        let message = |(event, _): &&mut (Event, _)| matches!(event, Event::Submitted { .. });
        let shown = self.shown.iter_mut().find(message);
        shown.map_or_else(Vec::new, |(_, detail)| std::mem::take(&mut detail.pictures))
    }
}

/// The messages of a conversation. Each row names the one before it, so one that
/// follows an earlier row shows that the user went back. Nothing tells this before
/// the next message, or if the user went back to the very start.
#[derive(Clone, Default)]
pub(crate) struct Chain {
    ends: HashMap<u64, u64>,
    messages: Vec<u64>,
}

impl Chain {
    /// Add a row and return the ends of the messages that it took back.
    pub fn add(&mut self, row: &Value, end: u64, message: bool) -> Vec<u64> {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let key = |id: &str| {
            let mut hasher = DefaultHasher::new();
            id.hash(&mut hasher);
            hasher.finish()
        };
        let Some(id) = row["uuid"].as_str().filter(|_| row["isSidechain"] != true) else {
            return Vec::new();
        };
        self.ends.insert(key(id), end);
        if !message {
            return Vec::new();
        }
        // After a failed read the same rows come again.
        let known = self.messages.partition_point(|message| *message < end);
        self.messages.truncate(known);
        let before = row["parentUuid"].as_str().map(key);
        let before = before.and_then(|id| self.ends.get(&id));
        let kept = before.map_or(self.messages.len(), |before| {
            self.messages.partition_point(|message| message <= before)
        });
        let gone = self.messages.split_off(kept);
        self.messages.push(end);
        gone
    }
}

/// A message to Claude.
#[derive(Debug)]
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
    place: Range<u64>,
    /// Where Claude took it from the queue.
    read: Option<u64>,
    typed: Typed,
    /// Until the message is known.
    pictures: Vec<Picture>,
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
    /// The size of the transcript when an entry came, by its absolute number. The
    /// rows that it has in the transcript tell more.
    places: BTreeMap<usize, u64>,
    /// Entries below this number have their place.
    placed: usize,
    /// What stands before this is older than the entries.
    floor: Option<u64>,
    /// The history of a conversation that Claude continued ends here.
    past: Option<u64>,
    /// What stands before this went away again.
    trimmed: Option<u64>,
    /// Calls that no hook reported, with their names and places.
    unheard: HashMap<String, (String, u64)>,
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

    /// The conversation was this long when it came on screen. Claude shows it again
    /// after `/resume` and `/branch`.
    pub fn ready(&mut self, record: &Value) {
        if self.floor.is_none() {
            self.floor = record["at"].as_u64();
            let again = matches!(record["source"].as_str(), Some("resume" | "fork"));
            self.past = self.floor.filter(|_| again);
        }
    }

    /// The first entries go away.
    pub fn discard(&mut self, first_entry: usize) {
        let kept = self.places.split_off(&first_entry);
        let gone = std::mem::replace(&mut self.places, kept);
        self.trimmed = self.trimmed.max(gone.into_values().max());
        self.floor = self.floor.max(self.trimmed);
    }

    /// The entry with this number goes away.
    pub fn remove(&mut self, number: usize) {
        let later = self.places.split_off(&number);
        let later = later.into_iter().filter(|(n, _)| *n > number);
        self.places.extend(later.map(|(n, at)| (n - 1, at)));
        self.placed -= usize::from(number < self.placed);
    }

    /// Another entry gets this number.
    pub fn insert(&mut self, number: usize) {
        let later = self.places.split_off(&number);
        if let Some(&at) = later.get(&number) {
            self.places.insert(number, at);
        }
        self.places
            .extend(later.into_iter().map(|(n, at)| (n + 1, at)));
        self.placed += usize::from(number < self.placed);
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
        passed && !(self.written.iter()).any(|row| row.prompt.is_none() && row.place.start >= at)
    }

    fn add(&mut self, typed: Typed, pictures: Vec<Picture>, place: Range<u64>) {
        let waits =
            |row: &&mut Written| row.typed.check == typed.check && row.typed.step == Step::Queued;
        let queued = self.written.iter_mut().find(waits);
        match (typed.step, queued) {
            (Step::Read | Step::Withdrawn, Some(row)) => {
                row.typed.step = typed.step;
                row.read = (typed.step == Step::Read).then_some(place.end);
                row.pictures = pictures;
            }
            (Step::Withdrawn, None) => {}
            _ => self.written.push(Written {
                place,
                read: None,
                typed,
                pictures,
                prompt: None,
            }),
        }
    }

    /// A command without a hook is no message, also if it waited in the queue.
    fn ran(&mut self, text: &str) {
        let shell = text.strip_prefix("! ");
        let waited = self.written.iter().position(|row| {
            row.prompt.is_none()
                && row.typed.step == Step::Queued
                && [Some(text), shell].contains(&Some(&row.typed.text))
        });
        if let Some(i) = waited {
            self.written.remove(i);
        }
    }

    /// Give each row to the message whose hook ran last before it. The same text
    /// can wait twice. Then they go in order, one each.
    fn settle(&mut self) -> Vec<(usize, u64, String)> {
        let mut found = Vec::new();
        for row in self.written.iter_mut().filter(|row| row.prompt.is_none()) {
            let fits = |waits: &Waiting| {
                waits.name.fits(&row.typed) && waits.at.is_none_or(|at| at <= row.place.start)
            };
            let last = (self.waiting.iter().filter(|w| fits(w)))
                .map(|w| w.at)
                .max();
            let first = (self.waiting.iter()).position(|w| fits(w) && Some(w.at) == last);
            if let Some(i) = first {
                let prompt = self.waiting.remove(i).prompt;
                row.prompt = Some(prompt);
                let text = std::mem::take(&mut row.typed.text);
                found.push((prompt, row.place.end, text));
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
        self.find_calls(&rows);
        for mut row in rows {
            let past = self.script.past >= Some(row.place.end);
            if let Some(typed) = row.typed.take().filter(|_| !past) {
                if row.unreported {
                    self.script.ran(&typed.text);
                } else {
                    let pictures = row.pictures();
                    self.script.add(typed, pictures, row.place.clone());
                }
            }
            self.settle();
            if let Some(from) = row.back {
                self.go_back(from, row.place.end);
            }
            self.show(row, past);
            self.trim();
        }
    }

    /// The hook of a call can run before Claude writes down the calls before it.
    fn find_calls(&mut self, rows: &[Row]) {
        for row in rows {
            for (event, _) in &row.shown {
                if let Event::Tool { id, phase, .. } = event
                    && phase == "PreToolUse"
                    && let Some(i) = self.entries.iter().position(|entry| entry.is_call(id))
                {
                    let number = self.first_entry + i;
                    self.script.places.insert(number, row.place.end);
                }
            }
        }
    }

    fn settle(&mut self) {
        for (prompt, end, written) in self.script.settle() {
            let number = |e: &Entry| matches!(e, Entry::User(n, _) if *n == prompt);
            let Some(i) = self.entries.iter().position(number) else {
                continue;
            };
            self.entries[i] = Entry::User(prompt, Some(written));
            // Claude can write the message later than the next hook runs.
            let i = self.first_entry + i;
            self.script.places.insert(i, end);
            for (_, place) in self.script.places.range_mut(i..) {
                *place = end.max(*place);
            }
        }
        for row in &mut self.script.written {
            let Some(prompt) = row.prompt.filter(|_| !row.pictures.is_empty()) else {
                continue;
            };
            let pictures = std::mem::take(&mut row.pictures);
            let shown = |e: &Entry| matches!(e, Entry::User(n, _) if *n == prompt);
            if self.entries.iter().any(shown) {
                self.pictures
                    .insert(format!("user-{prompt}"), pictures.into());
            }
        }
    }

    /// Remove what came after the user sent a message that is gone now. The one
    /// that shows this ends at `end`.
    fn go_back(&mut self, from: u64, end: u64) {
        let row = |n: usize| self.script.written.iter().find(|row| row.prompt == Some(n));
        let gone = |i: usize, entry: &Entry, last: bool| {
            let place = self.script.places.get(&(self.first_entry + i));
            let place = match entry {
                Entry::User(n, _) if *n < UNCOUNTED => {
                    let row = row(*n).filter(|row| row.place.end != end);
                    row.map(|row| row.read.unwrap_or(row.place.end))
                }
                _ => place.copied(),
            };
            match place {
                Some(place) => (from..end).contains(&place),
                // A progress update has no place. It goes with what it follows.
                None => last && !matches!(entry, Entry::User(..)),
            }
        };
        let all = self.entries.iter().enumerate();
        let gone: Vec<_> = all
            .scan(false, |last, (i, entry)| {
                *last = gone(i, entry, *last);
                Some(*last)
            })
            .collect();
        // The reply to the new message can be here already.
        let new = self.entries.iter().position(|entry| {
            matches!(entry, Entry::User(n, _) if row(*n).is_some_and(|row| row.place.end == end))
        });
        for i in (0..new.unwrap_or(gone.len())).rev() {
            if gone[i] {
                self.remove(i);
            }
        }
    }

    /// Entries that came with an event stand where the transcript ended then.
    pub(super) fn note_places(&mut self, at: Option<u64>) {
        let end = self.end();
        let script = &mut self.script;
        if let Some(at) = at {
            let new = script.placed.max(self.first_entry)..end;
            script.places.extend(new.map(|i| (i, at)));
        }
        script.placed = end;
    }

    /// Add what no hook reported, or all of the history.
    fn show(&mut self, row: Row, past: bool) {
        let end = row.place.end;
        for (event, detail) in row.shown {
            match event {
                Event::Tool { id, name, phase } => {
                    let known = self.entries.iter().position(|entry| entry.is_call(&id));
                    if past {
                        if known.is_some() {
                            self.tool(&id, None, Some(&phase));
                        } else if !name.is_empty() {
                            self.place(Entry::Tool { id, name, phase }, end, row.time);
                        }
                        continue;
                    }
                    if known.is_some() {
                        continue;
                    }
                    if !name.is_empty() {
                        if self.script.unheard.len() > MAX_ENTRIES {
                            self.script.unheard.clear();
                        }
                        self.script.unheard.insert(id, (name, end));
                    } else if detail.refused
                        && let Some((name, end)) = self.script.unheard.remove(&id)
                    {
                        let phase = "PostToolUseFailure".into();
                        self.place(Entry::Tool { id, name, phase }, end, row.time);
                    }
                }
                Event::Submitted { text } if past || row.unreported => {
                    let number = UNCOUNTED + end as usize;
                    if !detail.pictures.is_empty() {
                        let pictures = detail.pictures.into();
                        self.pictures.insert(format!("user-{number}"), pictures);
                    }
                    self.place(Entry::User(number, text), end, row.time);
                }
                Event::Message { id, text }
                    if past
                        || [notice::OUTPUT, notice::EVENT]
                            .iter()
                            .any(|kind| id.starts_with(kind)) =>
                {
                    let entry = self.new_message(id, &text, None);
                    self.place(entry, end, row.time);
                }
                _ => {}
            }
        }
    }

    /// Put an entry before the first one that came later.
    fn place(&mut self, entry: Entry, end: u64, time: Option<jiff::Timestamp>) {
        let script = &self.script;
        let older = if script.past >= Some(end) {
            script.trimmed >= Some(end)
        } else {
            let first = script.places.values().min().copied();
            script.floor.or(first).is_none_or(|floor| end <= floor)
        };
        if older {
            return;
        }
        let later = self.script.places.iter().find(|(_, place)| **place >= end);
        let number = later.map_or(self.end(), |(number, _)| *number);
        self.insert(number - self.first_entry, entry);
        self.script.places.insert(number, end);
        self.script.placed = self.script.placed.max(number + 1);
        if let Some(time) = time {
            self.times.insert(number, time);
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
            place: start..start + 9,
            typed: Some(Typed {
                check: "c".into(),
                turn: None,
                text: text.into(),
                step: Step::Queued,
            }),
            ..Row::default()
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
    fn output(text: &str) -> Value {
        let text = format!("<local-command-stdout>{text}</local-command-stdout>");
        json!({"type":"system","subtype":"local_command","sessionId":"s","content":text})
    }

    #[test]
    fn commands_and_refused_calls_stand_where_they_ran() {
        let mut log = Growing::new("s");
        let call = |id: &str, name: &str| {
            json!({"type":"assistant","message":{"content":[
                {"type":"tool_use","id":id,"name":name,"input":{"description":"Build"}}]}})
        };
        let result = |id: &str, text: &str, failed: bool| {
            json!({"type":"user","message":{"content":[{"type":"tool_result",
                "tool_use_id":id,"is_error":failed,"content":text}]}})
        };
        let refused = "<tool_use_error>Error: No such tool available: Nope</tool_use_error>";
        let tool = |id: &str, phase: &str, at: u64| {
            event("tool", at, json!({"phase":phase,"name":"Bash","id":id}))
        };
        let message = |id: &str, at: u64| {
            let text = format!("Reply {id}");
            event(
                "message",
                at,
                json!({"message_id":id,"index":0,"delta":text,"final":true}),
            )
        };
        // This came before Claude started here.
        log.add(output("old"));
        let mut rows = Vec::new();
        let at = log.add(typed("one", "typed"));
        rows.extend([event("ready", at, json!({})), submit("one", at)]);
        // The hook of a call can run before Claude writes the calls down.
        rows.push(tool("b", "PreToolUse", at));
        log.add(call("a", "Nope"));
        log.add(result("a", refused, true));
        log.add(call("b", "Bash"));
        let at = log.add(result("b", "ok", false));
        rows.push(tool("b", "PostToolUse", at));
        let at = log.add(json!({"type":"user"}));
        rows.extend([message("1", at), stop(at)]);
        log.add(json!({"type":"user","message":{"content":"<bash-input>ls</bash-input>"}}));
        let out = "<bash-stdout>a\nb</bash-stdout><bash-stderr></bash-stderr>";
        log.add(json!({"type":"user","message":{"content":out}}));
        let at = log.add(json!({"type":"user"}));
        rows.extend([message("2", at), stop(at)]);
        log.add(json!({"type":"system","subtype":"local_command",
            "content":"<command-name>/model</command-name><command-args>opus</command-args>"}));
        let long = "x\n".repeat(900);
        log.add(output(&long));

        let mut reader = chat(rows.clone(), &mut log);
        let chat_lines = shown(&mut reader);
        let (last, before) = chat_lines.split_last().unwrap();
        assert_eq!(before[0], "one");
        let failed = "Nope · Build · Failed · Error: No such tool available: Nope\nBash · Build";
        assert!(before[1].ends_with(failed), "{before:?}");
        assert_eq!(
            before[2..],
            [
                "Reply 1",
                "! ls",
                &format!("{}: a\nb", tr("Command output")),
                "Reply 2",
                "/model opus"
            ]
        );
        assert!(last.ends_with(" …") && last.len() < 200, "{last}");
        assert_eq!(reader.conversation.prompts, 1);

        // One that comes while nothing else happens, and then another message.
        log.add(output("Set model to **x**"));
        tell(&mut reader, &mut log);
        let at = log.add(typed("two", "typed"));
        rows.push(submit("two", at));
        reader.consume(vec![submit("two", at)]).unwrap();
        tell(&mut reader, &mut log);
        let now = shown(&mut reader);
        assert_eq!(
            now[now.len() - 2..],
            ["Set model to **x**: Set model to **x**", "two"]
        );
        // The same after the event file became shorter, and in another window.
        reader
            .resume(&json!({"event":"checkpoint","prompts":0}))
            .unwrap();
        reader.consume(rows[1..].to_vec()).unwrap();
        reader.tell(log.again().1);
        assert_eq!(shown(&mut reader), now);
        log.open("s");
        assert_eq!(shown(&mut chat(rows, &mut log)), now);
    }
    #[test]
    fn a_shell_command_does_not_make_a_message_taken_back_look_sent() {
        let printed = "<bash-stdout>/tmp</bash-stdout><bash-stderr></bash-stderr>";
        let silent = "<bash-stdout></bash-stdout><bash-stderr></bash-stderr>";
        let input = "<bash-input>pwd</bash-input>";
        let user = |text: &str| json!({"type":"user","sessionId":"s","message":{"content":text}});
        for (queued, out) in [(false, printed), (true, printed), (false, silent)] {
            let mut log = Growing::new("s");
            let mut rows = vec![submit("go", 0)];
            let at = log.add(typed("go", "typed")) + 1;
            rows.push(submit("gone", at));
            if queued {
                log.add(queue("enqueue", "pwd"));
            }
            let end = log.add(json!({"type":"user"}));
            rows.push(stop(end));
            log.add(user(input));
            log.add(user(out));
            let now = shown(&mut chat(rows, &mut log));
            let unknown = format!("Not sent: {}", tr("Sent from terminal"));
            let all = ["go", &unknown, "! pwd", "/tmp: /tmp"];
            let count = if out == printed { 4 } else { 3 };
            assert_eq!(now, all[..count], "{queued} {out}");
        }
    }

    #[test]
    fn progress_goes_away_with_its_turn() {
        let mut log = Growing::new("s");
        let linked = |mut row: Value, id: &str, after: &str| {
            row["uuid"] = id.into();
            row["parentUuid"] = after.into();
            row
        };
        let progress = |text: &str| {
            let id = format!("{}{text}", summary::ID);
            json!({"event":"message","session_id":"s","message_id":id,
                "index":0,"delta":text,"final":true})
        };
        let mut rows = vec![submit("one", 0), progress("Reading")];
        log.add(linked(typed("one", "typed"), "1", ""));
        let at = log.add(linked(json!({"type":"system"}), "2", "1"));
        rows.extend([stop(at), submit("two", at), progress("Building")]);
        log.add(linked(typed("two", "typed"), "3", "2"));
        let at = log.add(linked(json!({"type":"system"}), "4", "3"));
        rows.extend([stop(at), submit("three", at), progress("Testing")]);
        log.add(linked(typed("three", "typed"), "5", "2"));
        let now = shown(&mut chat(rows, &mut log)).join("\n");
        assert!(!now.contains("two") && !now.contains("Building"), "{now}");
        assert!(now.contains("Reading") && now.contains("Testing"), "{now}");
    }

    #[test]
    fn a_picture_without_text_reaches_its_message() {
        let image = json!({"type":"image","source":{"data":"AA=="}});
        let waiting = json!({"type":"attachment","uuid":"a","sessionId":"s","attachment":{
            "type":"queued_command","commandMode":"prompt","humanTurn":true,
            "origin":{"kind":"human"},"imagePasteIds":[9],"prompt":[image.clone()]}});
        let mut sent = typed("", "typed");
        sent["message"]["content"] = json!([image]);
        sent["imagePasteIds"] = json!([9]);
        for row in [waiting, sent] {
            let mut log = Growing::new("s");
            log.add(row);
            let mut reader = chat(vec![submit("[Image #9]", 0)], &mut log);
            assert_eq!(shown(&mut reader), ["[Image #9]"]);
            assert_eq!(reader.shown["user-0"].len(), 1);
        }
    }

    #[test]
    fn a_picture_can_come_before_the_event_of_its_message() {
        let mut log = Growing::new("s");
        let mut rows = vec![submit("one", 0)];
        log.add(typed("one", "typed"));
        let mut reader = chat(rows.clone(), &mut log);
        let mut row = typed("", "typed");
        row["message"]["content"] = json!([{"type":"text","text":"[Image #1] look"},
            {"type":"image","source":{"data":"AA=="}}]);
        row["imagePasteIds"] = json!([1]);
        let at = log.add(row);
        tell(&mut reader, &mut log);
        rows.push(submit("[Image #1] look", at));
        reader.consume(rows.split_off(1)).unwrap();
        reader.tell(Told::default());
        assert_eq!(shown(&mut reader), ["one", "[Image #1] look"]);
        assert_eq!(reader.shown["user-1"].len(), 1);
    }

    #[test]
    fn a_typed_message_has_its_pictures() {
        let mut log = Growing::new("s");
        let mut row = typed("[Image #1] look", "typed");
        row["message"]["content"] = json!([{"type":"text","text":"[Image #1] look"},
            {"type":"image","source":{"data":"AA=="}}]);
        row["imagePasteIds"] = json!([1]);
        log.add(row);
        let mut reader = chat(vec![submit("[Image #1] look", 0)], &mut log);
        assert_eq!(shown(&mut reader), ["[Image #1] look"]);
        assert_eq!(reader.shown.values().map(|p| p.len()).sum::<usize>(), 1);
    }

    #[test]
    fn a_continued_conversation_shows_its_history() {
        let mut log = Growing::new("s");
        log.add(typed("earlier", "typed"));
        log.add(json!({"type":"assistant","uuid":"r","message":{"content":[
            {"type":"text","text":"Reply"}]}}));
        log.add(json!({"type":"assistant","message":{"content":[
            {"type":"tool_use","id":"a","name":"Bash","input":{"description":"Build"}}]}}));
        log.add(json!({"type":"user","message":{"content":[
            {"type":"tool_result","tool_use_id":"a","content":"ok"}]}}));
        log.add(output("printed"));
        let at = log.add(json!({"type":"mode"})) + 1;
        let mut start = event("ready", at, json!({"source":"resume"}));
        log.add(typed("now", "typed"));
        let printed = "printed: printed";
        let first = ["earlier", "Reply", "Bash · Build: Bash · Build", printed];

        // Claude started with it.
        let rows = vec![start.clone(), submit("now", at)];
        let mut reader = chat(rows, &mut log);
        assert_eq!(shown(&mut reader)[..4], first);
        assert_eq!(shown(&mut reader)[4..], ["now"]);
        assert_eq!(reader.conversation.prompts, 1);

        // Claude came from another one, whose file it still names for a moment.
        let mut other = Growing::new("other");
        other.add(json!({"type":"user","sessionId":"other","message":{"content":"before"}}));
        let mut before = submit("before", 0);
        before["session_id"] = "other".into();
        let mut reader = chat(vec![before], &mut other);
        reader.consume(vec![start.clone()]).unwrap();
        tell(&mut reader, &mut other);
        log.open("s");
        tell(&mut reader, &mut log);
        let line = format!("{0}: {0}", tr("Session started"));
        let now = shown(&mut reader);
        assert_eq!(now[..4], first);
        assert_eq!(now[4..], [line]);

        // A cleared one starts without.
        start["source"] = "clear".into();
        log.open("s");
        let mut reader = chat(vec![start], &mut log);
        assert!(shown(&mut reader).is_empty());
    }
    #[test]
    fn messages_taken_back_with_rewind_go_away() {
        let mut log = Growing::new("s");
        let linked = |mut row: Value, id: &str, after: &str| {
            row["uuid"] = id.into();
            row["parentUuid"] = after.into();
            row
        };
        let reply = |text: &str| json!({"type":"assistant","message":{"content":[{"type":"text","text":text}]}});
        let message = |id: &str, at: u64| {
            let fields = json!({"message_id":id,"index":0,"delta":id,"final":true});
            event("message", at, fields)
        };
        let mut rows = Vec::new();
        rows.push(submit("one", 0));
        log.add(linked(typed("one", "typed"), "1", ""));
        log.add(linked(reply("first"), "2", "1"));
        let at = log.add(linked(
            json!({"type":"system","subtype":"turn_duration"}),
            "3",
            "2",
        ));
        rows.extend([message("first", at), stop(at)]);
        // The next one waited while Claude answered this one.
        let at = log.add(json!({"type":"mode"}));
        rows.push(submit("two", at));
        log.add(linked(typed("two", "typed"), "4", "3"));
        let at = log.add(queue("enqueue", "three"));
        rows.push(submit("three", at));
        let at = log.add(linked(reply("second"), "5", "4"));
        rows.push(message("second", at));
        log.add(linked(typed("three", "queued"), "6", "5"));
        log.add(linked(reply("third"), "7", "6"));
        let at = log.add(linked(output("printed"), "8", "7"));
        rows.push(message("third", at));
        let mut reader = chat(rows.clone(), &mut log);
        let all = shown(&mut reader);
        let printed = "printed: printed";
        assert_eq!(
            all,
            ["one", "first", "two", "three", "second", "third", printed]
        );

        // Back to before the third.
        let at = log.add(json!({"type":"mode"}));
        rows.push(submit("four", at));
        log.add(linked(typed("four", "typed"), "9", "5"));
        reader.consume(rows[rows.len() - 1..].to_vec()).unwrap();
        tell(&mut reader, &mut log);
        assert_eq!(
            shown(&mut reader),
            ["one", "first", "two", "second", "four"]
        );
        // A command shows the same, and so does another window.
        log.add(linked(output("new"), "10", "3"));
        let command = json!({"type":"system","subtype":"local_command",
            "content":"<command-name>/model</command-name><command-args></command-args>"});
        log.add(linked(command, "11", "3"));
        tell(&mut reader, &mut log);
        let now = ["one", "first", "/model"];
        assert_eq!(shown(&mut reader), now);
        log.open("s");
        assert_eq!(shown(&mut chat(rows, &mut log)), now);
        // Chat of a Claude in a shell reads only the transcript.
        let mut direct = EventLog::default();
        direct.expect(Source::Claude);
        let (events, details, _) = log.direct();
        let batch = super::super::super::Direct::Transcript(events, details);
        direct.direct(batch).unwrap();
        assert_eq!(shown(&mut direct), now);
    }
}
