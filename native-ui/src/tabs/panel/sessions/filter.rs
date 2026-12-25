//! Filters combine across fields. Within each field, any selected value matches.
use super::wire::{Entry, SessionList};
use crate::{
    i18n::{msg, tr},
    overview::State,
    tabs::{board::status_label, launcher::acp},
};
use std::{borrow::Cow, collections::BTreeSet};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Field {
    Kind,
    Status,
    Directory,
    Sort,
    Group,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Column {
    #[default]
    Id,
    Name,
    Kind,
    Agent,
    Directory,
    Project,
    Status,
    Workspace,
}

impl Column {
    const SORT: [Self; 7] = [
        Self::Id,
        Self::Name,
        Self::Kind,
        Self::Agent,
        Self::Directory,
        Self::Status,
        Self::Workspace,
    ];
    const GROUP: [Self; 6] = [
        Self::Kind,
        Self::Agent,
        Self::Directory,
        Self::Project,
        Self::Status,
        Self::Workspace,
    ];

    /// The name in the file that remembers the last grouping.
    fn key_name(self) -> &'static str {
        match self {
            Self::Id => "id",
            Self::Name => "name",
            Self::Kind => "category",
            Self::Agent => "agent",
            Self::Directory => "directory",
            Self::Project => "project",
            Self::Status => "status",
            Self::Workspace => "workspace",
        }
    }

    fn label(self) -> Cow<'static, str> {
        tr(match self {
            Self::Agent => return format!("{} & {}", tr("Category"), tr("Agent")).into(),
            Self::Id => "Session ID",
            Self::Name => "Name",
            Self::Kind => "Category",
            Self::Directory => "Directory",
            Self::Project => "Project",
            Self::Status => "Status",
            Self::Workspace => "Workspace",
        })
        .into()
    }

    /// The order first, then the text that a group shows.
    fn key(self, entry: &Entry) -> (usize, String) {
        let text = match self {
            Self::Agent => {
                return match &entry.agent {
                    None => (0, tr("Terminal").into()),
                    Some(agent) => {
                        let (rank, name) = acp::place(agent);
                        (rank.saturating_add(1), name)
                    }
                };
            }
            Self::Id => String::new(), // The final tie-breaker is always the numeric ID.
            Self::Name => entry
                .name
                .clone()
                .unwrap_or_else(|| super::session_title(entry.id))
                .to_lowercase(),
            Self::Kind => kind(entry.agent.is_some()).into(),
            Self::Directory => known(entry.folder()).into(),
            Self::Project => known(entry.project()).into(),
            Self::Status => status_label(entry.state).into(),
            Self::Workspace => entry
                .workspace
                .as_deref()
                .unwrap_or_else(|| tr("No workspace"))
                .into(),
        };
        (0, text)
    }
}

fn known(path: Option<&String>) -> &str {
    path.map_or_else(|| tr("Directory unknown"), String::as_str)
}

/// The current folder, and where the session started if that was elsewhere.
pub(super) fn directory(entry: &Entry) -> String {
    let current = entry
        .current
        .iter()
        .filter(|path| entry.directory.as_ref() != Some(path))
        .cloned();
    let started = entry.directory.as_ref();
    let parts: Vec<_> = current
        .chain(started.map(|path| msg("Launch directory: {}", &[path])))
        .collect();
    if parts.is_empty() {
        tr("Directory unknown").into()
    } else {
        parts.join("  ·  ")
    }
}

/// The last part of the current folder. The host can run another system.
pub(super) fn folder(entry: &Entry) -> &str {
    let Some(path) = entry.folder() else {
        return tr("Directory unknown");
    };
    let separators: &[char] = if path.starts_with('/') {
        &['/']
    } else {
        &['/', '\\']
    };
    path.rsplit(separators)
        .find(|part| !part.is_empty())
        .unwrap_or(path)
}

fn kind(agent: bool) -> &'static str {
    if agent { tr("Agents") } else { tr("Terminals") }
}

#[derive(Clone, Copy, PartialEq)]
enum Status {
    Available,
    Live,
    Activity(State),
}

