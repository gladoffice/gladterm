//! What Codex waits for right now, for the forms of Chat. The file is private
//! and holds a request only until its answer. The event log never has it.
use gladterm_control::REQUESTS;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
};

/// Chat shows no larger requests as a form.
const LIMIT: usize = 512 * 1024;

pub struct Requests {
    path: PathBuf,
    /// Each with the ID of its thread.
    open: Vec<(Value, Value)>,
    /// The files of edits that have not run yet, by thread and item.
    changes: HashMap<(Value, String), Value>,
}

impl Requests {
    pub fn new(folder: &Path) -> Self {
        let requests = Self {
            path: folder.join(REQUESTS),
            open: Vec::new(),
            changes: HashMap::new(),
        };
        requests.write();
        requests
    }

    /// Follow one message of the conversation, or of a subagent with this name.
    pub fn note(&mut self, message: &Value, agent: Option<&str>) {
        let p = &message["params"];
        let thread = &p["threadId"];
        let before = self.open.len();
        let item = &p["item"];
        match message["method"].as_str().unwrap_or_default() {
            "item/started" if item["type"] == "fileChange" => {
                if let Some(id) = item["id"].as_str() {
                    let key = (thread.clone(), id.to_owned());
                    self.changes.insert(key, item["changes"].clone());
                }
                return;
            }
            "item/completed" => {
                if let Some(id) = item["id"].as_str() {
                    self.changes.remove(&(thread.clone(), id.to_owned()));
                }
                if item["type"] != "plan" || agent.is_some() {
                    return;
                }
                self.open.retain(|(_, request)| request["method"] != "plan");
                self.push(
                    thread,
                    json!({
                        "id": item["id"],
                        "method": "plan",
                        "params": {"text": item["text"]},
                    }),
                );
            }
            // A plan waits for its answer after the turn that wrote it.
            "turn/completed" => {
                self.changes.retain(|(other, _), _| other != thread);
                self.open
                    .retain(|(other, request)| other != thread || request["method"] == "plan");
                if self.open.len() == before {
                    return;
                }
            }
            "turn/started" => {
                self.changes.retain(|(other, _), _| other != thread);
                self.open.retain(|(other, _)| other != thread);
                if self.open.len() == before {
                    return;
                }
            }
            "serverRequest/resolved" => {
                self.open
                    .retain(|(other, request)| other != thread || request["id"] != p["requestId"]);
                if self.open.len() == before {
                    return;
                }
            }
            method @ ("item/commandExecution/requestApproval"
            | "item/fileChange/requestApproval"
            | "item/tool/requestUserInput"
            | "mcpServer/elicitation/request") => {
                let key = (
                    thread.clone(),
                    p["itemId"].as_str().unwrap_or_default().into(),
                );
                let mut request = json!({
                    "id": message["id"],
                    "method": method,
                    "params": p,
                    "changes": self.changes.get(&key),
                });
                if let Some(name) = agent {
                    request["agent"] = name.into();
                }
                self.push(thread, request);
            }
            _ => return,
        }
        self.write();
    }

    fn push(&mut self, thread: &Value, mut request: Value) {
        // Chat must know that there is another one, or it could show one that
        // looks the same instead.
        if request.to_string().len() > LIMIT {
            request = json!({"id":request["id"],"method":request["method"],"params":null});
        }
        // Codex repeats an open request for a client that joins.
        let same = |(other, old): &(Value, Value)| other == thread && old["id"] == request["id"];
        self.open.retain(|entry| !same(entry));
        self.open.push((thread.clone(), request));
    }

    /// This subagent waits for nothing any more.
    pub fn forget(&mut self, thread: &str) {
        let before = self.open.len();
        self.open.retain(|(other, _)| other != thread);
        if self.open.len() != before {
            self.write();
        }
    }

    pub fn clear(&mut self) {
        self.changes.clear();
        if !self.open.is_empty() {
            self.open.clear();
            self.write();
        }
    }

    /// Without the file Chat shows the original prompt. An old one is worse.
    fn write(&self) {
        if self.replace().is_err() {
            let _ = fs::remove_file(&self.path);
        }
    }

