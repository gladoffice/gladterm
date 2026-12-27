//! How a Files pane shows its folder. Each pane has its own copy. The last
//! change becomes the default for new panes.
use super::facts::Group;
use serde::{Deserialize, Deserializer, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Mode {
    Icons,
    #[default]
    List,
    Details,
}

impl Mode {
    pub const ALL: [Self; 3] = [Self::Icons, Self::List, Self::Details];

    pub fn label(self) -> &'static str {
        match self {
            Self::Icons => "Icon view",
            Self::List => "List view",
            Self::Details => "Detail view",
        }
    }

    pub fn icon(self) -> gpui::Div {
        match self {
            Self::Icons => crate::icon!("layout-grid", 16.),
            Self::List => crate::icon!("list-tree", 16.),
            Self::Details => crate::icon!("table-properties", 16.),
        }
    }
}

/// What has to be read before a column can show or sort its values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Source {
    Entry,
    Stat,
    Git,
    /// The contents of the file. The first group that knows a value counts.
    Facts(&'static [Group]),
}

macro_rules! columns {
    ($($group:literal { $($name:ident $title:literal $source:tt $width:literal $($right:ident)?,)+ })+) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(rename_all = "snake_case")]
        pub(crate) enum Column { $($($name,)+)+ }

        impl Column {
            pub(super) const GROUPS: &[(&str, &[Self])] = &[$(($group, &[$(Self::$name,)+]),)+];

            /// Windows has no owner, group or mode that Files could show.
            pub(super) fn exists(self) -> bool {
                cfg!(unix) || !matches!(self, Self::Permissions | Self::Owner | Self::UserGroup)
            }

            pub(super) fn title(self) -> &'static str {
                match self { $($(Self::$name => $title,)+)+ }
            }

            pub(super) fn source(self) -> Source {
                match self { $($(Self::$name => columns!(@source $source),)+)+ }
            }

            pub(super) fn width(self) -> u16 {
                match self { $($(Self::$name => $width,)+)+ }
            }

            /// Numbers line up at their last digit.
            pub(super) fn right(self) -> bool {
                match self { $($(Self::$name => columns!(@ $($right)?),)+)+ }
            }
        }
    };
    (@) => { false };
    (@ right) => { true };
    (@source [$($kind:ident)+]) => { Source::Facts(&[$(Group::$kind),+]) };
    (@source $source:ident) => { Source::$source };
}

columns! {
    "General" {
        Name "Name" Entry 170,
        Size "Size" Stat 84 right,
        Modified "Modified" Stat 150,
        Created "Created" Stat 150,
        Accessed "Accessed" Stat 150,
        Changed "Changed" Stat 150,
        Type "Type" Entry 100,
        Extension "File extension" Entry 100,
        Path "Path" Entry 220,
        LinkDestination "Link destination" Stat 200,
        Permissions "Permissions" Stat 140,
        Owner "Owner" Stat 90,
        UserGroup "User group" Stat 90,
        Git "Git status" Git 100,
        SizeOnDisk "Size on disk" Stat 100 right,
        HardLinks "Hard links" Stat 84 right,
        Inode "Inode" Entry 100 right,
        Tags "Tags" [Attributes] 120,
        DownloadedFrom "Downloaded from" [Attributes] 220,
    }
    "Document" {
        Title "Title" [Document Media] 180,
        Author "Author" [Document] 130,
        PageCount "Page count" [Document] 90 right,
        WordCount "Word count" [Text] 90 right,
        LineCount "Line count" [Text] 90 right,
    }
    "Image" {
        DatePhotographed "Date photographed" [Picture] 150,
        Dimensions "Dimensions" [Picture Media] 110,
        Width "Width" [Picture Media] 80 right,
        Height "Height" [Picture Media] 80 right,
        Orientation "Orientation" [Picture Media] 100,
    }
    "Audio and video" {
        Artist "Artist" [Media] 130,
        Album "Album" [Media] 130,
        Genre "Genre" [Media] 100,
        Track "Track number" [Media] 110 right,
        ReleaseYear "Release year" [Media] 100 right,
        Duration "Duration" [Media] 90 right,
        Bitrate "Bitrate" [Media] 90 right,
        AspectRatio "Aspect ratio" [Media] 100 right,
        FrameRate "Frame rate" [Media] 90 right,
    }
}

/// The part of a look that decides which entries to show and in what order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Order {
    pub key: Column,
    pub descending: bool,
    pub folders_first: bool,
    pub hidden: bool,
    pub ignored: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Look {
    pub mode: Mode,
    pub sort: Column,
    pub descending: bool,
    pub folders_first: bool,
    pub hidden: bool,
    /// Also entries that Git ignores.
    pub ignored: bool,
    #[serde(deserialize_with = "icon_size")]
    pub icon_size: u16,
    pub name_width: u16,
    /// The columns after the name, with their widths.
    pub columns: Vec<(Column, u16)>,
}

