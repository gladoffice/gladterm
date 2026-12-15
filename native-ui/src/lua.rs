//! One Lua state per active Reader, confined to its worker thread.
//! For trusted scripts only. Hooks cannot interrupt a running C function.
use super::{Block, DraftAction, MAX_ACTIONS, Reply, Request, Screen};
use gladterm_plugin::{
    ActivityState, Composer, Control, Fact, Field, Link, Section, SectionAction, SectionKind,
};
use mlua::{Error, LuaSerdeExt, Result, Table, Value};
use serde::{Deserialize, de::value::StrDeserializer};
use std::sync::{Arc, atomic::AtomicBool};
#[path = "../../shared/lua_script.rs"]
pub(crate) mod script;

pub(super) struct Plugin(script::Script);

#[derive(Debug, Clone, PartialEq)]
pub struct Template {
    pub label: String,
    pub text: Arc<str>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SlashCommand {
    pub name: Arc<str>,
    pub text: Arc<str>,
}

#[derive(Debug)]
pub struct Prompt {
    pub program: String,
    pub prompt: String,
}

#[derive(Debug)]
pub struct AdapterInput {
    pub templates: Vec<Template>,
    pub follow_up: Vec<Template>,
    pub commands: Vec<SlashCommand>,
    pub review: Option<Prompt>,
}

fn expansion(item: &Table) -> Result<Arc<str>> {
    let text = field(item, "text", 8192)?;
    if text.is_empty()
        || text.chars().any(|c| c.is_control() && c != '\n')
        || text.matches("${selection}").count() > 1
    {
        return Err(Error::runtime(
            "Use printable template text, line breaks and at most one ${selection}",
        ));
    }
    Ok(text.into())
}

fn button_label(item: &Table, previous: &[Template]) -> Result<String> {
    let label = field(item, "label", 72)?;
    if !super::valid_label(&label) || previous.iter().any(|t| t.label == label) {
        return Err(Error::runtime(
            "Give input templates distinct short button names",
        ));
    }
    Ok(label)
}

// Snapshot before the first handle(events). No data from the event stream
// participates in defining edits or choosing which prompt to recognize.
fn input(config: Table) -> Result<Box<AdapterInput>> {
    let mut templates: Vec<Template> = vec![];
    if let Some(items) = config.raw_get::<Option<Table>>("templates")? {
        if items.raw_len() > MAX_ACTIONS {
            return Err(Error::runtime("Define at most three input templates"));
        }
        for i in 1..=items.raw_len() {
            let item = items.raw_get::<Table>(i)?;
            templates.push(Template {
                label: button_label(&item, &templates)?,
                text: expansion(&item)?,
            });
        }
    }
    let mut follow_up = Vec::new();
    if let Some(items) = config.raw_get::<Option<Table>>("follow_up")? {
        if !(2..=super::MAX_CHOICES).contains(&items.raw_len()) {
            return Err(Error::runtime("Define two to six follow-up questions"));
        }
        for i in 1..=items.raw_len() {
            let item = items.raw_get::<Table>(i)?;
            let text = field(&item, "text", 960)?;
            if !super::caption(&text, 240) || text.contains("${selection}") {
                return Err(Error::runtime(
                    "Use a one-line question up to 240 characters without ${selection}",
                ));
            }
            follow_up.push(Template {
                label: button_label(&item, &follow_up)?,
                text: text.into(),
            });
        }
    }
    let mut commands: Vec<SlashCommand> = vec![];
    if let Some(items) = config.raw_get::<Option<Table>>("commands")? {
        if items.raw_len() > 64 {
            return Err(Error::runtime("Define at most 64 slash commands"));
        }
        for i in 1..=items.raw_len() {
            let item = items.raw_get::<Table>(i)?;
            let name = field(&item, "name", 32)?;
            if !super::valid_id(&name) || commands.iter().any(|c| *c.name == name) {
                return Err(Error::runtime(
                    "Give slash commands unique names using ASCII letters, digits, - or _ without the slash",
                ));
            }
            commands.push(SlashCommand {
                name: name.into(),
                text: expansion(&item)?,
            });
        }
    }
    let review = if let Some(rule) = config.raw_get::<Option<Table>>("review")? {
        let program = field(&rule, "program", 128)?;
        let prompt = field(&rule, "prompt", 128)?;
        if program.is_empty()
            || program.contains('/')
            || super::profile::Harness::lookup(&program).is_some()
        {
            return Err(Error::runtime(
                "Use a program basename. Claude and Codex have dedicated input policies",
            ));
        }
        if prompt.trim().is_empty() || !prompt.bytes().all(|b| (b' '..=b'~').contains(&b)) {
            return Err(Error::runtime(
                "Use a non-blank, printable ASCII prompt including its trailing spaces",
            ));
        }
        Some(Prompt { program, prompt })
    } else {
        None
    };
    Ok(Box::new(AdapterInput {
        templates,
        follow_up,
        commands,
        review,
    }))
}

impl Plugin {
    pub fn load(path: &str, stopped: Arc<AtomicBool>) -> Result<(Self, Option<Box<AdapterInput>>)> {
        let (script, env) = script::Script::load(path, "handle", stopped)?;
        let bindings = if path.ends_with(".adapter.lua") {
            env.raw_get::<Option<Table>>("input")?
                .map(input)
                .transpose()?
        } else {
            None
        };
        Ok((Self(script), bindings))
    }

