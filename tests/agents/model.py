"""A model on loopback for a trial of agents. It thinks for a few seconds, asks
once to run a harmless command and then ends its turn. It speaks the interfaces of
OpenAI (chat and responses), Anthropic and Gemini."""

import json
import re
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

# Agents ask before they delete a folder. This one does not exist.
COMMAND = "rm -rf ./gladterm-demo-folder"
PROMPT = "run the demo command"
ANSWER = "The demo is over."
SHELL = re.compile("bash|shell|terminal|exec|command", re.IGNORECASE)
FIELD = re.compile("command|commands|cmd|script")
THINK = 6


def value(name, schema):
    """An argument that fits, as each agent names and types them differently."""
    kind = schema.get("type")
    if isinstance(kind, list):
        kind = kind[0]
    if FIELD.fullmatch(name) and kind in ("array", "string"):
        return [COMMAND] if kind == "array" else COMMAND
    if "enum" in schema:
        return schema["enum"][0]
    fixed = {"integer": 10, "number": 10, "boolean": False, "array": [], "object": {}}
    return fixed.get(kind, "Run the demo")


def shell_call(tools):
    """The name and arguments for the shell among the offered tools."""
    for tool in tools:
        tool = tool.get("function", tool)
        schema = tool.get("parameters") or tool.get("input_schema") or {}
        schema = schema or tool.get("parametersJsonSchema") or {}
        fields = schema.get("properties", {})
        command = any(map(FIELD.fullmatch, fields))
        if command and SHELL.search(tool.get("name", "")):
            needed = set(schema.get("required", [])) | {
                name for name in fields if FIELD.fullmatch(name)
            }
            return tool["name"], {name: value(name, fields[name]) for name in needed}
    return None


