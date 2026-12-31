//! Types of arguments and results.
use crate::Direction;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use unicode_width::UnicodeWidthStr;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Flag,
    Integer {
        min: i64,
        max: u64,
    },
    Number {
        max: f64,
    },
    Text,
    /// Relative to the caller's directory. The launcher makes it absolute.
    Path,
    /// `--name-stdin`. The launcher reads it, because other programs see its
    /// command line.
    Secret,
    Choice(&'static [&'static str]),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Required,
    Optional,
    Flag,
    Many,
}

/// A type that an argument can have.
pub trait Value {
    const KIND: Kind;
    const SHAPE: Shape = Shape::Required;
}

macro_rules! integers {
    ($($ty:ty),+) => {
        $(impl Value for $ty {
            const KIND: Kind = Kind::Integer { min: <$ty>::MIN as i64, max: <$ty>::MAX as u64 };
        })+
    };
}
integers!(u8, u16, u32, u64, usize, i32, i64);

impl Value for f32 {
    const KIND: Kind = Kind::Number {
        max: f32::MAX as f64,
    };
}
impl Value for f64 {
    const KIND: Kind = Kind::Number { max: f64::MAX };
}
impl Value for String {
    const KIND: Kind = Kind::Text;
}
impl Value for FilePath {
    const KIND: Kind = Kind::Path;
}
impl Value for Secret {
    const KIND: Kind = Kind::Secret;
}

impl Value for bool {
    const KIND: Kind = Kind::Flag;
    const SHAPE: Shape = Shape::Flag;
}

impl<T: Value> Value for Option<T> {
    const KIND: Kind = T::KIND;
    const SHAPE: Shape = Shape::Optional;
}

impl<T: Value> Value for Vec<T> {
    const KIND: Kind = T::KIND;
    const SHAPE: Shape = Shape::Many;
}

impl Value for Direction {
    const KIND: Kind = Kind::Choice(&["left", "right", "up", "down"]);
}

/// An absolute path.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct FilePath(pub String);

/// Text that never appears in a question, a message or a log.
#[derive(Clone, PartialEq, Eq, Deserialize)]
#[serde(transparent)]
pub struct Secret(pub String);

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secret")
    }
}

/// The JSON fields of a record and what they mean. `record!` implements it.
pub trait Fields {
    const FIELDS: &'static [(&'static str, &'static str)];
}

/// The result of a command: JSON fields and a text for people.
pub trait Reply: Fields + Serialize + DeserializeOwned {
    fn text(&self) -> String;
    /// What went wrong although there is a result. It follows the result on
    /// standard error, and the exit code is 1.
    fn problem(&self) -> Option<String> {
        None
    }
}

/// A command that prints nothing. JSON is `null`.
#[derive(Debug, Serialize, Deserialize)]
pub struct Nothing;

impl Fields for Nothing {
    const FIELDS: &'static [(&'static str, &'static str)] = &[];
}

impl Reply for Nothing {
    fn text(&self) -> String {
        String::new()
    }
}

/// Columns separated by at least two spaces. The last one keeps its length.
pub fn table<const N: usize>(
    head: [&str; N],
    rows: impl IntoIterator<Item = [String; N]>,
) -> String {
    let mut lines = vec![head.map(str::to_owned)];
    // A title can contain anything. Keep it on its line.
    lines.extend(rows.into_iter().map(|row| {
        row.map(|cell| {
            if cell.is_empty() {
                "-".to_owned()
            } else {
                // Quotes are harmless, so do not mark them.
                let cell = cell.escape_debug().to_string();
                cell.replace("\\'", "'").replace("\\\"", "\"")
            }
        })
    }));
    let width: [usize; N] =
        std::array::from_fn(|i| lines.iter().map(|row| row[i].width()).max().unwrap());
    let rows = lines.iter().map(|row| {
        let mut line = String::new();
        for (cell, width) in row.iter().zip(width) {
            line.push_str(cell);
            line.extend(std::iter::repeat_n(' ', width + 2 - cell.width()));
        }
        line.truncate(line.trim_end().len());
        line
    });
    rows.collect::<Vec<_>>().join("\n")
}
