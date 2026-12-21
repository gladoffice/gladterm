//! Translate live native protocols at the same process boundary as ACP.
//! Only the existing permission queue can authorize a one-time tool request.
mod codex;
use super::{Agent, Event, MAX_FRAME, Phase, Result, Value, json, read_line};
use gladterm_control::Structured;

pub(super) struct Session {
    pub backend: Structured,
    thread: String,
    codex: codex::State,
    turn_id: Option<String>,
    request: u64,
    streamed: bool,
}

impl Session {
    pub fn new(backend: Structured) -> Self {
        Self {
            backend,
            codex: codex::State::default(),
            thread: String::new(),
            turn_id: None,
            request: 0,
            streamed: false,
        }
    }

    pub fn arguments(&self) -> &'static [&'static str] {
        match self.backend {
            Structured::Claude => &[
                "-p",
                "--verbose",
                "--input-format",
                "stream-json",
                "--output-format",
                "stream-json",
                "--include-partial-messages",
                "--permission-prompt-tool",
                "stdio",
                "--permission-mode",
                "default",
                "--setting-sources",
                "user",
            ],
            Structured::ClaudeSdk => &["-I", "-u", "-c", include_str!("claude_sdk.py")],
            Structured::Codex => &["app-server"],
        }
    }

    fn interrupt(&self) -> Option<Value> {
        let turn = self.turn_id.as_ref()?;
        Some(
            json!({"id":"stop","method":"turn/interrupt","params":{"threadId":self.thread,"turnId":turn}}),
        )
    }

    pub fn translate(&mut self, msg: Value) -> Result<Option<Value>> {
        let codex = self.backend == Structured::Codex;
        let wire = match msg["method"].as_str() {
            Some("session/prompt") => {
                let text = &msg["params"]["prompt"][0]["text"];
                self.request = msg["id"].as_u64().unwrap();
                self.turn_id = None;
                self.streamed = false;
                if codex {
                    json!({"method":"turn/start","id":self.request,"params":{"threadId":self.thread,"input":[{"type":"text","text":text}]}})
                } else {
                    json!({"type":"user","message":{"role":"user","content":text},"parent_tool_use_id":null})
                }
            }
            Some("session/cancel") if codex => return Ok(self.interrupt()),
            Some("session/cancel") => {
                json!({"type":"control_request","request_id":format!("stop-{}",self.request),"request":{"subtype":"interrupt"}})
            }
            None => {
                let outcome = &msg["result"]["outcome"];
                let allow = outcome["outcome"] == "selected" && outcome["optionId"] == "once";
                if codex {
                    json!({"id":msg["id"],"result":{"decision":if allow {"accept"} else {"decline"}}})
                } else {
                    let reply = if allow {
                        json!({"behavior":"allow","updatedInput":msg["updatedInput"]})
                    } else {
                        json!({"behavior":"deny","message":"Permission denied by user"})
                    };
                    json!({"type":"control_response","response":{"request_id":msg["id"],"subtype":"success","response":reply}})
                }
            }
            _ => return Err("Unexpected structured Chat request.".into()),
        };
        Ok(Some(wire))
    }
}

impl Agent {
    async fn next_direct(&mut self) -> Result<Value> {
        read_line(&mut self.output, &mut self.buf, MAX_FRAME).await
    }

    pub(super) async fn start_direct(&mut self) -> Result<()> {
        let backend = self.direct.as_ref().unwrap().backend;
        let thread = if backend == Structured::Codex {
            self.write_raw(json!({"method":"initialize","id":1,"params":{"clientInfo":{"name":"gladterm","version":env!("CARGO_PKG_VERSION")}}})).await?;
            let init = self.next_direct().await?;
            if init["id"] != 1 || !init["result"].is_object() {
                return Err(
                    "Codex initialization failed. Check codex app-server in Terminal.".into(),
                );
            }
            self.write_raw(json!({"method":"initialized"})).await?;
            self.write_raw(
                json!({"method":"thread/start","id":2,"params":{"cwd":std::env::current_dir()?}}),
            )
            .await?;
            loop {
                let msg = self.next_direct().await?;
                if msg["id"] == 2 && msg.get("method").is_none() {
                    break msg["result"]["thread"]["id"]
                        .as_str()
                        .filter(|s| !s.is_empty())
                        .ok_or(
                            "Cannot create a Codex thread. Check Codex login and project settings.",
                        )?
                        .to_owned();
                }
                if msg.get("id").is_some() {
                    return Err("Complete Codex setup in Terminal first.".into());
                }
            }
        } else {
            self.write_raw(json!({"type":"control_request","request_id":"init","request":{"subtype":"initialize"}})).await?;
            loop {
                let msg = self.next_direct().await?;
                if msg["type"] == "control_response" && msg["response"]["request_id"] == "init" {
                    if msg["response"]["subtype"] != "success" {
                        return Err("Claude initialization failed. Check authentication and installed version.".into());
                    }
                    break "claude".into();
                }
            }
        };
        self.session.clone_from(&thread);
        self.direct.as_mut().unwrap().thread = thread;
        self.log.append(Event::Ready)?;
        println!("Connected to {}. Press F6 to chat.", backend.title());
        Ok(())
    }

