//! `gladterm file`
use super::{FilePath, Nothing, Reply, Secret, values::table};

choices! {
    pub enum OnOff {
        On "on",
        Off "off",
    }
}

impl OnOff {
    pub fn on(self) -> bool {
        self == Self::On
    }
}

choices! {
    pub enum ViewMode {
        Icons "icons",
        List "list",
        Details "details",
    }
}

choices! {
    pub enum Order {
        Ascending "ascending",
        Descending "descending",
    }
}

choices! {
    pub enum FilesFollow {
        Fixed "fixed",
        Active "active",
        Session "session",
    }
}

choices! {
    pub enum ArchiveFormat {
        Zip "zip",
        SevenZip "7z",
        TarGz "tar.gz",
        TarXz "tar.xz",
        TarZst "tar.zst",
    }
}

choices! {
    pub enum CompressionLevel {
        Fast "fast",
        Normal "normal",
        Smallest "smallest",
    }
}

choices! {
    pub enum Step {
        Back "back",
        Forward "forward",
        Up "up",
    }
}

record! {
    pub struct ColumnInfo {
        /// Name for --sort and --columns
        pub column: String,
        /// Title in the window
        pub title: String,
        /// Usual width in pixels
        pub width: u16,
    }
}

record! {
    pub struct Columns {
        /// One entry per column: column, title, width
        pub columns: Vec<ColumnInfo>,
    }
}

impl Reply for Columns {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        table(
            ["COLUMN", "WIDTH", "TITLE"],
            self.columns
                .iter()
                .map(|c| [c.column.clone(), c.width.to_string(), c.title.clone()]),
        )
    }
}

record! {
    pub struct ColumnWidth {
        /// Name of the column
        pub column: String,
        /// Width in pixels
        pub width: u16,
    }
}

record! {
    /// One Files view.
    #[derive(Default)]
    pub struct FilesView {
        /// Number of the view, for --view
        pub view: u64,
        /// Tab with the view, from 1
        pub tab: Option<usize>,
        /// Dock with the view: left, right or bottom
        pub dock: Option<String>,
        /// Whether the view is on the screen. A hidden view loads when it is shown
        pub visible: bool,
        /// Whether folders are still loading
        pub loading: bool,
        /// Folder of the view
        pub folder: String,
        /// What the folder follows: fixed, active, session or closed
        pub follow: String,
        /// The followed session
        pub session: Option<u64>,
        /// icons, list or details
        pub mode: String,
        /// Column that orders the entries
        pub sort: String,
        /// ascending or descending
        pub order: String,
        /// Whether folders come first
        pub folders_first: bool,
        /// Whether hidden files are listed
        pub hidden: bool,
        /// Size of the icons in pixels
        pub icon_size: u16,
        /// Columns of the detail view: column, width
        pub columns: Vec<ColumnWidth>,
        /// Only names with this text are listed
        pub filter: String,
        /// The selected entries
        pub selected: Vec<String>,
        /// The open folders inside the folder of the view
        pub expanded: Vec<String>,
        /// Number of the Editor view that opens files. Without it, the most recent one
        pub editor: Option<u64>,
        /// Message in the view
        pub notice: Option<String>,
    }
}

/// Where a view is, for people.
pub(super) fn place(tab: Option<usize>, dock: Option<&str>, visible: bool) -> String {
    let place = match (tab, dock) {
        (Some(tab), _) => format!("tab {tab}"),
        (_, Some(dock)) => format!("{dock} dock"),
        _ => String::new(),
    };
    if visible {
        place
    } else {
        format!("{place}, hidden")
    }
}

impl FilesView {
    fn lines(&self) -> String {
        let mut text = format!(
            "View {}, {}: {}\n  {} view, sorted by {}, {}{}{}",
            self.view,
            place(self.tab, self.dock.as_deref(), self.visible),
            self.folder.escape_debug(),
            self.mode,
            self.sort,
            self.order,
            if self.hidden { "" } else { ", no hidden files" },
            if self.loading { ", loading" } else { "" },
        );
        let mut line = |name: &str, value: &str| {
            text.push_str(&format!("\n  {name}: {}", value.escape_debug()));
        };
        match self.session {
            Some(session) => line("Follows", &format!("session {session}")),
            None if self.follow != "fixed" => line("Follows", &self.follow),
            None => {}
        }
        if !self.filter.is_empty() {
            line("Filter", &self.filter);
        }
        for path in &self.selected {
            line("Selected", path);
        }
        if let Some(notice) = &self.notice {
            line("Notice", notice);
        }
        text
    }
}