    pub fn project(&self, request: Request) -> Result<Reply> {
        let event = self.0.lua.create_table_with_capacity(0, 2)?;
        match request {
            Request::Screen { lines } => {
                event.raw_set("kind", "screen")?;
                event.raw_set("lines", self.0.lua.create_sequence_from(lines)?)?;
                screen(self.0.call(event)?)
            }
            Request::Events { initial, records } => {
                event.raw_set("kind", "events")?;
                event.raw_set("initial", initial)?;
                event.raw_set("records", self.0.lua.to_value(&records)?)?;
                screen(self.0.call(event)?)
            }
            Request::Draft {
                text,
                action,
                fields,
            } => {
                event.raw_set("kind", "draft")?;
                event.raw_set("text", text)?;
                if let Some(action) = action {
                    event.raw_set("action", action)?;
                }
                if !fields.is_empty() {
                    event.raw_set("fields", self.0.lua.to_value(&fields)?)?;
                }
                let result = self.0.call(event)?;
                Ok(Reply::Draft {
                    text: result.raw_get("text")?,
                })
            }
        }
    }
}

// Read only fields of the host schema. Several table entries can alias one
// large Lua value. Bound the total *before* copying into Rust strings.
fn screen(reply: Table) -> Result<Reply> {
    let Value::Boolean(readonly) = reply.raw_get("readonly")? else {
        return Err(Error::runtime("Return readonly as a boolean"));
    };
    let rows = reply.raw_get::<Table>("blocks")?;
    if rows.raw_len() > super::MAX_BLOCKS {
        return Err(Error::runtime("Return at most 200 blocks"));
    }
    let mut blocks = Vec::with_capacity(rows.raw_len());
    let mut size = 0;
    let mut count = 0;
    for i in 1..=rows.raw_len() {
        let row: Table = rows.raw_get(i)?;
        let text: mlua::LuaString = row.raw_get("text")?;
        let style: mlua::LuaString = row.raw_get("style")?;
        size += text.as_bytes().len();
        if size > 4 * 65536 || style.as_bytes().len() > 16 {
            return Err(Error::runtime("Shorten the document or check the style"));
        }
        let mut links = vec![];
        if let Some(pairs) = row.raw_get::<Option<Table>>("links")? {
            count += pairs.raw_len();
            if count > 64 {
                return Err(Error::runtime("Return at most 64 links"));
            }
            for n in 1..=pairs.raw_len() {
                let pair = pairs.raw_get::<Table>(n)?;
                links.push(if pair.raw_get::<Value>("id")?.is_nil() {
                    Link::Copy(pair.raw_get(1)?, pair.raw_get(2)?)
                } else {
                    Link::Action {
                        start: pair.raw_get("start")?,
                        stop: pair.raw_get("stop")?,
                        copy: flag(&pair, "copy")?,
                        action: Box::new(section_action(pair)?),
                    }
                });
            }
        }
        blocks.push(Block {
            text: text.to_str()?.to_owned(),
            style: style.to_str()?.to_owned(),
            links,
        });
    }
    let mut actions = vec![];
    if let Some(buttons) = reply.raw_get::<Option<Table>>("actions")? {
        if buttons.raw_len() > MAX_ACTIONS {
            return Err(Error::runtime("Return at most three local draft actions"));
        }
        for i in 1..=buttons.raw_len() {
            actions.push(action(buttons.raw_get(i)?)?);
        }
    }
    let mut sections = Vec::new();
    if let Some(groups) = reply.raw_get::<Option<Table>>("sections")? {
        if groups.raw_len() > blocks.len() {
            return Err(Error::runtime(
                "Each section must contain at least one block",
            ));
        }
        for i in 1..=groups.raw_len() {
            let group: Table = groups.raw_get(i)?;
            let kind = match group.raw_get::<mlua::LuaString>("kind")?.to_str()?.as_ref() {
                "card" => SectionKind::Card,
                "code" => SectionKind::Code,
                "diff" => SectionKind::Diff,
                "activity" => {
                    let state = field(&group, "state", 16)?;
                    let state = ActivityState::deserialize(StrDeserializer::<Error>::new(&state))?;
                    let progress = match group.raw_get::<Value>("progress")? {
                        Value::Nil => None,
                        Value::Integer(n @ 0..=100) => Some(n as u8),
                        _ => {
                            return Err(Error::runtime(
                                "Set progress to an integer from 0 to 100 or omit it",
                            ));
                        }
                    };
                    SectionKind::Activity { state, progress }
                }
                _ => {
                    return Err(Error::runtime(
                        "Choose card, code, diff or activity for section kind",
                    ));
                }
            };
            let mut facts = vec![];
            if let Some(items) = group.raw_get::<Option<Table>>("facts")? {
                if items.raw_len() > super::MAX_FACTS {
                    return Err(Error::runtime("Use at most six facts on a card"));
                }
                for n in 1..=items.raw_len() {
                    let item: Table = items.raw_get(n)?;
                    facts.push(Fact {
                        label: field(&item, "label", 96)?,
                        value: field(&item, "value", 640)?,
                        wide: flag(&item, "wide")?,
                    });
                }
            }
            let mut buttons = vec![];
            if let Some(items) = group.raw_get::<Option<Table>>("actions")? {
                if items.raw_len() > MAX_ACTIONS {
                    return Err(Error::runtime("Use at most three actions on a card"));
                }
                for n in 1..=items.raw_len() {
                    buttons.push(section_action(items.raw_get(n)?)?);
                }
            }
            sections.push(Section {
                id: field(&group, "id", 32)?,
                title: field(&group, "title", 480)?,
                kind,
                start: group.raw_get("start")?,
                count: group.raw_get("count")?,
                facts,
                actions: buttons,
            });
        }
    }
    let composer = if let Some(editor) = reply.raw_get::<Option<Table>>("composer")? {
        Some(Composer {
            label: field(&editor, "label", 128)?,
            placeholder: field(&editor, "placeholder", 480)?,
            rows: editor.raw_get("rows")?,
            monospace: flag(&editor, "monospace")?,
            side: flag(&editor, "side")?,
        })
    } else {
        None
    };
    Ok(Reply::Screen(Screen {
        blocks,
        readonly,
        actions,
        sections,
        composer,
    }))
}

fn flag(item: &Table, key: &str) -> Result<bool> {
    match item.raw_get::<Value>(key)? {
        Value::Nil => Ok(false),
        Value::Boolean(value) => Ok(value),
        _ => Err(Error::runtime(format!("Expected true or false for {key}"))),
    }
}

fn section_action(button: Table) -> Result<SectionAction> {
    let mut fields = Vec::new();
    if let Some(items) = button.raw_get::<Option<Table>>("fields")? {
        if items.raw_len() > super::MAX_FIELDS {
            return Err(Error::runtime("Use at most six fields per section action"));
        }
        for i in 1..=items.raw_len() {
            let item: Table = items.raw_get(i)?;
            let control = match item.raw_get::<mlua::LuaString>("kind")?.to_str()?.as_ref() {
                "choice" => {
                    let list = item.raw_get::<Table>("options")?;
                    if list.raw_len() > super::MAX_CHOICES {
                        return Err(Error::runtime("Use at most six choices"));
                    }
                    let mut options = vec![];
                    for j in 1..=list.raw_len() {
                        let option: mlua::LuaString = list.raw_get(j)?;
                        if option.as_bytes().len() > 96 {
                            return Err(Error::runtime("Shorten the choice to 24 characters"));
                        }
                        options.push(option.to_str()?.to_owned());
                    }
                    Control::Choice { options }
                }
                "toggle" => Control::Toggle {
                    checked: flag(&item, "checked")?,
                },
                "text" => Control::Text {
                    placeholder: if item.raw_get::<Value>("placeholder")?.is_nil() {
                        String::new()
                    } else {
                        field(&item, "placeholder", 400)?
                    },
                },
                _ => {
                    return Err(Error::runtime(
                        "Choose choice, toggle or text for each form field",
                    ));
                }
            };
            fields.push(Field {
                id: field(&item, "id", 32)?,
                label: field(&item, "label", 96)?,
                control,
            });
        }
    }
    Ok(SectionAction {
        button: action(button)?,
        fields,
    })
}

fn action(button: Table) -> Result<DraftAction> {
    Ok(DraftAction {
        id: field(&button, "id", 32)?,
        label: field(&button, "label", 72)?,
    })
}

fn field(table: &Table, key: &str, max_bytes: usize) -> Result<String> {
    let text: mlua::LuaString = table.raw_get(key)?;
    if text.as_bytes().len() > max_bytes {
        return Err(Error::runtime(format!("Shorten {key}")));
    }
    Ok(text.to_str()?.to_owned())
}

/// A Chat adapter maps one source record at a time. Lua never owns the
/// transcript, the cursor, a PTY handle or an input action.
pub(super) struct ChatAdapter {
    mapper: Mapper,
    pub profile: Option<super::profile::Profile>,
    line: usize,
}

enum Mapper {
    Native(super::agent::Source),
    Lua(script::Script),
}

impl ChatAdapter {
    pub fn load(path: &str, stopped: Arc<AtomicBool>) -> Result<Self> {
        let (mut script, env) = script::Script::load(path, "launch", stopped)?;
        let config: Table = env
            .raw_get("chat")
            .map_err(|_| Error::runtime("Define chat = { title = 'Name', program = 'program' }"))?;
        let title = field(&config, "title", 192)?;
        let program = field(&config, "program", 128)?;
        if !super::caption(&title, 48) || !crate::plugin_paths::valid_name(&program) {
            return Err(Error::runtime(
                "Choose a short Chat title and a program basename",
            ));
        }
        let prompt = config.raw_get::<Option<String>>("prompt")?;
        if let Some(s) = &prompt
            && (super::profile::Harness::lookup(&program).is_some()
                || s.trim().is_empty()
                || s.len() > 128
                || !s.bytes().all(|b| (b' '..=b'~').contains(&b)))
        {
            return Err(Error::runtime(
                "Use an exact printable ASCII prompt for a simple CLI or omit prompt for draft-only Chat. Claude and Codex have dedicated input policies.",
            ));
        }
        let (mapper, profile) = match config.raw_get::<Option<String>>("source")?.as_deref() {
            None => {
                script.entry = env.raw_get("handle").map_err(|_| {
                    Error::runtime("Define function handle(row) or select a built-in chat.source")
                })?;
                (
                    Mapper::Lua(script),
                    super::profile::Profile::custom(title, program, prompt),
                )
            }
            Some("acp") if prompt.is_none() => (
                Mapper::Native(super::agent::Source::Acp),
                super::profile::Profile::custom(title, program, None),
            ),
            Some(name) => {
                let h = super::profile::Harness::lookup(name)
                    .filter(|_| name == program && prompt.is_none())
                    .ok_or_else(|| Error::runtime("Choose acp for read-only updates, or match the built-in source to its program. Omit prompt."))?;
                let mut profile = super::profile::Profile::native(h);
                profile.title = title;
                (Mapper::Native(h.into()), profile)
            }
        };
        Ok(Self {
            mapper,
            profile: Some(profile),
            line: 0,
        })
    }

