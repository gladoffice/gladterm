//! The text and the sort value of each column.
use super::{
    Entry,
    data::{byte_size, git::status::Marks},
    display_path,
    facts::{Facts, Orientation, line},
    look::Column,
    msg,
    order::Value,
    stats::{Stat, Stats},
    tr,
};
use std::{path::Path, time::SystemTime};

/// Everything known about an entry without waiting.
pub(super) struct Known<'a> {
    pub entry: &'a Entry,
    pub stat: Option<(&'a Stats, usize)>,
    /// The number of items in a folder.
    pub items: Option<u64>,
    pub marks: Option<&'a Marks>,
}

impl<'a> Known<'a> {
    pub fn row(&self) -> Option<&'a Stat> {
        let (stats, i) = self.stat?;
        stats.rows.get(i)?.as_ref()
    }

    fn extension(&self) -> Option<String> {
        extension(&self.entry.path).filter(|_| !self.entry.is_dir)
    }

    fn time(&self, column: Column) -> Option<SystemTime> {
        let row = self.row()?;
        match column {
            Column::Modified => Some(row.modified),
            Column::Created => row.created,
            Column::Accessed => Some(row.accessed),
            _ => Some(row.changed),
        }
    }

    pub fn text(&self, column: Column) -> Option<String> {
        use Column::*;
        let entry = self.entry;
        match column {
            Size if entry.is_dir => self.items.map(items_text),
            Size => self.row()?.details.size(),
            SizeOnDisk => self.row().map(|r| byte_size(r.on_disk)),
            Modified | Created | Accessed | Changed => self.time(column).map(show_time),
            Type => Some(self.kind()),
            Extension => self.extension(),
            Path => {
                let folder = entry.path.parent()?;
                Some(display_path(folder))
            }
            LinkDestination => {
                let (stats, i) = self.stat?;
                stats.targets.get(&i).map(|path| display_path(path))
            }
            Permissions => self.row().map(|r| r.details.permissions()),
            Owner => self.stat?.0.users.get(&self.row()?.uid).cloned(),
            UserGroup => self.stat?.0.groups.get(&self.row()?.gid).cloned(),
            Git => self.marks.map(git_text),
            HardLinks => self.row().map(|r| r.links.to_string()),
            Inode => Some(entry.inode.to_string()),
            _ => None,
        }
    }

    pub fn kind(&self) -> String {
        if self.entry.is_dir {
            return tr("Folder").into();
        }
        if self.entry.link {
            return tr("Link").into();
        }
        file_type(&self.entry.path)
    }

    pub fn value(&self, column: Column) -> Option<Value> {
        use Column::*;
        match column {
            Name => None,
            Size if self.entry.is_dir => self.items.map(Value::Number),
            Size => self.row()?.details.bytes.map(Value::Number),
            SizeOnDisk => self.row().map(|r| Value::Number(r.on_disk)),
            HardLinks => self.row().map(|r| Value::Number(r.links)),
            Inode => Some(Value::Number(self.entry.inode)),
            Modified | Created | Accessed | Changed => self.time(column).map(Value::Time),
            Permissions => self
                .row()
                .map(|r| Value::Number(u64::from(r.details.mode & 0o7777))),
            _ => self.text(column).map(|t| Value::Text(t.to_lowercase())),
        }
    }
}

fn extension(path: &Path) -> Option<String> {
    Some(path.extension()?.to_string_lossy().into_owned())
}

/// What the name of a file tells.
pub(super) fn file_type(path: &Path) -> String {
    match extension(path).and_then(|name| line(&name)) {
        Some(name) => msg("{} file", &[&name.to_uppercase()]),
        None => tr("File").into(),
    }
}

pub(super) fn dimensions(width: u32, height: u32) -> String {
    format!("{width} × {height}")
}

pub(super) fn items_text(n: u64) -> String {
    if n == 1 {
        tr("1 item").into()
    } else {
        msg("{} items", &[&n])
    }
}

/// With the number of bytes, if the short form rounds it.
pub(super) fn exact_size(bytes: u64) -> String {
    let size = byte_size(bytes);
    if bytes < 1024 {
        size
    } else {
        format!("{size} ({bytes} B)")
    }
}

pub(super) fn git_text(marks: &Marks) -> String {
    let mut words = Vec::new();
    for (set, word) in [
        (marks.conflict, "Conflict"),
        (marks.added, "Added"),
        (marks.modified, "Has changes"),
        (marks.deleted > 0, "Deleted"),
    ] {
        if set {
            words.push(tr(word));
        }
    }
    words.join(", ")
}

