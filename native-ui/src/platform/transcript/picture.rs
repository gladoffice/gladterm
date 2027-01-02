//! Pictures of a conversation. The view asks only for those on screen, and each
//! is read by itself.
use super::{WINDOW, content, open_no_follow};
use crate::platform::files::Inspect;
use base64::prelude::*;
use serde_json::Value;
use std::{
    io::{Read, Seek, SeekFrom},
    ops::Range,
    path::{Path, PathBuf},
    sync::Arc,
    time::SystemTime,
};

/// More pictures of one message are only named in its text.
pub(crate) const MOST: usize = 20;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Picture {
    /// A file that the agent sent, as it was then. It can be a video.
    File { path: PathBuf, modified: SystemTime },
    /// One that this row of the transcript has: of a message, or what the tool
    /// call with this ID returned.
    Kept {
        log: Arc<Path>,
        row: Range<u64>,
        call: Option<String>,
        index: usize,
        name: String,
    },
}

fn images<'a>(content: &'a Value, call: Option<&str>) -> impl Iterator<Item = &'a Value> {
    let blocks = |content: &'a Value| content.as_array().into_iter().flatten();
    let content = match call {
        Some(id) => blocks(content)
            .find(|block| block["type"] == "tool_result" && block["tool_use_id"] == id)
            .map_or(&Value::Null, |result| &result["content"]),
        None => content,
    };
    blocks(content).filter(|block| block["type"] == "image")
}

/// The numbers that Claude Code gives to the pictures of a message.
pub(super) fn numbers(row: &Value) -> Vec<u64> {
    let Some((_, content)) = content(row) else {
        return Vec::new();
    };
    let ids = match &row["imagePasteIds"] {
        Value::Null => &row["attachment"]["imagePasteIds"],
        ids => ids,
    };
    let number = |i: usize| ids[i].as_u64().unwrap_or(i as u64 + 1);
    (0..images(content, None).take(MOST).count())
        .map(number)
        .collect()
}

fn file_name(path: &Path) -> String {
    crate::views::display_path(Path::new(path.file_name().unwrap_or_default()))
}

fn label(number: u64) -> String {
    format!("[Image #{number}]")
}

/// What Claude Code calls the pictures of a message in its prompt.
pub(super) fn labels(row: &Value) -> String {
    let labels: Vec<_> = numbers(row).into_iter().map(label).collect();
    labels.join(" ")
}

impl Picture {
    pub(super) fn pasted(numbers: Vec<u64>, log: &Arc<Path>, row: &Range<u64>) -> Vec<Self> {
        let picture = |(index, number)| Self::Kept {
            log: log.clone(),
            row: row.clone(),
            call: None,
            index,
            name: label(number),
        };
        numbers.into_iter().enumerate().map(picture).collect()
    }

    /// What a call returned, as the program saw it. The call knows its name.
    pub(super) fn returned(
        row: &Value,
        id: &str,
        log: &Arc<Path>,
        place: &Range<u64>,
    ) -> Vec<Self> {
        let Some((_, content)) = content(row) else {
            return Vec::new();
        };
        let picture = |(index, _)| Self::Kept {
            log: log.clone(),
            row: place.clone(),
            call: Some(id.to_owned()),
            index,
            name: String::new(),
        };
        let found = images(content, Some(id)).enumerate();
        found.take(MOST).map(picture).collect()
    }

    pub fn named(mut self, path: &Path) -> Self {
        if let Self::Kept { name, .. } = &mut self {
            *name = file_name(path);
        }
        self
    }

    /// Whether a click plays it.
    pub fn is_video(&self) -> bool {
        matches!(self, Self::File { path, .. } if crate::views::is_video(path))
    }

    /// What the text of the message calls it.
    pub fn name(&self) -> String {
        match self {
            Self::File { path, .. } => file_name(path),
            Self::Kept { name, .. } => name.clone(),
        }
    }

    /// What to call a file of it, without an extension.
    pub fn stem(&self) -> String {
        let name = self.name().replace(['[', ']', '#'], "");
        let stem = Path::new(&name).file_stem().unwrap_or_default();
        stem.display().to_string()
    }

    /// The file as Claude Code got it. None for a file of its own.
    pub fn bytes(&self) -> Option<Vec<u8>> {
        let Self::Kept {
            log,
            row,
            call,
            index,
            ..
        } = self
        else {
            return None;
        };
        let len = row.end - row.start;
        let mut file = open_no_follow(log).ok()?;
        if len > WINDOW || !file.info().ok()?.is_file() {
            return None;
        }
        file.seek(SeekFrom::Start(row.start)).ok()?;
        let mut text = Vec::new();
        file.take(len).read_to_end(&mut text).ok()?;
        let row: Value = gladterm_control::json::parse(&text).ok()?;
        let image = images(content(&row)?.1, call.as_deref()).nth(*index)?;
        let data = image["source"]["data"].as_str()?;
        BASE64_STANDARD.decode(data).ok()
    }
}