    pub fn project(
        &mut self,
        request: Request,
        reader: &mut super::agent::Reader,
    ) -> std::result::Result<Reply, String> {
        let Request::Events { records, .. } = request else {
            return Err("Use gladterm run NAME to open a Chat adapter.".into());
        };
        let script = match &self.mapper {
            Mapper::Native(source) => {
                reader.expect(*source);
                return reader.update(records).map(Reply::Screen);
            }
            Mapper::Lua(script) => script,
        };
        // Per-call instruction limits alone cannot bound a long history of
        // small events. Include skipped rows and stop before the next call.
        let budget = std::time::Duration::from_millis(if reader.initial { 1000 } else { 350 });
        let start = std::time::Instant::now();
        for record in records {
            self.line += 1;
            if start.elapsed() >= budget {
                return Err(format!(
                    "Chat mapping timed out at line {}. Simplify handle or use a shorter log.",
                    self.line
                ));
            }
            Self::map(script, &record, reader)
                .map_err(|e| format!("Check Chat record {}: {e}", self.line))?;
        }
        reader.render().map(Reply::Screen)
    }

    fn map(
        script: &script::Script,
        record: &serde_json::Value,
        reader: &mut super::agent::Reader,
    ) -> Result<()> {
        let lua = &script.lua;
        let Value::Table(row) = lua.to_value(record)? else {
            return Err(Error::runtime("Provide an object per JSONL line"));
        };
        let result = script.call(row)?;
        if result
            .raw_get::<Option<mlua::LuaString>>("type")?
            .is_some_and(|s| s == "skip")
        {
            return Ok(());
        }
        // Reject nested tables and aliases before deserializing a flat event.
        let mut size = 0;
        for pair in result.clone().pairs::<mlua::LuaString, mlua::LuaString>() {
            let (k, v) = pair?;
            let key = k.to_str()?;
            size += k.as_bytes().len() + v.as_bytes().len();
            if !matches!(
                key.as_ref(),
                "type" | "session" | "id" | "text" | "name" | "phase"
            ) || size > 262144
                || key.as_ref() != "text" && !super::caption(&v.to_str()?, 256)
            {
                return Err(Error::runtime(
                    "Return a flat Chat event with nonempty IDs and at most 256 KiB",
                ));
            }
        }
        let record = lua.from_value(Value::Table(result))?;
        reader.mapped(record, size).map_err(Error::runtime)
    }
}

#[cfg(test)]
mod chat_tests {
    use super::*;
    use crate::worker::Worker;
    use serde_json::json;