/// On the local clock, without seconds.
pub(crate) fn show_time(time: SystemTime) -> String {
    jiff::Timestamp::try_from(time).map_or_else(
        |_| String::new(),
        |t| {
            t.to_zoned(jiff::tz::TimeZone::system())
                .strftime("%Y-%m-%d %H:%M")
                .to_string()
        },
    )
}

pub(super) fn show_duration(time: std::time::Duration) -> String {
    let seconds = time.as_secs_f64().round() as u64;
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

pub(super) fn fact_text(column: Column, facts: &Facts) -> Option<String> {
    use Column::*;
    match column {
        Tags => (!facts.tags.is_empty()).then(|| facts.tags.join(", ")),
        DownloadedFrom => facts.downloaded_from.clone(),
        Title => facts.title.clone(),
        Author => facts.author.clone(),
        PageCount => facts.pages.map(|n| n.to_string()),
        WordCount => facts.words.map(|n| n.to_string()),
        LineCount => facts.lines.map(|n| n.to_string()),
        DatePhotographed => facts
            .photographed
            .map(|t| t.strftime("%Y-%m-%d %H:%M").to_string()),
        Dimensions => Some(dimensions(facts.width?, facts.height?)),
        Width => facts.width.map(|n| n.to_string()),
        Height => facts.height.map(|n| n.to_string()),
        Orientation => facts.orientation().map(|o| {
            let name = match o {
                self::Orientation::Landscape => tr("Landscape"),
                self::Orientation::Portrait => tr("Portrait"),
                self::Orientation::Square => tr("Square"),
            };
            name.into()
        }),
        Artist => facts.artist.clone(),
        Album => facts.album.clone(),
        Genre => facts.genre.clone(),
        Track => facts.track.map(|n| n.to_string()),
        ReleaseYear => facts.year.map(|n| n.to_string()),
        Duration => facts.duration.map(show_duration),
        Bitrate => facts.bitrate.map(|n| format!("{} kbit/s", n / 1000)),
        AspectRatio => facts.aspect_ratio.map(|(w, h)| format!("{w}:{h}")),
        FrameRate => facts.frame_rate.map(|n| {
            let text = format!("{n:.2}");
            format!("{} fps", text.trim_end_matches('0').trim_end_matches('.'))
        }),
        _ => None,
    }
}

pub(super) fn fact_value(column: Column, facts: &Facts) -> Option<Value> {
    use Column::*;
    let number = match column {
        PageCount => facts.pages?.into(),
        WordCount => facts.words? as u64,
        LineCount => facts.lines? as u64,
        Dimensions => u64::from(facts.width?) * u64::from(facts.height?),
        Width => facts.width?.into(),
        Height => facts.height?.into(),
        Track => facts.track?.into(),
        ReleaseYear => facts.year?.into(),
        Duration => facts.duration?.as_millis() as u64,
        Bitrate => facts.bitrate?,
        FrameRate => (facts.frame_rate? * 1000.) as u64,
        AspectRatio => {
            let (width, height) = facts.aspect_ratio?;
            u64::from(width) * 1000 / u64::from(height.max(1))
        }
        _ => return fact_text(column, facts).map(|t| Value::Text(t.to_lowercase())),
    };
    Some(Value::Number(number))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn facts_show_units_and_sort_by_value() {
        let facts = Facts {
            width: Some(1920),
            height: Some(1080),
            duration: Some(std::time::Duration::from_millis(3_725_400)),
            bitrate: Some(320_000),
            frame_rate: Some(29.97),
            aspect_ratio: Some((16, 9)),
            title: Some("Example".into()),
            ..Default::default()
        };
        for (column, text) in [
            (Column::Dimensions, "1920 × 1080"),
            (Column::Duration, "1:02:05"),
            (Column::Bitrate, "320 kbit/s"),
            (Column::FrameRate, "29.97 fps"),
            (Column::AspectRatio, "16:9"),
        ] {
            assert_eq!(fact_text(column, &facts).as_deref(), Some(text));
        }
        assert_eq!(fact_text(Column::Artist, &facts), None);
        assert_eq!(
            fact_value(Column::Title, &facts),
            Some(Value::Text("example".into()))
        );
        assert_eq!(fact_value(Column::Width, &facts), Some(Value::Number(1920)));
    }
}