    /// A reader never sees half of a file.
    fn replace(&self) -> io::Result<()> {
        let open: Vec<_> = self.open.iter().map(|(_, request)| request).collect();
        let next = self.path.with_extension(std::process::id().to_string());
        let mut options = File::options();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        options
            .open(&next)?
            .write_all(&serde_json::to_vec(&open)?)?;
        fs::rename(next, &self.path)
    }
}

/// The final screen can stay on view after Codex has ended.
impl Drop for Requests {
    fn drop(&mut self) {
        self.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_is_recorded_until_its_answer() {
        let folder = tempfile::tempdir().unwrap();
        let mut requests = Requests::new(folder.path());
        let read = || -> Value {
            serde_json::from_slice(&fs::read(folder.path().join(REQUESTS)).unwrap()).unwrap()
        };
        let mut note = |method: &str, id: Value, params: Value| {
            requests.note(&json!({"method":method,"id":id,"params":params}), None);
            read()
        };
        assert_eq!(read(), json!([]));
        let changes = json!([{"path":"/a","kind":{"type":"add"},"diff":"text\n"}]);
        let item = json!({"type":"fileChange","id":"f","changes":changes});
        note("item/started", Value::Null, json!({"item":item}));
        let edit = "item/fileChange/requestApproval";
        let open = note(edit, json!(1), json!({"itemId":"f"}));
        assert_eq!(open[0]["changes"], changes);
        let ask = json!({"questions":[]});
        let open = note("item/tool/requestUserInput", json!("2"), ask);
        assert_eq!(open.as_array().unwrap().len(), 2);
        let done = "serverRequest/resolved";
        // A number and a text are different IDs.
        let open = note(done, Value::Null, json!({"requestId":2}));
        assert_eq!(open.as_array().unwrap().len(), 2);
        let open = note(done, Value::Null, json!({"requestId":1}));
        assert_eq!(open[0]["id"], "2");
        let huge = json!({"command":"x".repeat(LIMIT)});
        let run = "item/commandExecution/requestApproval";
        let open = note(run, json!(3), huge);
        assert_eq!(open[1], json!({"id":3,"method":run,"params":null}));
        note(done, Value::Null, json!({"requestId":3}));
        let plan = json!({"item":{"type":"plan","id":"p","text":"Paint"}});
        note("item/completed", Value::Null, plan);
        let open = note("turn/completed", Value::Null, json!({}));
        assert_eq!(open[0]["params"]["text"], "Paint");
        assert_eq!(open.as_array().unwrap().len(), 1);
        assert_eq!(note("turn/started", Value::Null, json!({})), json!([]));
    }

    #[test]
    fn a_subagent_has_requests_of_its_own() {
        let folder = tempfile::tempdir().unwrap();
        let mut requests = Requests::new(folder.path());
        let run = "item/commandExecution/requestApproval";
        for (thread, agent) in [("main", None), ("child", Some("Popper"))] {
            let params = json!({"threadId":thread,"itemId":"a"});
            let ask = json!({"method":run,"id":1,"params":params});
            // Joining again repeats it.
            requests.note(&ask, agent);
            requests.note(&ask, agent);
        }
        let read = || -> Vec<Value> {
            serde_json::from_slice(&fs::read(folder.path().join(REQUESTS)).unwrap()).unwrap()
        };
        let agents: Vec<_> = read().iter().map(|ask| ask["agent"].clone()).collect();
        assert_eq!(agents, [Value::Null, "Popper".into()]);
        let end = json!({"method":"turn/completed","params":{"threadId":"main"}});
        requests.note(&end, None);
        assert_eq!(read().len(), 1);
        requests.forget("main");
        assert_eq!(read()[0]["params"]["threadId"], "child");
        requests.forget("child");
        assert!(read().is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn only_the_user_can_read_requests() {
        use std::os::unix::fs::PermissionsExt;
        let folder = tempfile::tempdir().unwrap();
        Requests::new(folder.path());
        let info = fs::metadata(folder.path().join(REQUESTS)).unwrap();
        assert_eq!(info.permissions().mode() & 0o777, 0o600);
    }
}
