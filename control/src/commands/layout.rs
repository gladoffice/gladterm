//! `gladterm layout`
use super::{FilePath, Nothing, Reply, values::table};
use serde_json::Value as Json;
use std::fmt::Write;

record! {
    /// The answer to `layout save`.
    pub struct SavedLayout {
        /// The name, if it was saved with one
        pub name: Option<String>,
        /// The file, with --file
        pub file: Option<String>,
        /// Number of windows
        pub windows: usize,
        /// Number of terminals and views, docks included
        pub panes: usize,
        /// Panes left out: plugin views and terminals of other hosts
        pub omitted: usize,
        /// The layout itself without a name or a file
        pub layout: Option<Json>,
    }
}

impl Reply for SavedLayout {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;
    fn text(&self) -> String {
        if let Some(layout) = &self.layout {
            return format!("{layout:#}");
        }
        let place = self.name.as_ref().or(self.file.as_ref());
        let mut text = format!(
            "Saved {} windows with {} panes as {}",
            self.windows,
            self.panes,
            place.map_or("-".into(), |place| place.escape_debug().to_string())
        );
        if self.omitted > 0 {
            write!(
                text,
                "\nLeft out {} panes: plugin views and terminals of other hosts",
                self.omitted
            )
            .unwrap();
        }
        text
    }
}

record! {
    pub struct LayoutEntry {
        /// Name for the other commands
        pub name: String,
        /// Time of the last change in seconds since 1970
        pub saved: Option<u64>,
        /// Number of windows. Null if the file is damaged
        pub windows: Option<usize>,
        /// Number of terminals and views, docks included
        pub panes: Option<usize>,
    }
}

record! {
    pub struct LayoutList {
        /// The saved layouts: name, saved, windows, panes
        pub layouts: Vec<LayoutEntry>,
    }
}

impl Reply for LayoutList {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;
    fn text(&self) -> String {
        let count = |n: Option<usize>| n.map_or("damaged".into(), |n| n.to_string());
        table(
            ["WINDOWS", "PANES", "NAME"],
            self.layouts.iter().map(|layout| {
                [
                    count(layout.windows),
                    count(layout.panes),
                    layout.name.clone(),
                ]
            }),
        )
    }
}

record! {
    pub struct LayoutContent {
        /// The layout in the format of layout save
        pub layout: Json,
    }
}

impl Reply for LayoutContent {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;
    fn text(&self) -> String {
        describe(&self.layout)
    }
}

record! {
    /// What happens to one terminal of the layout.
    pub struct RestoredPane {
        /// start a shell, attach to a running session, resume a conversation, or keep a pane
        pub action: String,
        /// The session, once it exists
        pub session: Option<u64>,
        /// Its start folder
        pub directory: Option<String>,
        /// The agent of a conversation
        pub agent: Option<String>,
        /// Why this is not what the layout says
        pub note: Option<String>,
    }
}

record! {
    pub struct RestoredWindow {
        /// Number of the window. Null in a dry run for a new window
        pub window: Option<u64>,
        /// The terminals: action, session, directory, agent, note
        pub panes: Vec<RestoredPane>,
        /// Number of Files, Editor, Git and Sessions views to open
        pub views: usize,
        /// Existing panes that leave the window because of --replace
        pub closes: usize,
    }
}

record! {
    pub struct Restored {
        /// True if nothing was changed
        pub dry_run: bool,
        /// The windows: window, panes, views, closes
        pub windows: Vec<RestoredWindow>,
    }
}

impl Reply for Restored {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;
    fn text(&self) -> String {
        let mut text = String::new();
        for window in &self.windows {
            let name = window
                .window
                .map_or("New window".into(), |n| format!("Window {n}"));
            writeln!(text, "{name}, {} views", window.views).unwrap();
            if window.closes > 0 {
                writeln!(text, "Closes {} panes. Sessions keep running.", window.closes).unwrap();
            }
            let rows = window.panes.iter().map(|pane| {
                [
                    pane.action.clone(),
                    pane.session.map(|id| id.to_string()).unwrap_or_default(),
                    pane.agent.clone().unwrap_or_default(),
                    pane.directory.clone().unwrap_or_default(),
                    pane.note.clone().unwrap_or_default(),
                ]
            });
            writeln!(
                text,
                "{}",
                table(["ACTION", "SESSION", "AGENT", "FOLDER", "NOTE"], rows)
            )
            .unwrap();
        }
        if self.dry_run {
            text.push_str("Dry run. Nothing was changed.\n");
        }
        text.truncate(text.trim_end().len());
        text
    }
}