impl Reply for FilesView {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        self.lines()
    }
}

record! {
    pub struct FilesViews {
        /// Number of the window
        pub window: u64,
        /// One entry per Files view, as in `file folder`
        pub views: Vec<FilesView>,
    }
}

impl Reply for FilesViews {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        let views: Vec<_> = self.views.iter().map(FilesView::lines).collect();
        views.join("\n")
    }
}

record! {
    pub struct EntryInfo {
        /// Absolute path
        pub path: String,
        /// file, folder or link
        pub kind: String,
        /// Folders between the entry and the folder of the view
        pub depth: usize,
        /// Whether the folder is open
        pub expanded: bool,
        /// Whether the entry is selected
        pub selected: bool,
    }
}

record! {
    pub struct Entries {
        /// Number of the view
        pub view: u64,
        /// Folder of the view
        pub folder: String,
        /// Number of listed entries
        pub total: usize,
        /// Entries in the order of the view: path, kind, depth, expanded, selected
        pub entries: Vec<EntryInfo>,
        /// Value of --from for the entries that follow
        pub next: Option<usize>,
    }
}

impl Reply for Entries {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        let mut lines = Vec::new();
        for entry in &self.entries {
            let name = entry.path.rsplit(std::path::is_separator).next().unwrap_or_default();
            lines.push(format!(
                "{} {}{}{}",
                if entry.selected { "*" } else { " " },
                "  ".repeat(entry.depth),
                name.escape_debug(),
                if entry.kind == "folder" { "/" } else { "" },
            ));
        }
        if let Some(next) = self.next {
            lines.push(format!(
                "{} entries in total. Continue with --from {next}.",
                self.total
            ));
        }
        lines.join("\n")
    }
}

record! {
    pub struct Opened {
        /// Number of the Editor or Files view
        pub view: u64,
        /// editor or files
        pub kind: String,
        /// The opened path. Links are resolved
        pub path: String,
        /// False if the file waits in a tab behind the document that somebody edits
        pub current: bool,
        /// Whether the view is on the screen
        pub visible: bool,
    }
}

impl Reply for Opened {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        format!(
            "Opened {} in {} view {}{}.",
            self.path.escape_debug(),
            if self.kind == "files" {
                "Files"
            } else {
                "Editor"
            },
            self.view,
            if !self.current {
                ", behind the document in use"
            } else if !self.visible {
                ", which is hidden"
            } else {
                ""
            },
        )
    }
}

record! {
    pub struct Changed {
        /// Where the item was
        pub path: String,
        /// Where it is now, or its copy. None in the trash
        pub to: Option<String>,
    }
}

record! {
    pub struct Changes {
        /// One entry per finished item: path, to
        pub changes: Vec<Changed>,
        /// A file that changed during its copy
        pub warning: Option<String>,
    }
}

impl Reply for Changes {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        let mut lines: Vec<_> = self
            .changes
            .iter()
            .map(|c| match &c.to {
                Some(to) => format!("{} -> {}", c.path.escape_debug(), to.escape_debug()),
                None => format!("{} -> Trash", c.path.escape_debug()),
            })
            .collect();
        lines.extend(self.warning.clone());
        lines.join("\n")
    }
}

record! {
    pub struct Made {
        /// The new files and folders
        pub paths: Vec<String>,
        /// Links and devices from an archive that could reach files outside of the folder, and names that Windows does not allow
        pub left_out: Vec<String>,
    }
}

impl Reply for Made {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        let made = self.paths.iter().map(|path| path.escape_debug().to_string());
        let left_out = self.left_out.iter().map(|path| {
            format!("Left out {}.", path.escape_debug())
        });
        made.chain(left_out).collect::<Vec<_>>().join("\n")
    }
}

record! {
    pub struct Property {
        /// Title of the section in the window, empty from a window of an older version
        #[serde(default)]
        pub section: String,
        /// Name of a column as in `file columns`, or a name of the same form
        pub column: String,
        /// Title in the window
        pub title: String,
        /// Text as in the window
        pub value: String,
    }
}

record! {
    pub struct Properties {
        /// The path
        pub path: String,
        /// One entry per property: section, column, title, value
        pub properties: Vec<Property>,
    }
}