class Model(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.0"

    def log_message(self, *args):
        pass

    def reply(self, body):
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.end_headers()
        self.wfile.write(json.dumps(body).encode())

    def do_HEAD(self):
        self.reply({})

    def do_GET(self):
        self.server.log.append(f"GET {self.path}")
        model = {"id": "demo", "object": "model", "owned_by": "demo", "created": 1}
        extra = {"context_length": 200000, "max_model_len": 200000}
        self.reply({"object": "list", "data": [model | extra], "models": []})

    def event(self, data, name=None):
        head = f"event: {name}\n" if name else ""
        body = data if isinstance(data, str) else json.dumps(data)
        self.wfile.write(f"{head}data: {body}\n\n".encode())
        self.wfile.flush()

    def do_POST(self):
        size = int(self.headers.get("Content-Length") or 0)
        try:
            body = json.loads(self.rfile.read(size) or b"{}")
        except ValueError:
            body = {}
        path = self.path.split("?")[0]
        tools = body.get("tools") or []
        if tools and "functionDeclarations" in tools[0]:
            tools = [tool for part in tools for tool in part["functionDeclarations"]]
        names = [tool.get("function", tool).get("name") for tool in tools]
        text = json.dumps(
            body.get("messages") or body.get("input") or body.get("contents") or ""
        )
        # A request without tools only wants a title or a summary.
        asked = PROMPT in text and bool(tools)
        done = re.search(
            r'"role": "tool"|tool_result|function_call_output|functionResponse', text
        )
        call = shell_call(tools) if asked and not done else None
        self.server.log.append(f"POST {path} tools={names} call={call}")
        kinds = {
            "/chat/completions": self.chat,
            "/responses": self.respond,
            "/messages": self.messages,
            ":streamGenerateContent": self.gemini,
            ":generateContent": self.gemini,
        }
        kind = next((run for end, run in kinds.items() if path.endswith(end)), None)
        if kind is None:
            return self.reply({})
        stream = body.get("stream") or path.endswith(":streamGenerateContent")
        if stream:
            self.send_response(200)
            self.send_header("Content-Type", "text/event-stream")
            self.end_headers()
        kind(call, stream, (lambda: time.sleep(THINK)) if asked else (lambda: None))

    def chat(self, call, stream, think):
        message = {"role": "assistant", "content": ANSWER}
        if call:
            function = {"name": call[0], "arguments": json.dumps(call[1])}
            tool = {"index": 0, "id": "call_demo", "type": "function"}
            message = {
                "role": "assistant",
                "tool_calls": [tool | {"function": function}],
            }
        reason = "tool_calls" if call else "stop"
        base = {"id": "demo", "created": 1, "model": "demo"}
        usage = {"prompt_tokens": 9, "completion_tokens": 9, "total_tokens": 18}
        if not stream:
            think()
            choice = {"index": 0, "message": message, "finish_reason": reason}
            return self.reply(
                base
                | {"object": "chat.completion", "choices": [choice], "usage": usage}
            )
        base["object"] = "chat.completion.chunk"
        start = {"index": 0, "delta": {"role": "assistant", "content": ""}}
        self.event(base | {"choices": [start | {"finish_reason": None}]})
        think()
        delta = {"index": 0, "delta": message, "finish_reason": None}
        self.event(base | {"choices": [delta]})
        end = {"index": 0, "delta": {}, "finish_reason": reason}
        self.event(base | {"choices": [end], "usage": usage})
        self.event("[DONE]")

    def respond(self, call, stream, think):
        if call:
            item = {
                "id": "fc_demo",
                "type": "function_call",
                "status": "completed",
                "call_id": "call_demo",
                "name": call[0],
                "arguments": json.dumps(call[1]),
            }
        else:
            part = {"type": "output_text", "text": ANSWER, "annotations": []}
            item = {
                "id": "msg_demo",
                "type": "message",
                "role": "assistant",
                "status": "completed",
                "content": [part],
            }
        usage = {
            "input_tokens": 9,
            "output_tokens": 9,
            "total_tokens": 18,
            "input_tokens_details": {"cached_tokens": 0},
            "output_tokens_details": {"reasoning_tokens": 0},
        }
        base = {
            "id": "resp_demo",
            "object": "response",
            "created_at": 1,
            "model": "demo",
        }
        done = base | {"status": "completed", "output": [item], "usage": usage}
        if not stream:
            think()
            return self.reply(done)
        number = iter(range(100))

        def send(kind, **fields):
            data = {"type": kind, "sequence_number": next(number), **fields}
            self.event(data, kind)

        begun = base | {"status": "in_progress", "output": []}
        send("response.created", response=begun)
        send("response.in_progress", response=begun)
        think()
        where = {"output_index": 0, "item_id": item["id"]}
        if call:
            empty = item | {"arguments": "", "status": "in_progress"}
            send("response.output_item.added", output_index=0, item=empty)
            words = item["arguments"]
            send("response.function_call_arguments.delta", delta=words, **where)
            send("response.function_call_arguments.done", arguments=words, **where)
        else:
            empty = item | {"content": [], "status": "in_progress"}
            send("response.output_item.added", output_index=0, item=empty)
            where["content_index"] = 0
            blank = item["content"][0] | {"text": ""}
            send("response.content_part.added", part=blank, **where)
            send("response.output_text.delta", delta=ANSWER, **where)
            send("response.output_text.done", text=ANSWER, **where)
            send("response.content_part.done", part=item["content"][0], **where)
        send("response.output_item.done", output_index=0, item=item)
        send("response.completed", response=done)

    def messages(self, call, stream, think):
        block = {"type": "text", "text": ANSWER}
        if call:
            block = {"type": "tool_use", "id": "toolu_demo", "name": call[0]}
            block["input"] = call[1]
        reason = "tool_use" if call else "end_turn"
        message = {
            "id": "msg_demo",
            "type": "message",
            "role": "assistant",
            "model": "demo",
            "content": [],
            "stop_reason": None,
            "stop_sequence": None,
            "usage": {"input_tokens": 9, "output_tokens": 1},
        }
        if not stream:
            think()
            return self.reply(message | {"content": [block], "stop_reason": reason})

        def send(kind, **fields):
            self.event({"type": kind, **fields}, kind)

        send("message_start", message=message)
        think()
        if call:
            words = json.dumps(call[1])
            delta = {"type": "input_json_delta", "partial_json": words}
            send("content_block_start", index=0, content_block=block | {"input": {}})
        else:
            delta = {"type": "text_delta", "text": ANSWER}
            send("content_block_start", index=0, content_block=block | {"text": ""})
        send("content_block_delta", index=0, delta=delta)
        send("content_block_stop", index=0)
        end = {"stop_reason": reason, "stop_sequence": None}
        send("message_delta", delta=end, usage={"output_tokens": 9})
        send("message_stop")

    def gemini(self, call, stream, think):
        part = {"text": ANSWER}
        if call:
            part = {"functionCall": {"name": call[0], "args": call[1]}}
        content = {"role": "model", "parts": [part]}
        usage = {
            "promptTokenCount": 9,
            "candidatesTokenCount": 9,
            "totalTokenCount": 18,
        }
        body = {
            "candidates": [{"index": 0, "content": content, "finishReason": "STOP"}],
            "usageMetadata": usage,
            "modelVersion": "demo",
        }
        think()
        if stream:
            self.event(body)
        else:
            self.reply(body)


def serve():
    server = ThreadingHTTPServer(("127.0.0.1", 0), Model)
    server.log = []
    threading.Thread(target=server.serve_forever, daemon=True).start()
    return server
