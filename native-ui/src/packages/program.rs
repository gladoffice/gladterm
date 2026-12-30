//! The program of a plugin. It can do whatever the user can, so nothing here
//! limits it. It runs only after the user allowed these very files, and it ends
//! with the Lua state that owns it.
use super::{Package, installer};
use crate::platform::process::{Group, kill_with_parent};
use mlua::{Error, Result, Table, Value as Lua};
use serde_json::{Map, Number, Value};
use std::{
    io::{BufRead, BufReader, Read, Write},
    path::Path,
    process::{Command, Stdio},
    sync::mpsc::{self, Receiver, SyncSender},
    thread,
    time::Duration,
};

/// Bytes of one message as a line of JSON.
const LINE: usize = 64 * 1024;
/// Messages that wait in one direction.
pub(super) const LINES: usize = 16;
/// Tables within tables of a message.
const LEVELS: usize = 16;

pub(super) enum Message {
    Line(Value),
    /// Nothing else follows, for this reason if there is one.
    End(Option<&'static str>),
}

pub(super) struct Program {
    group: Group,
    lines: SyncSender<Vec<u8>>,
    /// Its last words on the error output, once that is closed.
    words: Receiver<String>,
}

impl Program {
    /// `deliver` waits for room and returns whether anyone still listens. Call
    /// this on the thread that owns the program, because it ends with that.
    pub fn start(
        package: &Package,
        allowed: &str,
        mut deliver: impl FnMut(Message) -> bool + Send + 'static,
    ) -> std::result::Result<Self, String> {
        let now = installer::revision(package).map_err(|e| e.to_string())?;
        if installer::digest(&now) != allowed {
            return Err(
                "The files changed after you allowed the program. Turn it off and on again.".into(),
            );
        }
        let failed = |e: std::io::Error| format!("Cannot start the program of the plugin: {e}");
        let name = Path::new(&package.program[0]);
        // A plain name comes from PATH and anything else from the plugin.
        let mut command = if name.components().count() > 1 {
            Command::new(package.folder.join(name))
        } else {
            Command::new(name)
        };
        command
            .args(&package.program[1..])
            .current_dir(&package.folder)
            // Its cache would be a change of the files that the user allowed.
            .env("PYTHONDONTWRITEBYTECODE", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        kill_with_parent(&mut command);
        let mut group = Group::spawn(&mut command, None).map_err(failed)?;
        let (input, output, errors) = group.pipes();
        let (lines, waiting) = mpsc::sync_channel(LINES);
        let (say, words) = mpsc::sync_channel(1);
        let start = |work: Box<dyn FnOnce() + Send>| {
            let thread = thread::Builder::new().name("plugin-program".into());
            thread.spawn(work).map(drop).map_err(failed)
        };
        start(Box::new(move || write(input, &waiting)))?;
        start(Box::new(move || {
            let mut output = BufReader::new(output);
            loop {
                let message = next(&mut output);
                let end = matches!(message, Message::End(_));
                if !deliver(message) || end {
                    return;
                }
            }
        }))?;
        start(Box::new(move || {
            let _ = say.send(last_words(errors));
        }))?;
        Ok(Self {
            group,
            lines,
            words,
        })
    }

    /// Returns whether the message is on its way. It never waits.
    pub fn send(&self, message: &Lua) -> Result<bool> {
        let mut room = LINE;
        let mut line = json(message, LEVELS, &mut room)?.to_string();
        if line.len() >= LINE {
            return Err(too_long());
        }
        line.push('\n');
        Ok(self.lines.try_send(line.into_bytes()).is_ok())
    }

    /// The program closed its output. Only one that ended well is no failure.
    pub fn end(self, reason: Option<&str>) -> std::result::Result<(), String> {
        if let Some(reason) = reason {
            return Err(format!("Stopped the program of the plugin: {reason}"));
        }
        // This also ends what the program started.
        let text = match self.group.wait(Duration::from_secs(1), || false) {
            Ok(status) if status.success() => return Ok(()),
            Ok(status) => format!("The program of the plugin ended: {status}"),
            Err(_) => "The program of the plugin closed its output".into(),
        };
        let words = self.words.recv_timeout(Duration::from_millis(200));
        let words = words.unwrap_or_default();
        Err(if words.is_empty() {
            text
        } else {
            format!("{text}. {words}")
        })
    }
}

fn write(mut input: impl Write, lines: &Receiver<Vec<u8>>) {
    for line in lines {
        if input.write_all(&line).is_err() {
            return;
        }
    }
}

fn next(output: &mut impl BufRead) -> Message {
    let mut line = Vec::new();
    let read = output.take(LINE as u64 + 1).read_until(b'\n', &mut line);
    match read {
        Ok(0) | Err(_) => Message::End(None),
        Ok(n) if n > LINE => Message::End(Some("A line can have 64 KiB")),
        Ok(_) => serde_json::from_slice(&line).map_or(
            Message::End(Some("Each line of its output has to be JSON")),
            Message::Line,
        ),
    }
}

/// Read everything, so that the program never waits, and keep the last line.
fn last_words(errors: impl Read) -> String {
    let mut errors = BufReader::new(errors);
    let mut last = Vec::new();
    loop {
        let mut line = Vec::new();
        match (&mut errors).take(256).read_until(b'\n', &mut line) {
            Ok(0) | Err(_) => break,
            Ok(_) if line.trim_ascii().is_empty() => {}
            Ok(_) => last = line,
        }
    }
    let text = String::from_utf8_lossy(last.trim_ascii());
    text.replace(char::is_control, " ")
}

fn too_long() -> Error {
    Error::runtime("A message to the program can have 64 KiB")
}

/// A message as JSON. Tables can contain each other, so this counts what it
/// makes instead of what is there.
fn json(value: &Lua, levels: usize, room: &mut usize) -> Result<Value> {
    let size = match value {
        Lua::String(text) => text.as_bytes().len() + 1,
        _ => 1,
    };
    *room = room.checked_sub(size).ok_or_else(too_long)?;
    Ok(match value {
        Lua::Nil => Value::Null,
        Lua::Boolean(value) => (*value).into(),
        Lua::Integer(value) => (*value).into(),
        Lua::Number(value) => Number::from_f64(*value)
            .ok_or_else(|| Error::runtime("JSON has no such number"))?
            .into(),
        Lua::String(text) => (*text.to_str()?).into(),
        Lua::Table(table) => {
            let levels = levels
                .checked_sub(1)
                .ok_or_else(|| Error::runtime("A message can have 16 levels"))?;
            if table.raw_len() > 0 {
                list(table, levels, room)?
            } else {
                let mut fields = Map::new();
                for pair in table.pairs::<mlua::LuaString, Lua>() {
                    let (key, value) = pair?;
                    *room = room
                        .checked_sub(key.as_bytes().len())
                        .ok_or_else(too_long)?;
                    fields.insert(key.to_str()?.to_owned(), json(&value, levels, room)?);
                }
                fields.into()
            }
        }
        _ => {
            return Err(Error::runtime(
                "A message holds text, numbers, booleans and tables",
            ));
        }
    })
}

fn list(table: &Table, levels: usize, room: &mut usize) -> Result<Value> {
    let values = table.sequence_values::<Lua>();
    values
        .map(|value| json(&value?, levels, room))
        .collect::<Result<Vec<_>>>()
        .map(Value::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(source: &str) -> Result<Value> {
        let lua = mlua::Lua::new();
        json(&lua.load(source).eval()?, LEVELS, &mut LINE.clone())
    }

    #[test]
    fn tables_become_json_within_limits() {
        let value = message("return {a = {1, 'two', false}, b = {}, c = 0.5}").unwrap();
        assert_eq!(
            value,
            serde_json::json!({"a":[1, "two", false], "b":{}, "c":0.5})
        );
        for bad in [
            "return print",
            "return 0/0",
            "return {[true] = 1}",
            "return '\\xff'",
            "return string.rep('a', 70000)",
            "local t = {} t.t = t return t",
            // Small in Lua and 2^15 times as large as JSON.
            "local t = {1} for i = 1, 15 do t = {t, t} end return t",
        ] {
            assert!(message(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn lines_are_short_and_json() {
        let read = |text: &str| next(&mut text.as_bytes());
        assert!(matches!(read("{\"a\":1}\n"), Message::Line(value) if value["a"] == 1));
        assert!(matches!(read(""), Message::End(None)));
        assert!(matches!(read("no\n"), Message::End(Some(_))));
        assert!(matches!(read(&"1".repeat(LINE + 1)), Message::End(Some(_))));
        assert_eq!(last_words(&b"first\nlast \x1b[0m\n\n"[..]), "last  [0m");
    }
}
