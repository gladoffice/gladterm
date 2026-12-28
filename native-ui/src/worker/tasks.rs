//! The current checklist, independent of how much message history is visible.
use super::calls::clip;
use serde_json::Value;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Status {
    Pending,
    Current,
    Done,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Task {
    id: String,
    pub title: String,
    pub status: Status,
}

pub(crate) type Tasks = Arc<Vec<Task>>;

pub(crate) fn progress(tasks: &[Task]) -> Option<(usize, Option<&str>)> {
    let done = tasks.iter().filter(|t| t.status == Status::Done).count();
    if done == tasks.len() {
        return None;
    }
    let current = tasks.iter().find(|t| t.status == Status::Current);
    Some((done, current.map(|t| t.title.as_str())))
}

fn title(value: &Value) -> Option<String> {
    let text = clip(value.as_str()?, 200);
    (!text.is_empty()).then_some(text)
}

fn id(value: &Value) -> Option<String> {
    value.as_str().filter(|s| !s.is_empty()).map(str::to_owned)
}

fn status(value: &Value) -> Option<Status> {
    match value.as_str()? {
        "pending" => Some(Status::Pending),
        "in_progress" => Some(Status::Current),
        "completed" => Some(Status::Done),
        _ => None,
    }
}

pub(super) fn codex(steps: &[Value]) -> Option<Vec<Task>> {
    steps
        .iter()
        .map(|step| {
            Some(Task {
                id: String::new(),
                title: title(&step["step"])?,
                status: match step["status"].as_str()? {
                    "pending" => Status::Pending,
                    "inProgress" => Status::Current,
                    "completed" => Status::Done,
                    _ => return None,
                },
            })
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Change {
    Replace(Vec<Task>),
    Create(String),
    Update(String, Option<String>, Option<Status>),
    Delete(String),
    List,
}

impl Change {
    pub fn request(name: &str, input: &Value) -> Option<Self> {
        Some(match name {
            "TodoWrite" => Self::Replace(list(&input["todos"], true)?),
            "TaskCreate" => Self::Create(title(&input["subject"])?),
            "TaskList" => Self::List,
            "TaskUpdate" => {
                let key = id(&input["taskId"])?;
                if input["status"] == "deleted" {
                    return Some(Self::Delete(key));
                }
                let subject = match input.get("subject") {
                    Some(s) => Some(title(s)?),
                    None => None,
                };
                let state = match input.get("status") {
                    Some(s) => Some(status(s)?),
                    None => None,
                };
                Self::Update(key, subject, state)
            }
            _ => return None,
        })
    }

    pub fn apply(self, tasks: &mut Tasks, result: Outcome) {
        match self {
            Self::Replace(items) => *tasks = Arc::new(items),
            Self::List => {
                if let Outcome::List(items) = result {
                    *tasks = Arc::new(items);
                }
            }
            Self::Create(title) => {
                if let Outcome::Created(id) = result {
                    // A list that starts later has a wrong count.
                    if id != "1" && tasks.iter().all(|t| t.id.is_empty()) {
                        return;
                    }
                    let items = Arc::make_mut(tasks);
                    if items.first().is_some_and(|t| t.id.is_empty()) {
                        items.clear();
                    }
                    items.push(Task {
                        id,
                        title,
                        status: Status::Pending,
                    });
                }
            }
            Self::Delete(id) => Arc::make_mut(tasks).retain(|t| t.id != id),
            Self::Update(id, title, status) => {
                if let Some(task) = Arc::make_mut(tasks).iter_mut().find(|t| t.id == id) {
                    if let Some(title) = title {
                        task.title = title;
                    }
                    if let Some(status) = status {
                        task.status = status;
                    }
                }
            }
        }
    }
}

fn list(value: &Value, legacy: bool) -> Option<Vec<Task>> {
    value
        .as_array()?
        .iter()
        .map(|item| {
            Some(Task {
                id: if legacy {
                    String::new()
                } else {
                    id(&item["id"])?
                },
                title: title(&item[if legacy { "content" } else { "subject" }])?,
                status: status(&item["status"])?,
            })
        })
        .collect()
}

// Only a successful tool_result commits a request. Claude assigns the ID.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Outcome {
    Created(String),
    List(Vec<Task>),
    Success,
}

impl Outcome {
    pub fn read(value: &Value) -> Self {
        if let Some(id) = id(&value["task"]["id"]) {
            Self::Created(id)
        } else if let Some(items) = list(&value["tasks"], false) {
            Self::List(items)
        } else {
            Self::Success
        }
    }
}