/// People can edit the settings file.
fn icon_size<'de, D: Deserializer<'de>>(size: D) -> Result<u16, D::Error> {
    let [min, .., max] = Look::ICONS;
    Ok(u64::deserialize(size)?.clamp(min.into(), max.into()) as u16)
}

impl Default for Look {
    fn default() -> Self {
        Self {
            mode: Mode::List,
            sort: Column::Name,
            descending: false,
            folders_first: true,
            hidden: true,
            ignored: true,
            icon_size: 64,
            name_width: Column::Name.width(),
            columns: Self::columns(),
        }
    }
}

impl Look {
    pub const ICONS: [u16; 6] = [48, 64, 96, 128, 192, 256];
    pub const MIN_WIDTH: u16 = 40;

    pub fn zoom(&mut self, up: bool) {
        let next = if up {
            Self::ICONS.into_iter().find(|size| *size > self.icon_size)
        } else {
            Self::ICONS.into_iter().rfind(|size| *size < self.icon_size)
        };
        self.icon_size = next.unwrap_or(self.icon_size);
    }

    pub fn columns() -> Vec<(Column, u16)> {
        [Column::Size, Column::Modified]
            .map(|c| (c, c.width()))
            .into()
    }

    pub(super) fn order(&self) -> Order {
        Order {
            key: self.sort,
            descending: self.descending,
            folders_first: self.folders_first,
            hidden: self.hidden,
            ignored: self.ignored,
        }
    }

    pub fn shows(&self, column: Column) -> bool {
        column == Column::Name || self.columns.iter().any(|(c, _)| *c == column)
    }

    /// Hidden columns come back at the end with their usual width.
    pub fn toggle(&mut self, column: Column) {
        if self.shows(column) {
            self.columns.retain(|(c, _)| *c != column);
        } else {
            self.columns.push((column, column.width()));
        }
    }

    pub fn move_before(&mut self, column: Column, target: Column) {
        let Some(from) = self.columns.iter().position(|(c, _)| *c == column) else {
            return;
        };
        let to = self.columns.iter().position(|(c, _)| *c == target);
        let moved = self.columns.remove(from);
        // The name stays first, so a drop there means the next place.
        self.columns.insert(to.unwrap_or(0), moved);
    }

    pub fn resize(&mut self, column: Column, width: u16) {
        let width = width.clamp(Self::MIN_WIDTH, 2000);
        if column == Column::Name {
            self.name_width = width;
        } else if let Some((_, w)) = self.columns.iter_mut().find(|(c, _)| *c == column) {
            *w = width;
        }
    }

    /// Start with ascending order. The same column again turns the order around.
    pub fn sort_by(&mut self, column: Column) {
        self.descending = self.sort == column && !self.descending;
        self.sort = column;
    }

    /// Icons need the time of a file to notice an outdated preview.
    pub(super) fn needs_stats(&self) -> bool {
        let read = |c: Column| matches!(c.source(), Source::Stat | Source::Facts(_));
        match self.mode {
            Mode::Icons => true,
            Mode::List => read(self.sort),
            Mode::Details => read(self.sort) || self.columns.iter().any(|(c, _)| read(*c)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plain_list_reads_nothing_and_old_settings_keep_working() {
        let look: Look = serde_json::from_str("{}").unwrap();
        assert_eq!(look, Look::default());
        assert!(!look.needs_stats());
        for (size, limited) in [(0, 48), (100, 100), (70_000, 256)] {
            let look = format!(r#"{{"icon_size":{size}}}"#);
            let look: Look = serde_json::from_str(&look).unwrap();
            assert_eq!(look.icon_size, limited);
        }
        let details = r#"{"mode":"details","columns":[["type",90]]}"#;
        let mut look: Look = serde_json::from_str(details).unwrap();
        assert!(!look.needs_stats());
        look.toggle(Column::Size);
        assert!(look.needs_stats());
        look.move_before(Column::Size, Column::Type);
        assert_eq!(look.columns, [(Column::Size, 84), (Column::Type, 90)]);
        look.move_before(Column::Type, Column::Name);
        assert_eq!(look.columns[0].0, Column::Type);
    }

    #[test]
    fn a_title_sorts_up_then_down_then_up_again() {
        let mut look = Look::default();
        for (column, descending) in [
            (Column::Size, false),
            (Column::Size, true),
            (Column::Size, false),
            (Column::Size, true),
            (Column::Name, false),
        ] {
            look.sort_by(column);
            assert_eq!((look.sort, look.descending), (column, descending));
        }
    }
}
