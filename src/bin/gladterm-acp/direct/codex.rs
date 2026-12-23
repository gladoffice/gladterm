//! A single private Codex thread. Only the result of our own turn/start
//! identifies the active turn. Other threads may share this app-server.
use super::*;
use std::collections::HashSet;

#[derive(Default)]
pub(super) struct State {
    streamed: HashSet<String>,
    patch: Option<(String, Value)>,
    usage: Value,
}

impl Agent {
    pub(super) async fn codex_frame(&mut self, msg: Value) -> Result<()> {
        let session = self.direct.as_mut().unwrap();
        let Some(method) = msg["method"].as_str() else {
            if self.phase == Phase::Idle || msg["id"] != session.request {
                return Ok(());
            }
            let Some(turn) = msg["result"]["turn"]["id"]
                .as_str()
                .filter(|id| !id.is_empty())
            else {
                return self
                    .finish_direct(
                        "Cannot start the turn. Check Codex login and model settings.",
                        Value::Null,
                    )
                    .await;
            };
            session.turn_id = Some(turn.into());
            // Stop can precede the response that gives us the turn ID.
            if matches!(self.phase, Phase::Cancelling(_)) {
                let interrupt = session.interrupt().unwrap();
                self.write_raw(interrupt).await?;
            }
            return Ok(());
        };

        let p = &msg["params"];
        let ours = p["threadId"] == session.thread && self.phase != Phase::Idle;
        let active = ours
            && session
                .turn_id
                .as_ref()
                .is_some_and(|id| p["turnId"] == *id);
        if let Some(rpc) = msg.get("id") {
            if active && self.phase == Phase::Running {
                let input = session.codex.review(method, p);
                if let Some(input) = input {
                    return self
                        .ask_direct(rpc, &p["itemId"], &msg["method"], &input)
                        .await;
                }
            }
            // Never substitute a generic "accept" for a request with a
            // different scope, such as a persistent filesystem grant.
            let reply = match method {
                "item/commandExecution/requestApproval" | "item/fileChange/requestApproval" => {
                    json!({"id":rpc,"result":{"decision":"decline"}})
                }
                "item/permissions/requestApproval" => {
                    json!({"id":rpc,"result":{"permissions":{},"scope":"turn"}})
                }
                _ => {
                    json!({"id":rpc,"error":{"code":-32601,"message":"Unsupported request. Use the Codex terminal."}})
                }
            };
            if active && self.phase == Phase::Running {
                println!("Unable to review this request in Chat. Use the Codex terminal.");
            }
            return self.write_raw(reply).await;
        }
        if !ours {
            return Ok(());
        }
        if method == "serverRequest/resolved" {
            return self.withdraw(&p["requestId"]);
        }
        if method == "turn/completed"
            && session
                .turn_id
                .as_ref()
                .is_some_and(|id| p["turn"]["id"] == *id)
        {
            let reason = match p["turn"]["status"].as_str() {
                Some("completed") => "end_turn",
                Some("interrupted") => "cancelled",
                _ => "Codex could not finish the turn. Check login, model and network settings.",
            };
            session.turn_id = None;
            let usage = std::mem::take(&mut session.codex).usage;
            return self.finish_direct(reason, usage).await;
        }
        if !active {
            return Ok(());
        }

        let state = &mut session.codex;
        match method {
            "thread/tokenUsage/updated" => {
                let usage = &p["tokenUsage"];
                state.usage = usage["last"].clone();
                self.update(&json!({"sessionUpdate":"usage_update","used":usage["last"]["totalTokens"],"size":usage["modelContextWindow"]}))?;
            }
            "item/agentMessage/delta" => {
                if let Some(id) = p["itemId"].as_str()
                    && p["delta"].as_str().is_some_and(|s| !s.is_empty())
                {
                    state.streamed.insert(id.to_owned());
                    self.text_direct(&p["itemId"], &p["delta"])?;
                }
            }
            "item/started" | "item/completed" => {
                let item = &p["item"];
                let Some(id) = item["id"].as_str() else {
                    return Ok(());
                };
                let done = method == "item/completed";
                match item["type"].as_str() {
                    Some("agentMessage") if done && !state.streamed.remove(id) => {
                        self.text_direct(&item["id"], &item["text"])?;
                    }
                    Some(
                        "commandExecution"
                        | "fileChange"
                        | "mcpToolCall"
                        | "dynamicToolCall"
                        | "webSearch"
                        | "collabAgentToolCall",
                    ) => {
                        if item["type"] == "fileChange" {
                            state.patch = (!done
                                && item["changes"].as_array().is_some_and(|c| !c.is_empty()))
                            .then(|| (id.into(), item["changes"].clone()));
                        }
                        let status = if !done {
                            "in_progress"
                        } else if matches!(
                            item["status"].as_str(),
                            Some("failed" | "declined" | "interrupted")
                        ) {
                            "failed"
                        } else {
                            "completed"
                        };
                        self.update(&json!({"sessionUpdate":if done {"tool_call_update"} else {"tool_call"},"toolCallId":id,"kind":tool_kind(&item["type"]),"status":status}))?;
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        Ok(())
    }
}

impl State {
    fn review(&self, method: &str, p: &Value) -> Option<Value> {
        if let Some(decisions) = p.get("availableDecisions").filter(|v| !v.is_null())
            && !decisions.as_array()?.iter().any(|d| d == "accept")
        {
            return None;
        }
        match method {
            "item/commandExecution/requestApproval"
                if p["command"].as_str().is_some_and(|s| !s.trim().is_empty())
                    && p["cwd"].as_str().is_some_and(|s| !s.is_empty())
                    && (p.get("kind").is_none() || p["kind"] == "command") =>
            {
                Some(p.clone())
            }
            "item/fileChange/requestApproval" if p["grantRoot"].is_null() => {
                let (id, changes) = self.patch.as_ref()?;
                if p["itemId"] != *id {
                    return None;
                }
                let mut input = p.clone();
                input["changes"] = changes.clone();
                Some(input)
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Command, Journal, Log, Reply};
    use std::{process::Stdio, time::Duration};

    #[test]
    fn only_a_matching_patch_can_be_reviewed_for_one_write() {
        let changes = json!([{"path":"demo.txt", "diff":"+line"}]);
        let state = State {
            patch: Some(("file".into(), changes.clone())),
            ..Default::default()
        };
        let request = "item/fileChange/requestApproval";
        assert!(
            state
                .review(
                    request,
                    &json!({"itemId":"file","availableDecisions":["acceptForSession","cancel"]})
                )
                .is_none()
        );
        assert_eq!(
            state.review(request, &json!({"itemId":"file"})).unwrap()["changes"],
            changes
        );
        assert!(state.review(request, &json!({"itemId":"other"})).is_none());
        assert!(
            state
                .review(request, &json!({"itemId":"file","grantRoot":"/"}))
                .is_none()
        );
        assert!(
            state
                .review(
                    "item/commandExecution/requestApproval",
                    &json!({"itemId":"run","cwd":"/"})
                )
                .is_none()
        );
    }

    #[tokio::test]
    async fn two_prompts_stream_once_and_stop_before_turn_id() -> Result<()> {
        // Echo the outgoing frames so assertions observe what the child receives.
        let mut pipe = tokio::process::Command::new("cat")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .kill_on_drop(true)
            .spawn()?;
        let file = tempfile::NamedTempFile::new()?;
        let mut direct = Session::new(Structured::Codex);
        direct.thread = "chat".into();
        let mut agent = Agent {
            direct: Some(direct),
            input: pipe.stdin.take().unwrap(),
            output: tokio::io::BufReader::new(pipe.stdout.take().unwrap()),
            buf: vec![],
            session: "chat".into(),
            status: Default::default(),
            activity: Default::default(),
            child_updates: false,
            turn: 0,
            phase: Phase::Idle,
            next_key: 0,
            pending: Default::default(),
            log: Log(Journal::open(file.path())?),
            note: None,
        };
        async fn outgoing(agent: &mut Agent) -> Result<Value> {
            tokio::time::timeout(Duration::from_secs(3), agent.next_direct()).await?
        }
        let prompt = |after| Command::Prompt {
            after,
            text: "private question".into(),
        };
        let started = |id, turn| json!({"id":id,"result":{"turn":{"id":turn}}});
        let done = |id, status| json!({"method":"turn/completed","params":{"threadId":"chat","turn":{"id":id,"status":status}}});
        agent.command(prompt(0)).await?;
        assert_eq!(outgoing(&mut agent).await?["method"], "turn/start");
        agent.codex_frame(started(3, "a")).await?;
        for (thread, turn, text) in [
            ("child", "a", "private"),
            ("chat", "old", "private"),
            ("chat", "a", "reply"),
        ] {
            agent.codex_frame(json!({"method":"item/agentMessage/delta","params":{"threadId":thread,"turnId":turn,"itemId":"x","delta":text}})).await?;
        }
        for (id, text) in [("x", "reply"), ("y", "next")] {
            agent.codex_frame(json!({"method":"item/completed","params":{"threadId":"chat","turnId":"a","item":{"type":"agentMessage","id":id,"text":text}}})).await?;
        }
        agent.codex_frame(json!({"id":3,"method":"item/commandExecution/requestApproval","params":{"threadId":"chat","turnId":"a","itemId":"task","command":"echo private","cwd":"/"}})).await?;
        let Reply::Review(review) = agent.command(Command::Inspect { key: 1 }).await? else {
            panic!("missing review")
        };
        assert!(review.can_allow && review.detail.contains("echo private"));
        agent
            .command(Command::Decide {
                key: 1,
                allow: false,
            })
            .await?;
        assert_eq!(outgoing(&mut agent).await?["result"]["decision"], "decline");
        agent.codex_frame(json!({"method":"thread/tokenUsage/updated","params":{"threadId":"chat","turnId":"a","tokenUsage":{"last":{"totalTokens":15},"modelContextWindow":100}}})).await?;
        agent.codex_frame(done("a", "completed")).await?;
        assert_eq!(agent.status.total, Some(15));

        agent.command(prompt(1)).await?;
        assert_eq!(outgoing(&mut agent).await?["id"], 4);
        agent.command(Command::Cancel { turn: 2 }).await?;
        agent.codex_frame(started(4, "b")).await?;
        let stop = outgoing(&mut agent).await?;
        assert_eq!(stop["method"], "turn/interrupt");
        assert_eq!(stop["params"]["turnId"], "b");
        agent.codex_frame(done("b", "interrupted")).await?;
        let log = std::fs::read_to_string(file.path())?;
        assert!(!log.contains("private"));
        assert_eq!(log.matches("reply").count(), 1);
        assert!(log.contains("next") && log.contains("cancelled"));
        assert!(agent.phase == Phase::Idle && agent.status.total.is_none());
        drop(agent);
        pipe.wait().await?;
        Ok(())
    }
}
