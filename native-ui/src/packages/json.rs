//! Values that Lua hands out as JSON, for its program and to save them.
use mlua::{Error, Result, Table, Value as Lua};
use serde_json::{Map, Number, Value};

/// Bytes of one value.
pub(super) const MOST: usize = 64 * 1024;
/// Tables within tables.
const LEVELS: usize = 16;

/// One line without its end.
pub(super) fn text(value: &Lua) -> Result<String> {
    let mut room = MOST;
    let text = convert(value, LEVELS, &mut room)?.to_string();
    if text.len() < MOST {
        Ok(text)
    } else {
        Err(too_long())
    }
}

fn too_long() -> Error {
    Error::runtime("A value can have 64 KiB as JSON")
}

/// Tables can contain each other, so this counts what it makes instead of what
/// is there.
fn convert(value: &Lua, levels: usize, room: &mut usize) -> Result<Value> {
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
                .ok_or_else(|| Error::runtime("A value can have 16 levels"))?;
            if table.raw_len() > 0 {
                list(table, levels, room)?
            } else {
                let mut fields = Map::new();
                for pair in table.pairs::<Lua, Lua>() {
                    let (Lua::String(key), value) = pair? else {
                        return Err(mixed());
                    };
                    *room = room
                        .checked_sub(key.as_bytes().len())
                        .ok_or_else(too_long)?;
                    fields.insert(key.to_str()?.to_owned(), convert(&value, levels, room)?);
                }
                fields.into()
            }
        }
        _ => {
            return Err(Error::runtime("Use text, numbers, booleans and tables"));
        }
    })
}

fn mixed() -> Error {
    Error::runtime("Use a table either as a list without gaps or with text as keys")
}

fn list(table: &Table, levels: usize, room: &mut usize) -> Result<Value> {
    let length = table.raw_len();
    if length > *room {
        return Err(too_long());
    }
    if table.pairs::<Lua, Lua>().take(length + 1).count() != length {
        return Err(mixed());
    }
    let values = table.sequence_values::<Lua>();
    values
        .map(|value| convert(&value?, levels, room))
        .collect::<Result<Vec<_>>>()
        .map(Value::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn made(source: &str) -> Result<Value> {
        let lua = mlua::Lua::new();
        Ok(serde_json::from_str(&text(&lua.load(source).eval()?)?).unwrap())
    }

    #[test]
    fn tables_become_json_within_limits() {
        let value = made("return {a = {1, 'two', false}, b = {}, c = 0.5}").unwrap();
        assert_eq!(
            value,
            serde_json::json!({"a":[1, "two", false], "b":{}, "c":0.5})
        );
        for bad in [
            "return print",
            "return 0/0",
            "return {[true] = 1}",
            "return {10, 20, selected = 2}",
            "return {1, nil, 3}",
            "return {[2] = 1}",
            "return '\\xff'",
            "return string.rep('a', 70000)",
            "local t = {} t.t = t return t",
            // Small in Lua and 2^15 times as large as JSON.
            "local t = {1} for i = 1, 15 do t = {t, t} end return t",
        ] {
            assert!(made(bad).is_err(), "{bad}");
        }
    }
}
