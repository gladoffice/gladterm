//! One Lua state per Chat adapter, confined to its worker thread.
//! For trusted scripts only. Hooks cannot interrupt a running C function.
use super::{Request, Screen};
use mlua::{Error, LuaSerdeExt, Result, Table, Value};
use std::sync::{Arc, atomic::AtomicBool};
#[path = "../../shared/lua_script.rs"]
pub(crate) mod script;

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
            && (super::profile::Harness::followed(&program).is_some()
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
                let h = super::profile::Harness::followed(name)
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
        reader: &mut super::agent::EventLog,
    ) -> std::result::Result<Screen, String> {
        let records = request.records;
        let script = match &self.mapper {
            Mapper::Native(source) => {
                reader.expect(*source);
                return reader.update(records);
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
            Self::map(script, &record, reader).map_err(|e| {
                format!("Check Chat record {}: {}", self.line, script::diagnostic(e))
            })?;
        }
        reader.render()
    }

    fn map(
        script: &script::Script,
        record: &serde_json::Value,
        reader: &mut super::agent::EventLog,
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
    use gladterm_plugin::{ActivityState, SectionKind};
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
        let (worker, rx) = Worker::start(file.path().to_str().unwrap(), None).unwrap();
        worker.enqueue(Request {
            initial: true,
            records,
            details: vec![],
            told: Default::default(),
            pages: 1,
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
        let doc = update.reply;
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
        let doc = update.reply;
        assert!(doc.readonly);
        assert_eq!(doc.blocks[0].text, "Hi");
    }
}