fn view(item: &Json) -> String {
    let name = |v: &Json| v.as_str().unwrap_or("view").to_lowercase();
    match item {
        Json::Object(fields) => match fields.iter().next() {
            Some((key, value)) if key == "Tool" => name(&value[0]),
            Some((key, _)) if key == "SessionPane" => "sessions".into(),
            Some((_, value)) => name(value),
            None => name(item),
        },
        _ => name(item),
    }
}

/// The panes of a tab, split by split.
fn tree(tile: &Json, depth: usize, label: &dyn Fn(&Json) -> String, out: &mut String) {
    let space = "  ".repeat(depth);
    if let Some(split) = tile.get("Split") {
        let share = split["fraction"].as_f64().unwrap_or(0.5) * 100.;
        let sides = if split["axis"] == "Across" {
            "side by side"
        } else {
            "one above the other"
        };
        writeln!(out, "{space}Split {sides}, first {share:.0}%").unwrap();
        for pane in split["panes"].as_array().into_iter().flatten() {
            tree(pane, depth + 1, label, out);
        }
    } else if let Some(stack) = tile.get("Stack") {
        writeln!(out, "{space}Stack").unwrap();
        for id in stack["tabs"].as_array().into_iter().flatten() {
            writeln!(out, "{space}  {}", label(id)).unwrap();
        }
    } else {
        writeln!(out, "{space}{}", label(&tile["Pane"])).unwrap();
    }
}

fn describe(layout: &Json) -> String {
    let mut out = String::new();
    let more = layout["windows"].as_array().into_iter().flatten();
    for (i, window) in std::iter::once(layout).chain(more).enumerate() {
        writeln!(out, "Window {}", i + 1).unwrap();
        let list = |key: &str| window[key].as_array().cloned().unwrap_or_default();
        let (tabs, tools) = (list("tabs"), list("tools"));
        let label = |id: &Json| {
            if let Some(tool) = tools.iter().find(|tool| tool[0] == *id) {
                return view(&tool[1]);
            }
            let tab = tabs.iter().find(|tab| tab["id"] == *id);
            let text = |value: &Json| value.as_str().map(|s| s.escape_debug().to_string());
            let folder = tab.and_then(|tab| text(&tab["directory"]));
            let agent = tab.and_then(|tab| text(&tab["agent"]["agent"]));
            format!(
                "{}  {}",
                agent.unwrap_or_else(|| "terminal".into()),
                folder.unwrap_or_default()
            )
            .trim_end()
            .to_owned()
        };
        for (n, group) in list("groups").iter().enumerate() {
            match group["name"].as_str() {
                Some(name) => writeln!(out, "  Tab {} {}", n + 1, name.escape_debug()).unwrap(),
                None => writeln!(out, "  Tab {}", n + 1).unwrap(),
            }
            tree(&group["tree"], 2, &label, &mut out);
        }
        for (side, dock) in ["Left", "Right", "Bottom"]
            .iter()
            .zip(window["docks"]["slots"].as_array().into_iter().flatten())
        {
            let items = dock["items"].as_array().cloned().unwrap_or_default();
            if items.is_empty() {
                continue;
            }
            let size = dock["size"].as_f64().unwrap_or_default();
            writeln!(out, "  {side} dock, {size:.0} pixels").unwrap();
            let label = |id: &Json| {
                let item = id.as_u64().and_then(|id| items.get(id as usize));
                item.map_or("view".into(), view)
            };
            if dock["tree"].is_null() {
                for item in &items {
                    writeln!(out, "    {}", view(item)).unwrap();
                }
            } else {
                tree(&dock["tree"], 2, &label, &mut out);
            }
        }
    }
    out.truncate(out.trim_end().len());
    out
}