impl Reply for Properties {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        let rows = self.properties.iter();
        table(
            ["PROPERTY", "VALUE"],
            rows.map(|p| [p.title.clone(), p.value.clone()]),
        )
    }
}

commands! {
    "file" "Open files and folders, and control the Files view.";
    window {
        /// Open a file in the Editor or a folder in Files.
        ///
        /// Reuses the most recent view of the window or adds one. Nothing gets the keyboard
        /// without --focus. If somebody is editing in that Editor, the file opens in a tab behind.
        Open "open" Layout on Window focus -> Opened, covers [
            "menu.files.Open", "menu.folder.Folder"
        ] {
            /// File or folder.
            path: FilePath = "PATH",
            /// Line, from 1.
            line: Option<usize> = "--line N",
            /// Column in characters, from 1.
            column: Option<usize> = "--column N",
            /// Keep the tab. Otherwise the next opened file takes its place.
            keep: bool = "--keep",
            /// Number of an Editor view, or of a Files view for a folder.
            view: Option<u64> = "--view N",
        }
        /// Show the Files view, or select a file in it.
        ///
        /// Opens the folders above the file. A file elsewhere changes the folder of the view.
        Show "show" Layout on Window focus -> FilesView, covers [
            "view.files", "menu.files.Show"
        ] {
            /// File or folder to select.
            path: Option<FilePath> = "PATH",
            /// Number of a Files view.
            view: Option<u64> = "--view N",
        }
        /// Open with the default application of the desktop.
        Launch "launch" Input on Window -> Nothing, covers [
            "menu.files.External", "menu.files.Default", "menu.files.Reveal", "menu.files.Containing"
        ] {
            /// File or folder.
            path: FilePath = "PATH",
            /// Open the folder that contains it instead.
            containing: bool = "--containing",
        }
        /// List the Files views of a window with their state.
        Views "views" Layout on Window -> FilesViews, covers [] {}
        /// Go to a folder in the Files view.
        ///
        /// The view then stays at this folder. To follow a terminal again, use file follow.
        Folder "folder" Layout on Window -> FilesView, covers [] {
            /// Folder.
            path: Option<FilePath> = "PATH",
            /// Go back, forward or to the parent folder instead.
            go: Option<Step> = "--go WHERE",
            /// Number of a Files view.
            view: Option<u64> = "--view N",
        }
        /// Choose what the folder of the Files view follows.
        Follow "follow" Layout on Window -> FilesView, covers ["menu.folder.Follow"] {
            /// Nothing, the active terminal or one session.
            follow: FilesFollow = "WHAT",
            /// The session, for WHAT session.
            session: Option<u64> = "--session N",
            /// Number of a Files view.
            view: Option<u64> = "--view N",
        }
        /// Change how the Files view shows its folder.
        ///
        /// New Files views start with the last choice, as in the window.
        Set "set" Layout on Window -> FilesView, covers [
            "menu.files.Mode", "menu.files.Sort", "menu.files.Descending",
            "menu.files.FoldersFirst", "menu.files.Hidden", "menu.files.Column",
            "menu.files.DefaultColumns", "menu.files.Filter", "menu.files.Editor",
            "files.icons", "files.list", "files.details", "files.hidden"
        ] {
            /// View mode.
            mode: Option<ViewMode> = "--mode MODE",
            /// Column that orders the entries, from file columns.
            sort: Option<String> = "--sort COLUMN",
            /// Direction. A new --sort column starts ascending.
            order: Option<Order> = "--order ORDER",
            /// List folders before files.
            folders_first: Option<OnOff> = "--folders-first ON",
            /// List hidden files.
            hidden: Option<OnOff> = "--hidden ON",
            /// Icons: 48, 64, 96, 128, 192 or 256 pixels.
            icon_size: Option<u16> = "--icon-size N",
            /// Columns of the detail view in order, such as size:90,modified, or default. name:200 sets the width of the names.
            columns: Option<String> = "--columns LIST",
            /// List only names with this text. Empty text lists all.
            filter: Option<String> = "--filter TEXT",
            /// Editor view that opens files, or recent for the last used one.
            editor: Option<String> = "--editor N",
            /// Number of a Files view.
            view: Option<u64> = "--view N",
        }
        /// List the columns for --sort and --columns.
        Columns "columns" Layout on Window -> Columns, covers [] {}
        /// List what the Files view shows, in its order.
        Entries "entries" Layout on Window -> Entries, covers [] {
            /// First entry, from 0.
            from: Option<usize> = "--from N",
            /// Most entries to print, 200 by default and at most 5000.
            limit: Option<usize> = "--limit N",
            /// Number of a Files view.
            view: Option<u64> = "--view N",
        }
        /// Open a folder inside the Files view.
        Expand "expand" Layout on Window -> FilesView, covers [] {
            /// Folder below the folder of the view.
            path: FilePath = "PATH",
            /// Number of a Files view.
            view: Option<u64> = "--view N",
        }
        /// Close a folder inside the Files view, or all of them.
        Collapse "collapse" Layout on Window -> FilesView, covers [] {
            /// Folder. Without it, close all.
            path: Option<FilePath> = "PATH",
            /// Number of a Files view.
            view: Option<u64> = "--view N",
        }
        /// Select listed entries in the Files view.
        ///
        /// Without paths and --all, nothing is selected afterwards.
        Select "select" Layout on Window -> FilesView, covers [] {
            /// Select all listed entries.
            all: bool = "--all",
            /// Number of a Files view.
            view: Option<u64> = "--view N",
            /// Entries.
            paths: Vec<FilePath> = "PATH ...",
        }
        /// Read the folders of the Files view again.
        Refresh "refresh" Layout on Window -> FilesView, covers [] {
            /// Number of a Files view.
            view: Option<u64> = "--view N",
        }
        /// Print the properties of a file or folder.
        ///
        /// Includes what the contents tell, such as the camera of a photo. Properties
        /// without a value are left out.
        Properties "properties" Layout on Window -> Properties, covers ["menu.files.Properties"] {
            /// File or folder.
            path: FilePath = "PATH",
            /// Also add up the contents of a folder. This can take long.
            total: bool = "--total",
            /// Also read a whole file for its SHA-256 checksum.
            checksum: bool = "--checksum",
        }
        /// Rename a file or folder. Open documents follow, with their unsaved edits.
        ///
        /// Never replaces another file.
        Rename "rename" Input on Window -> Changes, covers ["menu.files.Rename"] {
            /// Also change standard folders of the home directory, such as Documents or .config.
            standard_folders: bool = "--standard-folders",
            /// File or folder.
            path: FilePath = "PATH",
            /// New name without slashes.
            name: String = "NAME",
        }
        /// Move files and folders into a folder. Open documents follow.
        ///
        /// Never replaces another file. Refused while a moved file has unsaved edits,
        /// and for a standard folder without --standard-folders. A shown Files view
        /// offers Undo, unless it still offers to undo an earlier move.
        Move "move" Input on Window -> Changes, covers ["menu.files.Move"] {
            /// Also change standard folders of the home directory, such as Documents or .config.
            standard_folders: bool = "--standard-folders",
            /// Destination folder.
            to: FilePath = "--to FOLDER",
            /// Files and folders.
            paths: Vec<FilePath> = "PATH ...",
        }
        /// Copy files and folders into a folder. Never replaces another file.
        ///
        /// Copies what is on disk, without unsaved edits.
        Copy "copy" Input on Window -> Changes, covers ["menu.files.Store", "menu.files.Paste"] {
            /// Destination folder.
            to: FilePath = "--to FOLDER",
            /// Files and folders.
            paths: Vec<FilePath> = "PATH ...",
        }
        /// Copy files and folders beside themselves under a free name.
        Duplicate "duplicate" Input on Window -> Changes, covers ["menu.files.Duplicate"] {
            /// Files and folders.
            paths: Vec<FilePath> = "PATH ...",
        }
        /// Extract an archive. Never replaces another file: a taken name gets a number.
        ///
        /// Makes a folder with the name of the archive beside it, unless --to or --here
        /// is given. Waits for the end and prints what it made. Ending the command cancels it.
        Extract "extract" Input on Window -> Made, covers ["menu.files.Extract"] {
            /// Put the contents into this folder.
            to: Option<FilePath> = "--to FOLDER",
            /// Put the contents beside the archive.
            here: bool = "--here",
            /// Read the password from the first line of the standard input.
            password: Option<Secret> = "--password-stdin",
            /// ZIP, 7z, RAR, tar or one compressed file.
            archive: FilePath = "ARCHIVE",
        }
        /// Compress files and folders into a new archive. Never replaces another file.
        ///
        /// The archive goes beside the items, or into the folder that contains all of them.
        /// Waits for the end and prints its path. Ending the command cancels it.
        Compress "compress" Input on Window -> Made, covers ["menu.files.Compress"] {
            /// Name without extension. By default that of the only item, or of the folder.
            name: Option<String> = "--name NAME",
            /// Format, zip by default. tar.zst needs the program zstd.
            format: Option<ArchiveFormat> = "--format FORMAT",
            /// How hard to compress, normal by default.
            level: Option<CompressionLevel> = "--level LEVEL",
            /// Encrypt a zip or 7z archive with the first line of the standard input.
            password: Option<Secret> = "--password-stdin",
            /// Also encrypt the names in a 7z archive with a password.
            hide_names: bool = "--hide-names",
            /// Files and folders.
            paths: Vec<FilePath> = "PATH ...",
        }
        /// Move files and folders to the trash of the desktop, where they can be restored.
        ///
        /// Refused while one of the files has unsaved edits, and for a standard
        /// folder without --standard-folders.
        Trash "trash" Manage on Window -> Changes, covers ["menu.files.Trash"] {
            /// Also change standard folders of the home directory, such as Documents or .config.
            standard_folders: bool = "--standard-folders",
            /// Files and folders.
            paths: Vec<FilePath> = "PATH ...",
        }
    }
    service {}
    launcher {}
}

