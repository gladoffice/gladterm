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
    /// A file that the agent sent, as it was then.
    File { path: PathBuf, modified: SystemTime },
    /// One that the user added to a message. This row of the transcript has it.
    Pasted {
        log: Arc<Path>,
        row: Range<u64>,
        index: usize,
        number: u64,
    },
}

fn images(content: &Value) -> impl Iterator<Item = &Value> {
    let blocks = content.as_array().into_iter().flatten();
    blocks.filter(|block| block["type"] == "image")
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
    (0..images(content).take(MOST).count())
        .map(number)
        .collect()
}

pub(super) fn label(number: u64) -> String {
    format!("[Image #{number}]")
}

impl Picture {
    pub(super) fn pasted(numbers: Vec<u64>, log: &Arc<Path>, row: &Range<u64>) -> Vec<Self> {
        let picture = |(index, number)| Self::Pasted {
            log: log.clone(),
            row: row.clone(),
            index,
            number,
        };
        numbers.into_iter().enumerate().map(picture).collect()
    }

    /// What the text of the message calls it.
    pub fn name(&self) -> String {
        match self {
            Self::File { path, .. } => {
                crate::views::display_path(Path::new(path.file_name().unwrap_or_default()))
            }
            Self::Pasted { number, .. } => label(*number),
        }
    }

    /// The file as Claude Code got it. None for a file of its own.
    pub fn bytes(&self) -> Option<Vec<u8>> {
        let Self::Pasted {
            log, row, index, ..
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
        let image = images(content(&row)?.1).nth(*index)?;
        let data = image["source"]["data"].as_str()?;
        BASE64_STANDARD.decode(data).ok()
    }
}