commands! {
    "layout" "Save and restore the arrangement of windows.";
    window {
        /// Save the arrangement of a window.
        ///
        /// Prints JSON without NAME and --file. A layout has the tabs, splits, docks,
        /// tab names, folders, open files and the IDs of agent conversations. It never
        /// has terminal text, drafts, commands or their arguments. Plugin views and
        /// terminals of other hosts are left out.
        /// --file, and --replace for a name that exists, need the permission "input".
        Save "save" Layout on Window -> SavedLayout, covers [] {
            /// Keep it under this name for layout restore.
            name: Option<String> = "NAME",
            /// Write it to a file instead.
            file: Option<FilePath> = "--file FILE",
            /// Save all windows of this GladTerm.
            all: bool = "--all",
            /// Overwrite an existing layout or file.
            replace: bool = "--replace",
        }

        /// List the saved layouts.
        List "list" Layout on Window -> LayoutList, covers [] {}

        /// Show what a saved layout contains.
        ///
        /// Its JSON has the layout itself. --file needs the permission "read".
        Show "show" Layout on Window -> LayoutContent, covers [] {
            /// A name from layout list.
            name: Option<String> = "NAME",
            /// A file of layout save.
            file: Option<FilePath> = "--file FILE",
        }

        /// Open the windows of a saved layout.
        ///
        /// Each window of the layout opens as a new one. A session that still runs
        /// and is not open anywhere is attached again. Every other terminal starts
        /// a shell in its folder. Agent conversations continue when their pane is
        /// first visible, if Settings allows it. Existing panes stay as they are
        /// unless you give --replace. The permission is asked once for everything,
        /// and --dry-run needs none for a name and "read" for --file.
        Restore "restore" Input on Window focus -> Restored, covers [] {
            /// A name from layout list.
            name: Option<String> = "NAME",
            /// A file of layout save.
            file: Option<FilePath> = "--file FILE",
            /// Show what would happen and change nothing.
            dry_run: bool = "--dry-run",
            /// Restore only this window of the layout, from 1.
            only: Option<usize> = "--only N",
            /// Add the tabs to this window. Its docks stay as they are.
            here: bool = "--here",
            /// Replace the tabs and docks of this window. Terminals that are not in
            /// the layout leave the window, but their sessions keep running.
            replace: bool = "--replace",
        }

        /// Delete a saved layout.
        Delete "delete" Manage on Window -> Nothing, covers [] {
            /// A name from layout list.
            name: String = "NAME",
        }

        /// Keep one terminal and remove all splits, other tabs and views.
        ///
        /// Like Reset layout in Settings. Other sessions keep running. Refuses if
        /// a draft or a file is not saved. Needs --yes.
        Reset "reset" Manage on Window -> Nothing, covers [] {
            /// Confirm it.
            yes: bool = "--yes",
        }
    }
    service {}
    launcher {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_layout_reads_as_a_tree_of_tabs_and_docks() {
        let empty = json!({"size":360.0,"items":[],"selected":null});
        let layout = json!({
            "instance":"x","active":2,
            "tabs":[{"id":1,"directory":"/a\u{1b}b"},{"id":2,"agent":{"agent":"claude"}}],
            "tools":[[0,{"Tool":["Files",7]}]],
            "groups":[{"name":"Work","selected":1,"tree":{"Split":{"axis":"Across","fraction":0.25,
                "panes":[{"Pane":1},{"Stack":{"tabs":[2,0],"selected":2}}]}}}],
            "docks":{"root":"/","slots":[
                {"size":252.0,"items":[{"Tool":["Git",4]},{"SessionPane":3}],"selected":{"SessionPane":3}}, empty, empty]},
        });
        let text = LayoutContent { layout }.text();
        assert_eq!(
            text,
            "Window 1\n  Tab 1 Work\n    Split side by side, first 25%\n      \
             terminal  /a\\u{1b}b\n      Stack\n        claude\n        files\n  \
             Left dock, 252 pixels\n    git\n    sessions"
        );
    }

    #[test]
    fn a_layout_without_a_name_prints_only_its_json() {
        let saved = SavedLayout {
            name: None,
            file: None,
            windows: 1,
            panes: 1,
            omitted: 2,
            layout: Some(json!({"tabs":[]})),
        };
        assert_eq!(
            serde_json::from_str::<Json>(&saved.text()).unwrap(),
            json!({"tabs":[]})
        );
    }
}
