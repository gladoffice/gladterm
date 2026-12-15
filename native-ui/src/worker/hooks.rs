//! Per-Chat Lua filters share the Reader thread. Host state, lifecycle events
//! and PTY input never come from script return values.
use super::lua::script::Script;
use crate::plugin_paths as paths;
use mlua::{Error, Value};
use std::{
    fs,
    path::Path,
    sync::{Arc, atomic::AtomicBool},
};

pub struct Chain {
    harness: String,
    scripts: Vec<(String, Script)>,
}

impl Chain {
    pub fn load(harness: &str, stopped: Arc<AtomicBool>) -> anyhow::Result<Option<Self>> {
        let dir = paths::directory()?.with_file_name("chat-hooks");
        if !dir.try_exists()? {
            return Ok(None);
        }
        Self::from_dir(&dir, harness, stopped)
    }

    fn from_dir(
        dir: &Path,
        harness: &str,
        stopped: Arc<AtomicBool>,
    ) -> anyhow::Result<Option<Self>> {
        let mut files = vec![];
        for item in fs::read_dir(dir)? {
            let item = item?;
            let path = item.path();
            if path.extension().is_some_and(|ext| ext == "lua") {
                anyhow::ensure!(
                    item.file_type()?.is_file(),
                    "Use a regular file for {}",
                    path.display()
                );
                files.push(path);
            }
        }
        if files.is_empty() {
            return Ok(None);
        }
        files.sort();
        let mut scripts = vec![];
        for file in files {
            let path = file
                .to_str()
                .ok_or_else(|| anyhow::anyhow!("Use UTF-8 hook filenames"))?;
            let (script, _) = Script::load(path, "handle", stopped.clone())
                .map_err(|e| anyhow::anyhow!("Fix {} and reload: {e}", file.display()))?;
            scripts.push((
                file.file_name().unwrap().to_string_lossy().into_owned(),
                script,
            ));
        }
        Ok(Some(Self {
            harness: harness.into(),
            scripts,
        }))
    }

    pub fn apply(
        &self,
        mut text: String,
        kind: &str,
        complete: bool,
        initial: bool,
    ) -> Result<String, String> {
        for (name, script) in &self.scripts {
            let run = || -> mlua::Result<Option<String>> {
                let event = script.lua.create_table()?;
                event.set("harness", self.harness.as_str())?;
                event.set("kind", kind)?;
                event.set("text", text.as_str())?;
                event.set("complete", complete)?;
                event.set("initial", initial)?;
                let result = script.call(event)?;
                for key in result.clone().pairs::<String, Value>() {
                    if !matches!(key?.0.as_str(), "block" | "text") {
                        return Err(Error::runtime("Return only text or block."));
                    }
                }
                if let Some(reason) = result.raw_get::<Option<String>>("block")? {
                    return Err(Error::runtime(reason));
                }
                match result.raw_get::<Value>("text")? {
                    Value::Nil => Ok(None),
                    Value::String(s) if s.as_bytes().len() <= 65536 => {
                        Ok(Some(s.to_str()?.to_owned()))
                    }
                    _ => Err(Error::runtime("Return text up to 64 KiB or omit it.")),
                }
            };
            if let Some(new) = run().map_err(|e| format!("{name}: {e}"))? {
                text = new;
            }
        }
        Ok(text)
    }
}
