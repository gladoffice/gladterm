"""Optional Claude Agent SDK transport for GladTerm's structured Chat."""

import asyncio
import json
import sys

import anyio
from claude_agent_sdk import (
    AssistantMessage,
    ClaudeAgentOptions,
    ClaudeSDKClient,
    PermissionResultAllow,
    PermissionResultDeny,
    ResultMessage,
    StreamEvent,
    TextBlock,
    ToolResultBlock,
    ToolUseBlock,
    UserMessage,
)


def send(kind, **fields):
    print(json.dumps({"type": kind, **fields}), flush=True)


def forward(message):
    # Keep tool inputs on the live permission channel. Skip tool output,
    # thinking, prompt echoes and nested agents' conversation text.
    if isinstance(message, ResultMessage):
        if (message.origin or {}).get("kind") in (None, "human"):
            send(
                "result",
                subtype=message.subtype,
                is_error=message.is_error,
                usage=message.usage,
            )
    elif isinstance(message, StreamEvent) and not message.parent_tool_use_id:
        event = message.event
        if event["type"] == "message_start":
            send("stream_event", event={"type": "message_start"})
        elif event.get("delta", {}).get("type") == "text_delta":
            send("stream_event", event={"delta": event["delta"]})
    elif (
        isinstance(message, (AssistantMessage, UserMessage))
        and not message.parent_tool_use_id
    ):
        blocks = []
        assistant = isinstance(message, AssistantMessage)
        for part in message.content:
            if assistant and isinstance(part, TextBlock):
                blocks.append({"type": "text", "text": part.text})
            elif isinstance(part, ToolUseBlock):
                blocks.append({"type": "tool_use", "name": part.name, "id": part.id})
            elif isinstance(part, ToolResultBlock):
                blocks.append(
                    {
                        "type": "tool_result",
                        "tool_use_id": part.tool_use_id,
                        "is_error": part.is_error,
                    }
                )
        if blocks:
            send("assistant" if assistant else "user", message={"content": blocks})


async def main():
    loop = asyncio.get_running_loop()
    reader = asyncio.StreamReader(limit=512 * 1024)
    await loop.connect_read_pipe(
        lambda: asyncio.StreamReaderProtocol(reader), sys.stdin.buffer
    )
    pending = {}

    async def review(name, args, context):
        key = context.tool_use_id
        if not key or key in pending:
            return PermissionResultDeny(
                message="Cannot identify a unique tool request."
            )
        answer = pending[key] = loop.create_future()
        try:
            send(
                "control_request",
                request_id=key,
                request={
                    "subtype": "can_use_tool",
                    "tool_use_id": key,
                    "tool_name": name,
                    "input": args,
                },
            )
            if await answer:
                return PermissionResultAllow(updated_input=args)
            return PermissionResultDeny(message="Permission denied by user.")
        except asyncio.CancelledError:
            send("control_cancel_request", request_id=key)
            raise
        finally:
            del pending[key]

    options = ClaudeAgentOptions(
        can_use_tool=review,
        permission_mode="default",
        include_partial_messages=True,
        setting_sources=["user"],
    )

    async def receive():
        async for message in client.receive_messages():
            forward(message)
        tasks.cancel_scope.cancel()

    async with ClaudeSDKClient(options) as client, anyio.create_task_group() as tasks:
        tasks.start_soon(receive)
        async for line in reader:
            msg = json.loads(line)
            if msg["type"] == "user":
                await client.query(msg["message"]["content"])
            elif msg["type"] == "control_response":
                reply = msg["response"]
                answer = pending.get(reply["request_id"])
                if answer and not answer.done():
                    answer.set_result(
                        reply["subtype"] == "success"
                        and reply["response"]["behavior"] == "allow"
                    )
            elif msg["type"] == "control_request":
                kind = msg["request"]["subtype"]
                if kind == "initialize":
                    send(
                        "control_response",
                        response={
                            "request_id": msg["request_id"],
                            "subtype": "success",
                        },
                    )
                elif kind == "interrupt":
                    await client.interrupt()
        tasks.cancel_scope.cancel()


asyncio.run(main())