    async fn ask_direct(
        &mut self,
        rpc: &Value,
        id: &Value,
        title: &Value,
        input: &Value,
    ) -> Result<()> {
        self.request(&json!({"id":rpc,"method":"session/request_permission","params":{
            "sessionId":self.session,"toolCall":{"toolCallId":id,"title":title,"rawInput":input},
            "options":[{"optionId":"once","name":"Allow once","kind":"allow_once"},{"optionId":"no","name":"Deny","kind":"reject_once"}]
        }})).await
    }

    async fn finish_direct(&mut self, reason: &str, usage: Value) -> Result<()> {
        let reason = if self.direct.as_ref().unwrap().backend != Structured::Codex
            && matches!(self.phase, Phase::Cancelling(_))
        {
            "cancelled"
        } else {
            reason
        };
        self.frame(
            json!({"jsonrpc":"2.0","id":self.direct.as_ref().unwrap().request,
            "result":{"stopReason":reason,"usage":usage}}),
        )
        .await
    }

    fn text_direct(&mut self, id: &Value, text: &Value) -> Result<()> {
        if let Some(s) = text.as_str().filter(|s| !s.is_empty()) {
            self.update(&json!({"sessionUpdate":"agent_message_chunk","messageId":id,"content":{"type":"text","text":s}}))?;
        }
        Ok(())
    }

    pub(super) async fn receive_direct(&mut self, msg: Value) -> Result<()> {
        if self.direct.as_ref().unwrap().backend == Structured::Codex {
            return self.codex_frame(msg).await;
        }
        if msg["type"] == "control_request" {
            let req = &msg["request"];
            if req["subtype"] == "can_use_tool" {
                return self
                    .ask_direct(
                        &msg["request_id"],
                        &req["tool_use_id"],
                        &req["tool_name"],
                        &req["input"],
                    )
                    .await;
            }
            return self.write_raw(json!({"type":"control_response","response":{"request_id":msg["request_id"],"subtype":"error","error":"Unsupported control request"}})).await;
        }
        if msg["type"] == "control_cancel_request" {
            return self.withdraw(&msg["request_id"]);
        }
        if self.phase == Phase::Idle || !msg["parent_tool_use_id"].is_null() {
            return Ok(());
        }
        let event = &msg["event"];
        match msg["type"].as_str() {
            Some("stream_event") if event["type"] == "message_start" => {
                self.direct.as_mut().unwrap().streamed = false
            }
            Some("stream_event") if event["delta"]["type"] == "text_delta" => {
                self.direct.as_mut().unwrap().streamed = true;
                self.text_direct(&Value::Null, &event["delta"]["text"])?;
            }
            Some("user" | "assistant") => {
                let show_text =
                    msg["type"] == "assistant" && !self.direct.as_ref().unwrap().streamed;
                let Some(blocks) = msg["message"]["content"].as_array() else {
                    return Ok(());
                };
                for block in blocks {
                    match block["type"].as_str() {
                        Some("text") if show_text => {
                            self.text_direct(&msg["message"]["id"], &block["text"])?;
                        }
                        Some("tool_use") => self.update(&json!({
                            "sessionUpdate": "tool_call", "toolCallId": block["id"],
                            "status": "in_progress", "kind": tool_kind(&block["name"])
                        }))?,
                        Some("tool_result") => self.update(&json!({
                            "sessionUpdate": "tool_call_update", "toolCallId": block["tool_use_id"],
                            "status": if block["is_error"] == true { "failed" } else { "completed" }
                        }))?,
                        _ => {}
                    }
                }
            }
            Some("result")
                if msg["origin"]["kind"].is_null() || msg["origin"]["kind"] == "human" =>
            {
                let reason = if msg["is_error"] == true || msg["subtype"] != "success" {
                    "Claude failed. Check login, billing and permission settings."
                } else {
                    "end_turn"
                };
                let usage = json!({
                    "inputTokens": msg["usage"]["input_tokens"],
                    "outputTokens": msg["usage"]["output_tokens"]
                });
                self.finish_direct(reason, usage).await?;
            }
            _ => {}
        }
        Ok(())
    }

    fn withdraw(&mut self, rpc: &Value) -> Result<()> {
        if let Some(i) = self.pending.iter().position(|p| p.rpc == *rpc) {
            let pending = self.pending.remove(i).unwrap();
            self.log.append(Event::Resolved(pending.review.key))?;
        }
        Ok(())
    }
}

fn tool_kind(name: &Value) -> &'static str {
    match name.as_str() {
        Some("Bash" | "commandExecution") => "execute",
        Some("Write" | "Edit" | "fileChange") => "edit",
        Some("Read") => "read",
        Some("Grep" | "Glob" | "webSearch") => "search",
        _ => "other",
    }
}