impl Status {
    const OPTIONS: [Self; 13] = [
        Self::Available,
        Self::Live,
        Self::Activity(State::Exited),
        Self::Activity(State::Approval),
        Self::Activity(State::Working),
        Self::Activity(State::Ready),
        Self::Activity(State::Interrupted),
        Self::Activity(State::Failed),
        Self::Activity(State::Unavailable),
        Self::Activity(State::Unknown),
        Self::Activity(State::Running),
        Self::Activity(State::Blocked),
        Self::Activity(State::Completed),
    ];
    fn label(self) -> &'static str {
        match self {
            Self::Available => tr("Available"),
            Self::Live => tr("All running"),
            Self::Activity(State::Exited) => tr("Finished sessions"),
            Self::Activity(state) => status_label(state),
        }
    }

    fn matches(self, e: &Entry) -> bool {
        match self {
            Self::Available => e.exit.is_none() && !e.controlled,
            Self::Live => e.exit.is_none(),
            Self::Activity(state) => e.state == state,
        }
    }
}

#[derive(Default)]
pub(super) struct Filters {
    kinds: Vec<bool>,
    status: Vec<Status>,
    directories: BTreeSet<Option<String>>,
    sort: Column,
    group: Option<Column>,
    reversed: bool,
}

fn toggle_value<T: PartialEq>(values: &mut Vec<T>, value: T) {
    if let Some(at) = values.iter().position(|v| *v == value) {
        values.swap_remove(at);
    } else {
        values.push(value);
    }
}

impl Filters {
    pub(super) fn active(&self, field: Field) -> bool {
        match field {
            Field::Kind => self.kinds.len() == 1,
            Field::Status => !self.status.is_empty(),
            Field::Directory => !self.directories.is_empty(),
            Field::Sort => self.sort != Column::Id || self.reversed,
            Field::Group => self.group.is_some(),
        }
    }

    pub(super) fn filtered(&self) -> bool {
        [Field::Kind, Field::Status, Field::Directory]
            .iter()
            .any(|&field| self.active(field))
    }

    pub(super) fn label(&self, field: Field) -> String {
        match field {
            Field::Kind => match self.kinds.as_slice() {
                [agent] => kind(*agent).into(),
                _ => tr("All types").into(),
            },
            Field::Status => match self.status.as_slice() {
                [] => tr("All states").into(),
                [s] => s.label().into(),
                many => format!("{} · {}", tr("Status"), many.len()),
            },
            Field::Directory if self.directories.is_empty() => tr("All directories").into(),
            Field::Directory => format!("{} · {}", tr("Directory"), self.directories.len()),
            Field::Sort => self.sort.label().into(),
            Field::Group => self.group.map_or_else(
                || tr("No grouping").into(),
                |g| msg("Group by {}", &[&g.label()]),
            ),
        }
    }

    pub(super) fn group(&self, e: &Entry) -> Option<String> {
        self.group.map(|column| column.key(e).1)
    }

    /// Whether the headings are paths, whose end matters most.
    pub(super) fn by_path(&self) -> bool {
        matches!(self.group, Some(Column::Directory | Column::Project))
    }

