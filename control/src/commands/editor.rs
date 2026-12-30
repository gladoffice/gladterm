//! `gladterm editor`
use super::{FilePath, Nothing, Reply, file::OnOff, file::place, values::table};

record! {
    /// One document in an Editor view.
    #[derive(Default)]
    pub struct DocumentInfo {
        /// Number of the Editor view, for --view
        pub view: u64,
        /// Tab with the view, from 1
        pub tab: Option<usize>,
        /// Dock with the view: left, right or bottom
        pub dock: Option<String>,
        /// Whether the view is on the screen. A hidden view loads its file when it is shown
        pub visible: bool,
        /// The file. None for a document that has no name yet
        pub path: Option<String>,
        /// Whether the view shows this document
        pub current: bool,
        /// Whether the next opened file takes the place of this one
        pub temporary: bool,
        /// Whether it has edits that are not in the file
        pub unsaved: bool,
        /// Whether it is being saved
        pub saving: bool,
        /// text, hex, picture, preview, message, or unloaded
        pub shows: String,
        /// Line of the cursor, from 1. In a large file it counts within the loaded page
        pub line: Option<usize>,
        /// Column of the cursor in characters, from 1
        pub column: Option<usize>,
        /// Number of lines, or of lines in the loaded page
        pub lines: Option<usize>,
        /// Length of the selection in bytes
        pub selected: usize,
        /// Number of folded blocks, with those inside other folded blocks
        pub folds: usize,
        /// Language for the colors
        pub language: Option<String>,
        /// Text encoding for the next save
        pub encoding: Option<String>,
        /// Page of a PDF
        pub page: Option<usize>,
        /// Number of pages of a PDF
        pub pages: Option<usize>,
        /// playing or paused, for a sound or video file that its view shows
        pub sound: Option<String>,
        /// Where the sound or video is, in seconds
        pub position: Option<f64>,
        /// Length of the sound or video in seconds. None if the file does not say it
        pub length: Option<f64>,
        /// First byte of the loaded page of a large file
        pub page_start: Option<u64>,
        /// Size of a large file in bytes
        pub size: Option<u64>,
        /// Message, for example about a failed save
        pub error: Option<String>,
    }
}

impl DocumentInfo {
    fn row(&self) -> [String; 5] {
        let mut shows = self.shows.clone();
        if let (Some(line), Some(column)) = (self.line, self.column) {
            shows.push_str(&format!(" {line}:{column}"));
        }
        if let (Some(page), Some(pages)) = (self.page, self.pages) {
            shows.push_str(&format!(" {page}/{pages}"));
        }
        if let (Some(sound), Some(position)) = (&self.sound, self.position) {
            shows.push_str(&format!(" {sound} {position:.0}"));
            if let Some(length) = self.length {
                shows.push_str(&format!("/{length:.0}"));
            }
            shows.push_str(" s");
        }
        [
            format!("{}{}", self.view, if self.current { "*" } else { "" }),
            place(self.tab, self.dock.as_deref(), self.visible),
            if self.unsaved { "unsaved" } else { "saved" }.into(),
            shows,
            self.path.clone().unwrap_or_else(|| "(untitled)".into()),
        ]
    }
}

const HEAD: [&str; 5] = ["VIEW", "PLACE", "STATE", "SHOWS", "FILE"];

impl Reply for DocumentInfo {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        let mut text = table(HEAD, [self.row()]);
        if let Some(error) = &self.error {
            text.push('\n');
            text.push_str(error);
        }
        text
    }
}

record! {
    pub struct Documents {
        /// Number of the window
        pub window: u64,
        /// Whether Editors wrap long lines
        pub wrap: bool,
        /// One entry per open document, as in `editor show`
        pub documents: Vec<DocumentInfo>,
    }
}

impl Reply for Documents {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        table(HEAD, self.documents.iter().map(DocumentInfo::row))
    }
}

record! {
    pub struct Found {
        /// Number of the Editor view
        pub view: u64,
        /// Selected or replaced matches
        pub matches: usize,
        /// Whether more matches follow the selected ones
        pub limited: bool,
        /// Line of the first match, from 1
        pub line: usize,
        /// Column of the first match in characters, from 1
        pub column: usize,
    }
}

impl Reply for Found {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        format!(
            "{}{} at {}:{}",
            self.matches,
            match (self.limited, self.matches) {
                (true, _) => " matches, and more that are not selected,",
                (_, 1) => " match",
                _ => " matches",
            },
            self.line,
            self.column
        )
    }
}