    fn replay(
        config: &str,
        records: Vec<serde_json::Value>,
    ) -> std::result::Result<super::super::Update, String> {
        let file = tempfile::Builder::new()
            .suffix(".chat.lua")
            .tempfile()
            .unwrap();
        let plugin = format!(
            r#"
            function launch() error("replay may not launch") end
            chat = {{ title="Example", {config} }}
            function handle(row)
                chat.prompt = "Allow? "
                return row
            end
        "#
        );
        std::fs::write(file.path(), plugin).unwrap();
        let (worker, rx) = Worker::start(file.path().to_str().unwrap(), vec![]).unwrap();
        worker.enqueue(Request::Events {
            initial: true,
            records,
        })?;
        rx.recv_blocking().unwrap()
    }

    #[test]
    fn chat_maps_messages_tools_and_parallel_permissions_without_input_authority() {
        let update = replay(
            "program='example'",
            vec![
                json!({"type":"skip"}),
                json!({"session":"a","type":"submitted","text":"Hello"}),
                json!({"session":"a","type":"message.delta","id":"m","text":"**你"}),
                json!({"session":"a","type":"message.delta","id":"m","text":"好**"}),
                json!({"session":"a","type":"message.end","id":"m"}),
                json!({"session":"a","type":"tool","id":"tool","name":"Read","phase":"pending"}),
                json!({"session":"a","type":"tool","id":"tool","name":"Read","phase":"completed"}),
                json!({"session":"a","type":"permission","id":"one"}),
                json!({"session":"a","type":"permission","id":"two"}),
                json!({"session":"a","type":"resolved","id":"two"}),
                json!({"session":"a","type":"idle"}),
            ],
        )
        .unwrap();
        let state = update.conversation.unwrap();
        assert!(update.profile.unwrap().draft_only());
        assert!(state.permission && !state.idle && state.prompts == 1);
        let Reply::Screen(doc) = update.reply else {
            panic!()
        };
        assert!(doc.readonly);
        assert_eq!(doc.blocks[0].text, "Hello");
        assert_eq!(doc.blocks[1].text, "**你好**");
        assert_eq!(doc.sections.len(), 3);
        assert!(matches!(
            doc.sections[2].kind,
            SectionKind::Activity {
                state: ActivityState::Finished,
                ..
            }
        ));
    }