#[cfg(test)]
mod tests {
    use super::super::{Code, WindowRequest, find, parse};
    use super::*;

    fn request(command: &str, words: &[&str]) -> Result<InWindow, Code> {
        let words: Vec<_> = words.iter().map(|word| word.to_string()).collect();
        let call = parse(find(command).unwrap(), &words)
            .map_err(|e| e.code)?
            .call;
        match WindowRequest::new(&call).map_err(|e| e.code)? {
            WindowRequest::File(request) => Ok(request),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_file_opens_at_a_line_and_paths_become_absolute() {
        let file = crate::native("/tmp/a b.rs");
        let InWindow::Open {
            path,
            line,
            view,
            keep,
            ..
        } = request("file open", &[&file, "--line", "7", "--keep"]).unwrap()
        else {
            panic!()
        };
        assert_eq!(
            (path.0.as_str(), line, view, keep),
            (file.as_str(), Some(7), None, true)
        );
        let InWindow::Launch { path, .. } = request("file launch", &["a"]).unwrap() else {
            panic!()
        };
        assert!(std::path::Path::new(&path.0).is_absolute());
        assert_eq!(request("file open", &[]).unwrap_err(), Code::Usage);
        assert_eq!(
            request("file open", &["a", "--line", "-1"]).unwrap_err(),
            Code::Usage
        );
    }

    #[test]
    fn a_password_never_appears_in_a_command_line_or_question() {
        let words = ["a.zip", "--password-stdin"].map(String::from);
        let mut call = parse(find("file extract").unwrap(), &words).unwrap().call;
        // The launcher has not read it yet.
        assert_eq!(WindowRequest::new(&call).unwrap_err().code, Code::Usage);
        for secret in call.secrets() {
            *secret = "pass word".into();
        }
        let read = WindowRequest::new(&call).unwrap();
        let WindowRequest::File(InWindow::Extract { password, .. }) = &read else {
            panic!("{read:?}")
        };
        assert_eq!(password.as_ref().unwrap().0, "pass word");
        for text in [call.line(), format!("{read:?}")] {
            assert!(!text.contains("pass word"), "{text}");
        }
        assert!(call.line().contains("--password-stdin"));
        assert_eq!(
            request("file extract", &["a.zip", "--password-stdin=x"]).unwrap_err(),
            Code::Usage
        );
        let mut call = parse(find("file extract").unwrap(), &words[..1]).unwrap().call;
        assert_eq!(call.secrets().count(), 0);
    }

    #[test]
    fn a_move_needs_its_destination_and_the_look_known_words() {
        assert_eq!(request("file move", &["a"]).unwrap_err(), Code::Usage);
        let InWindow::Move { paths, .. } =
            request("file move", &["a", "b", "--to", &crate::native("/tmp")]).unwrap()
        else {
            panic!()
        };
        assert_eq!(paths.len(), 2);
        assert_eq!(
            request("file set", &["--mode", "tree"]).unwrap_err(),
            Code::Usage
        );
        assert_eq!(
            request("file set", &["--hidden", "yes"]).unwrap_err(),
            Code::Usage
        );
    }
}
