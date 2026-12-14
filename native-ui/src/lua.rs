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
            || matches!(program.as_str(), "claude" | "codex")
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