commands! {
    "editor" "Documents in the Editor.";
    window {
        /// List open documents with their state.
        ///
        /// An asterisk marks the document that its view shows.
        List "list" Layout on Window -> Documents, covers [] {}
        /// Show the Editor, or one of its open documents.
        ///
        /// To open another file, use file open.
        Show "show" Layout on Window focus -> DocumentInfo, covers ["view.editor"] {
            /// Open document.
            file: Option<FilePath> = "PATH",
            /// The document without a name.
            untitled: bool = "--untitled",
            /// Number of an Editor view.
            view: Option<u64> = "--view N",
        }
        /// Move the cursor to a line.
        ///
        /// Refused while somebody edits in that Editor, unless you add --focus.
        Goto "goto" Layout on Window focus -> DocumentInfo, covers [] {
            /// Line, from 1. In a large file, count from the start of the file.
            line: usize = "LINE",
            /// Column in characters, from 1.
            column: Option<usize> = "--column N",
            /// Open document. Without it, the one that the view shows.
            file: Option<FilePath> = "--file PATH",
            /// The document without a name.
            untitled: bool = "--untitled",
            /// Number of an Editor view.
            view: Option<u64> = "--view N",
        }
        /// Select text. Without TO, select to the end of the line.
        ///
        /// For text by its content, use editor find.
        Select "select" Layout on Window focus -> DocumentInfo, covers [
            "menu.text.SelectAll", "menu.editor.Occurrence"
        ] {
            /// LINE or LINE:COLUMN, from 1.
            from: Option<String> = "FROM",
            /// LINE for all of that line, or LINE:COLUMN.
            to: Option<String> = "TO",
            /// Select everything.
            all: bool = "--all",
            /// Also select the next occurrence of the selected text.
            next_occurrence: bool = "--next-occurrence",
            /// Select all occurrences of the selected text.
            occurrences: bool = "--occurrences",
            /// Open document. Without it, the one that the view shows.
            file: Option<FilePath> = "--file PATH",
            /// The document without a name.
            untitled: bool = "--untitled",
            /// Number of an Editor view.
            view: Option<u64> = "--view N",
        }
        /// Find text and select it.
        ///
        /// Starts after the cursor and continues at the other end. Fails without a match.
        Find "find" Read on Window focus -> Found, covers ["menu.editor.Prompt"] {
            /// Text, or a regular expression for one line.
            text: String = "TEXT",
            /// Search backwards.
            previous: bool = "--previous",
            /// Select all matches, at most 10000.
            all: bool = "--all",
            /// Treat upper and lower case alike.
            ignore_case: bool = "--ignore-case",
            /// Match whole words.
            word: bool = "--word",
            /// Use TEXT as a regular expression.
            regex: bool = "--regex",
            /// Search only the selected text.
            in_selection: bool = "--in-selection",
            /// Open document. Without it, the one that the view shows.
            file: Option<FilePath> = "--file PATH",
            /// The document without a name.
            untitled: bool = "--untitled",
            /// Number of an Editor view.
            view: Option<u64> = "--view N",
        }
        /// Replace the next match, or all. The file changes only with editor save.
        ///
        /// Needs --file or --untitled. One editor undo takes it back.
        Replace "replace" Input on Window -> Found, covers [] {
            /// Text, or a regular expression for one line.
            text: String = "TEXT",
            /// New text. With --regex, $1 stands for the first group.
            new: String = "NEW",
            /// Replace all matches.
            all: bool = "--all",
            /// Treat upper and lower case alike.
            ignore_case: bool = "--ignore-case",
            /// Match whole words.
            word: bool = "--word",
            /// Use TEXT as a regular expression.
            regex: bool = "--regex",
            /// Replace only in the selected text.
            in_selection: bool = "--in-selection",
            /// Open document.
            file: Option<FilePath> = "--file PATH",
            /// The document without a name.
            untitled: bool = "--untitled",
            /// Number of an Editor view.
            view: Option<u64> = "--view N",
        }
        /// Insert text. The file changes only with editor save.
        ///
        /// Needs --file or --untitled. Without a position, insert at the cursor. One editor undo takes it back.
        /// Example: gladterm editor insert "// Done" --line 3 --file main.rs
        Insert "insert" Input on Window -> DocumentInfo, covers [] {
            /// Text, also of several lines.
            text: String = "TEXT",
            /// Insert in this line, from 1.
            line: Option<usize> = "--line N",
            /// Column in characters, from 1. The start of the line by default.
            column: Option<usize> = "--column N",
            /// Insert at the end of the document.
            end: bool = "--end",
            /// Open document.
            file: Option<FilePath> = "--file PATH",
            /// The document without a name.
            untitled: bool = "--untitled",
            /// Number of an Editor view.
            view: Option<u64> = "--view N",
        }
        /// Undo the last edit. Needs a path or --untitled.
        Undo "undo" Input on Window -> DocumentInfo, covers ["menu.text.Undo"] {
            /// Open document.
            file: Option<FilePath> = "PATH",
            /// The document without a name.
            untitled: bool = "--untitled",
            /// Number of an Editor view.
            view: Option<u64> = "--view N",
        }
        /// Repeat an undone edit. Needs a path or --untitled.
        Redo "redo" Input on Window -> DocumentInfo, covers ["menu.text.Redo"] {
            /// Open document.
            file: Option<FilePath> = "PATH",
            /// The document without a name.
            untitled: bool = "--untitled",
            /// Number of an Editor view.
            view: Option<u64> = "--view N",
        }
        /// Fold a block. Without LINE, fold the innermost open block around the cursor.
        ///
        /// Markdown folds by headings, code by indentation. A cursor in hidden lines moves to their header. Refused while somebody edits in that Editor, unless you add --focus.
        Fold "fold" Layout on Window focus -> DocumentInfo, covers [
            "editor.fold", "editor.fold_all", "editor.fold_level_1", "editor.fold_level_2",
            "editor.fold_level_3", "menu.editor.Fold"
        ] {
            /// First line of the block, from 1.
            line: Option<usize> = "LINE",
            /// Fold all blocks.
            all: bool = "--all",
            /// Fold the blocks from this level down and unfold the others. In Markdown, show the headings up to level N.
            level: Option<usize> = "--level N",
            /// Open document. Without it, the one that the view shows.
            file: Option<FilePath> = "--file PATH",
            /// The document without a name.
            untitled: bool = "--untitled",
            /// Number of an Editor view.
            view: Option<u64> = "--view N",
        }
        /// Unfold the block that starts at LINE, or at the line of the cursor.
        ///
        /// Refused while somebody edits in that Editor, unless you add --focus.
        Unfold "unfold" Layout on Window focus -> DocumentInfo, covers [
            "editor.unfold", "editor.unfold_all"
        ] {
            /// First line of the block, from 1.
            line: Option<usize> = "LINE",
            /// Unfold all blocks.
            all: bool = "--all",
            /// Open document. Without it, the one that the view shows.
            file: Option<FilePath> = "--file PATH",
            /// The document without a name.
            untitled: bool = "--untitled",
            /// Number of an Editor view.
            view: Option<u64> = "--view N",
        }
        /// Change how a document is shown. --wrap applies to all Editors.
        ///
        /// While somebody works in that Editor, --preview and --page are refused.
        Set "set" Layout on Window -> DocumentInfo, covers ["menu.editor.Wrap"] {
            /// Open document. Without it, the one that the view shows.
            file: Option<FilePath> = "PATH",
            /// Wrap long lines.
            wrap: Option<OnOff> = "--wrap ON",
            /// Show the preview of Markdown, pictures, PDF and archives. Off shows the text or the bytes in hex.
            preview: Option<OnOff> = "--preview ON",
            /// Language for the colors, such as Rust, Text, or auto.
            language: Option<String> = "--language NAME",
            /// Size of a picture: width, pane, or percent of its original size.
            zoom: Option<String> = "--zoom SIZE",
            /// Page of a PDF, or first, previous, next or last. The words also turn the pages of a large file.
            page: Option<String> = "--page PAGE",
            /// The document without a name.
            untitled: bool = "--untitled",
            /// Number of an Editor view.
            view: Option<u64> = "--view N",
        }
        /// Play a sound or video file. Any other one in GladTerm's Editors pauses.
        ///
        /// Continues where it was paused, and returns when it plays.
        Play "play" Layout on Window -> DocumentInfo, covers [] {
            /// Open sound or video file. Without it, the one that the view shows.
            file: Option<FilePath> = "PATH",
            /// Play from this time.
            at: Option<f64> = "--at SECONDS",
            /// Number of an Editor view.
            view: Option<u64> = "--view N",
        }
        /// Pause the sound or video file of an Editor.
        Pause "pause" Layout on Window -> DocumentInfo, covers [] {
            /// Open sound or video file. Without it, the one that the view shows.
            file: Option<FilePath> = "PATH",
            /// Number of an Editor view.
            view: Option<u64> = "--view N",
        }
        /// Read a file again in another encoding, or change the encoding for saving.
        ///
        /// Needs --file or --untitled. Reading again is refused while there are unsaved edits.
        Encoding "encoding" Input on Window -> DocumentInfo, covers [] {
            /// Encoding, such as UTF-8, UTF-8 BOM or GBK.
            encoding: String = "NAME",
            /// Keep the text and use the encoding for the next save.
            convert: bool = "--convert",
            /// Open document.
            file: Option<FilePath> = "--file PATH",
            /// The document without a name.
            untitled: bool = "--untitled",
            /// Number of an Editor view.
            view: Option<u64> = "--view N",
        }
        /// Edit a picture. Then use editor save or editor save-as.
        ///
        /// The view must show the picture.
        Picture "picture" Layout on Window focus -> DocumentInfo, covers [] {
            /// Open picture. Without it, the one that the view shows.
            file: Option<FilePath> = "PATH",
            /// Number of an Editor view.
            view: Option<u64> = "--view N",
        }
        /// Save a document and wait for the result.
        ///
        /// Fails if another program changed the file. The edits then stay in the Editor.
        Save "save" Input on Window -> DocumentInfo, covers ["menu.editor.Save"] {
            /// Open document.
            file: FilePath = "PATH",
            /// Number of an Editor view.
            view: Option<u64> = "--view N",
        }
        /// Save the document without a name, or a copy of an edited picture.
        ///
        /// Never replaces a file.
        SaveAs "save-as" Input on Window -> DocumentInfo, covers ["menu.files.SaveAs"] {
            /// New file.
            path: FilePath = "NEW",
            /// Edited picture. Without it, the document without a name.
            file: Option<FilePath> = "--file PATH",
            /// Number of an Editor view.
            view: Option<u64> = "--view N",
        }
        /// Go back to the file on disk.
        ///
        /// Unsaved edits are lost for good, also in other views of the file. This then needs --discard.
        Revert "revert" Manage on Window -> DocumentInfo, covers [] {
            /// Open document.
            file: FilePath = "PATH",
            /// Discard unsaved edits.
            discard: bool = "--discard",
            /// Number of an Editor view.
            view: Option<u64> = "--view N",
        }
        /// Close a document. Refused while it has unsaved edits.
        ///
        /// Needs a path or --untitled. Use editor save or editor revert first.
        Close "close" Layout on Window -> Nothing, covers [] {
            /// Open document.
            file: Option<FilePath> = "PATH",
            /// The document without a name.
            untitled: bool = "--untitled",
            /// Number of an Editor view.
            view: Option<u64> = "--view N",
        }
        /// Open the last closed document again.
        Reopen "reopen" Layout on Window focus -> DocumentInfo, covers [] {
            /// Number of an Editor view.
            view: Option<u64> = "--view N",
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
            WindowRequest::Editor(request) => Ok(request),
            other => panic!("{other:?}"),
        }
    }

    /// The reply says whether and where a text occurs in a file.
    #[test]
    fn a_search_reads_the_document() {
        use crate::permission::Level;
        assert_eq!(find("editor find").unwrap().level, Level::Read);
    }

    #[test]
    fn edits_name_their_text_and_document() {
        let path = crate::native("/tmp/a");
        let words = ["old", "", "--all", "--file", &path];
        let InWindow::Replace {
            text,
            new,
            all,
            file,
            ..
        } = request("editor replace", &words).unwrap()
        else {
            panic!()
        };
        assert_eq!((text.as_str(), new.as_str(), all), ("old", "", true));
        assert_eq!(file.unwrap().0, path);
        assert_eq!(
            request("editor replace", &["old"]).unwrap_err(),
            Code::Usage
        );
        assert_eq!(request("editor save", &[]).unwrap_err(), Code::Usage);
        assert_eq!(request("editor goto", &["x"]).unwrap_err(), Code::Usage);
    }

    #[test]
    fn a_sound_says_where_it_is() {
        let mut sound = DocumentInfo {
            shows: "preview".into(),
            sound: Some("playing".into()),
            position: Some(12.4),
            length: Some(60.),
            ..DocumentInfo::default()
        };
        assert_eq!(sound.row()[3], "preview playing 12/60 s");
        sound.length = None;
        assert_eq!(sound.row()[3], "preview playing 12 s");
        assert!(matches!(
            request("editor play", &["--at", "1.5"]),
            Ok(InWindow::Play { at: Some(1.5), .. })
        ));
    }

    #[test]
    fn a_document_without_a_name_is_listed() {
        let reply = Documents {
            window: 1,
            wrap: false,
            documents: vec![DocumentInfo {
                view: 5,
                dock: Some("right".into()),
                visible: true,
                current: true,
                unsaved: true,
                shows: "text".into(),
                line: Some(3),
                column: Some(1),
                ..DocumentInfo::default()
            }],
        };
        let text = reply.text();
        assert!(text.contains("5*"), "{text}");
        assert!(
            text.contains("right dock  unsaved  text 3:1  (untitled)"),
            "{text}"
        );
    }
}