    #[test]
    fn invalid_events_mixed_sessions_and_forged_bindings_fail_closed() {
        for bad in [
            json!({"session":"b","type":"idle"}),
            json!({"session":"a","type":"submit"}),
            json!({"session":"a","type":"message","id":"","text":"?"}),
            json!({"session":"a","type":"idle","send":true}),
            json!({"session":"a","type":"message.end","id":"missing"}),
        ] {
            let error = replay(
                "program='example'",
                vec![json!({"session":"a","type":"busy"}), bad],
            )
            .unwrap_err();
            assert!(error.contains("record 2"), "{error}");
        }
        assert!(replay("program='codex',prompt='> '", vec![]).is_err());
        assert!(replay("program='other',source='claude'", vec![]).is_err());
        assert!(replay("program='other',source='acp',prompt='> '", vec![]).is_err());
    }

    #[test]
    fn built_in_sources_share_chat_but_cannot_be_substituted() {
        let claude = json!({"event":"ready","session_id":"a"});
        let codex = json!({"event":"observer/listening"});
        for (source, row, other) in [("claude", &claude, &codex), ("codex", &codex, &claude)] {
            let config = format!("program='{source}',source='{source}'");
            let update = replay(&config, vec![row.clone()]).unwrap();
            assert!(update.conversation.unwrap().idle);
            assert!(!update.profile.unwrap().draft_only());
            assert!(replay(&config, vec![other.clone()]).is_err());
        }
        let update = replay("program='example',source='acp'", vec![
            json!({"method":"session/update","params":{"sessionId":"a","update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"Hi"}}}})
        ]).unwrap();
        assert!(update.profile.unwrap().draft_only());
        let Reply::Screen(doc) = update.reply else {
            panic!()
        };
        assert!(doc.readonly);
        assert_eq!(doc.blocks[0].text, "Hi");
    }
}