    pub(super) fn grouping(&self) -> &'static str {
        self.group.map_or("", Column::key_name)
    }

    /// Unknown names of a later version leave the list without groups.
    pub(super) fn grouped(name: &str) -> Self {
        Self {
            group: Column::GROUP.into_iter().find(|c| c.key_name() == name),
            ..Self::default()
        }
    }

    pub(super) fn reverse(&mut self) {
        self.reversed = !self.reversed;
    }

    pub(super) fn reversed(&self) -> bool {
        self.reversed
    }

    pub(super) fn cycle_status(&mut self, reverse: bool) {
        let options = &Status::OPTIONS[..3];
        let current = match self.status.as_slice() {
            [s] => options.iter().position(|v| v == s).map_or(0, |i| i + 1),
            _ => 0,
        };
        let next = (current + if reverse { options.len() } else { 1 }) % (options.len() + 1);
        self.status.clear();
        if next > 0 {
            self.status.push(options[next - 1]);
        }
    }

    fn paths(&self, entries: &[Entry]) -> BTreeSet<Option<String>> {
        let mut paths = self.directories.clone();
        paths.extend(entries.iter().map(|e| e.folder().cloned()));
        paths
    }

    pub(super) fn items(&self, field: Field, list: &SessionList) -> Vec<(String, bool)> {
        let mut items = Vec::new();
        match field {
            Field::Kind => {
                items.push((tr("All types").into(), self.kinds.is_empty()));
                items.extend([true, false].map(|a| (kind(a).into(), self.kinds.contains(&a))));
            }
            Field::Status => {
                items.push((tr("All states").into(), self.status.is_empty()));
                items.extend(Status::OPTIONS.map(|s| (s.label().into(), self.status.contains(&s))));
            }
            Field::Directory => {
                items.push((tr("All directories").into(), self.directories.is_empty()));
                for path in self.paths(&list.entries) {
                    let checked = self.directories.contains(&path);
                    items.push((
                        path.unwrap_or_else(|| tr("Directory unknown").into()),
                        checked,
                    ));
                }
            }
            Field::Sort => items.extend(Column::SORT.map(|c| (c.label().into(), self.sort == c))),
            Field::Group => {
                items.push((tr("No grouping").into(), self.group.is_none()));
                items.extend(Column::GROUP.map(|c| (c.label().into(), self.group == Some(c))));
            }
        }
        items
    }

    pub(super) fn choose(&mut self, field: Field, index: usize, entries: &[Entry]) {
        match field {
            Field::Kind if index == 0 => self.kinds.clear(),
            Field::Kind => toggle_value(&mut self.kinds, index == 1),
            Field::Status if index == 0 => self.status.clear(),
            Field::Status => toggle_value(&mut self.status, Status::OPTIONS[index - 1]),
            Field::Directory if index == 0 => self.directories.clear(),
            Field::Directory => {
                if let Some(path) = self.paths(entries).into_iter().nth(index - 1)
                    && !self.directories.remove(&path)
                {
                    self.directories.insert(path);
                }
            }
            Field::Sort => self.sort = Column::SORT[index],
            Field::Group => self.group = (index != 0).then(|| Column::GROUP[index - 1]),
        }
    }

    pub(super) fn matching(&self, entries: &[Entry], query: &str) -> Vec<usize> {
        let mut rows: Vec<_> = entries
            .iter()
            .enumerate()
            .filter(|(_, e)| {
                (self.kinds.is_empty() || self.kinds.contains(&e.agent.is_some()))
                    && (self.directories.is_empty()
                        || self.directories.contains(&e.folder().cloned()))
                    && (self.status.is_empty() || self.status.iter().any(|s| s.matches(e)))
                    && (query.is_empty()
                        || e.id.to_string().contains(query)
                        || [
                            &e.name,
                            &e.workspace,
                            &e.directory,
                            &e.current,
                            &e.project,
                            &e.program,
                            &e.agent,
                        ]
                        .into_iter()
                        .flatten()
                        .any(|s| s.to_lowercase().contains(query)))
            })
            .map(|(index, _)| index)
            .collect();
        if self.sort != Column::Id || self.group.is_some() {
            rows.sort_by_cached_key(|&index| {
                let e = &entries[index];
                (self.group.map(|g| g.key(e)), self.sort.key(e), e.id)
            });
        }
        if self.reversed {
            rows.reverse();
        }
        rows
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entries() -> [Entry; 4] {
        [
            (1, "zulu", Some("/a"), State::Working),
            (2, "Alpha", Some("/a"), State::Running),
            (10, "echo", Some("/b"), State::Ready),
            (20, "beta", None, State::Exited),
        ]
        .map(|(id, name, path, state)| Entry {
            id,
            pid: 0,
            name: Some(name.into()),
            workspace: None,
            directory: path.map(String::from),
            current: None,
            project: None,
            agent: matches!(state, State::Working | State::Ready).then(|| "codex".into()),
            program: None,
            exit: (state == State::Exited).then(String::new),
            controlled: id == 1,
            state,
        })
    }

    #[test]
    fn rows_show_the_last_folder_of_any_host() {
        let [mut entry, ..] = entries();
        for (path, name) in [
            ("/home/sam/imezh", "imezh"),
            ("/home/sam/项目/", "项目"),
            ("/", "/"),
            (r"/srv/a\b", r"a\b"),
            (r"C:\Users\sam\web", "web"),
            (r"C:\", "C:"),
        ] {
            entry.directory = Some(path.into());
            assert_eq!(folder(&entry), name);
        }
    }

    #[test]
    fn a_session_moves_to_the_project_it_is_in() {
        let mut entries = entries();
        let shop = Some(String::from("/work/shop"));
        entries[0].current = Some("/work/shop/src".into());
        entries[0].project = shop.clone();
        entries[1].current = shop.clone();
        entries[1].project = shop;
        entries[2].current = Some("/work/notes".into());
        let mut f = Filters::default();
        f.choose(Field::Group, 4, &entries);
        assert_eq!(f.grouping(), "project");
        let group = |i: usize| f.group(&entries[i]).unwrap();
        assert_eq!([group(0), group(1)], ["/work/shop", "/work/shop"]);
        // Without a repository it is the folder, and without an answer of the
        // service the folder where the session started.
        assert_eq!(group(2), "/work/notes");
        assert_eq!(group(3), tr("Directory unknown"));
        assert_eq!(f.matching(&entries, "shop"), [0, 1]);
        assert_eq!(folder(&entries[0]), "src");
        assert_eq!(
            directory(&entries[0]),
            "/work/shop/src  ·  Launch directory: /a"
        );
        assert!(f.by_path());
        for column in Column::GROUP {
            assert!(Filters::grouped(column.key_name()).group == Some(column));
        }
        assert_eq!(Filters::grouped("later").grouping(), "");
    }

    #[test]
    fn an_older_service_does_not_name_the_current_folder() {
        let row = |more: &str| {
            let text = format!(
                r#"{{"id":1,"pid":2,"exit":null,"controlled":false,"directory":"/a"{more}}}"#
            );
            serde_json::from_str::<Entry>(&text).unwrap()
        };
        let old = row("");
        assert_eq!(old.folder().unwrap(), "/a");
        assert_eq!(old.project().unwrap(), "/a");
        assert_eq!(directory(&old), "Launch directory: /a");
        let new = row(r#","current_directory":"/b/c","project":"/b""#);
        assert_eq!(new.folder().unwrap(), "/b/c");
        assert_eq!(new.project().unwrap(), "/b");
    }

    #[test]
    fn search_and_multiple_paths_only_show_agents_in_selected_states() {
        let entries = entries();
        let mut f = Filters::default();
        assert_eq!(f.matching(&entries, ""), [0, 1, 2, 3]);
        assert!(f.group(&entries[0]).is_none());
        f.choose(Field::Kind, 1, &entries);
        f.choose(Field::Kind, 2, &entries);
        assert_eq!(f.matching(&entries, ""), [0, 1, 2, 3]);
        f.choose(Field::Kind, 2, &entries);
        f.choose(Field::Directory, 2, &entries);
        assert_eq!(f.matching(&entries, ""), [0]);
        f.choose(Field::Directory, 3, &entries);
        f.choose(Field::Status, 6, &entries);
        assert_eq!(f.matching(&entries, ""), [2]);
        f.choose(Field::Status, 5, &entries);
        assert_eq!(f.matching(&entries, "codex"), [0, 2]);
        assert_eq!(f.matching(&entries, "zul"), [0]);
        assert!(f.paths(&entries[..2]).contains(&Some("/b".into())));
        for field in [Field::Directory, Field::Kind, Field::Status] {
            f.choose(field, 0, &entries);
        }
        assert!(!f.filtered());
        f.cycle_status(false);
        assert_eq!(f.matching(&entries, ""), [1, 2]);
        f.cycle_status(true);
        assert!(!f.filtered());
    }

    #[test]
    fn agents_sort_and_group_after_terminals_in_menu_order() {
        let mut entries = entries();
        entries[2].agent = Some("claude".into());
        let mut f = Filters::default();
        f.choose(Field::Sort, 3, &entries);
        assert_eq!(f.matching(&entries, ""), [1, 3, 2, 0]);
        f.choose(Field::Sort, 1, &entries);
        f.choose(Field::Group, 2, &entries);
        let rows = f.matching(&entries, "");
        let groups: Vec<_> = rows.iter().flat_map(|&i| f.group(&entries[i])).collect();
        assert_eq!(rows, [1, 3, 2, 0]);
        assert_eq!(
            groups,
            [tr("Terminal"), tr("Terminal"), "Claude Code", "Codex"]
        );
    }

    #[test]
    fn grouping_keeps_name_order_inside_each_category_without_filtering() {
        let entries = entries();
        let mut f = Filters::default();
        f.choose(Field::Sort, 1, &entries);
        assert_eq!(f.matching(&entries, ""), [1, 3, 2, 0]);
        f.choose(Field::Group, 1, &entries);
        let rows = f.matching(&entries, "");
        for pair in rows.as_chunks::<2>().0 {
            assert_eq!(f.group(&entries[pair[0]]), f.group(&entries[pair[1]]));
        }
        f.reverse();
        assert_eq!(
            f.matching(&entries, ""),
            rows.into_iter().rev().collect::<Vec<_>>()
        );
        assert!(!f.filtered());
    }
}
