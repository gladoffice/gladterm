import type { Child, EngineInterface, On } from 'claude-code'

let link: Child | undefined

async function send($: EngineInterface, data: object) {
  if (!link) return
  try {
    await $.process.send({ token: link, text: JSON.stringify(data) + "\n" })
  } catch {
    disconnect($)
  }
}

function disconnect($: EngineInterface) {
  if (!link) return
  link = undefined
  $.ui.status("GladTerm disconnected. Check the original draft before editing.")
}

async function listen($: EngineInterface, token: Child) {
  let pending = ""
  try {
    while (link) {
      const part = await $.process.read({ token })
      if ("exit" in part || part.stream !== "stdout" || !("text" in part)) break
      pending += part.text
      let end: number
      while ((end = pending.indexOf("\n")) !== -1) {
        const cmd = JSON.parse(pending.slice(0, end))
        pending = pending.slice(end + 1)
        if (cmd.op === "read") {
          const { text, cursor } = await $.prompt.read()
          await send($, { event: "read", text, cursor })
        } else if (cmd.op === "insert" && typeof cmd.text === "string" && cmd.text) {
          const { isFilled, refusal } = await $.prompt.fill({ mode: "insert", text: cmd.text })
          await send($, { event: "insert", isFilled, refusal })
        } else {
          await send($, { event: "error", reason: "Unknown draft operation. Choose read or insert." })
        }
      }
    }
  } finally {
    disconnect($)
  }
}

export function register(on: On) {
  on("classic.SessionStart", async ($, e, next) => {
    const path = await $.env.get("GLADTERM_CLAUDE_SOCKET")
    // socat parses options in its address. Accept only simple absolute Unix paths.
    if (!link && path && /^\/[a-zA-Z0-9._/-]+$/.test(path)) {
      const { token } = await $.process.open({ argv: ["/usr/bin/socat", "-", "UNIX-CONNECT:" + path] })
      link = token
      await send($, { event: "ready" })
      void listen($, token).catch(() => disconnect($))
    }
    return next(e)
  })
  on("prompt.edit", async ($, e, next) => {
    const result = await next(e)
    void send($, { event: "edit", length: result.text.length, cursor: result.cursor })
    return result
  })
  on("prompt.change", ($, e, next) => {
    void send($, { event: "change", length: e.text.length, cursor: e.cursor, origin: e.origin.kind })
    return next(e)
  })
  on("classic.MessageDisplay", ($, e, next) => {
    const { message_id, index, delta, final } = e
    void send($, { event: "message", message_id, index, delta, final })
    return next(e)
  })
  on("classic.PreToolUse", ($, e, next) => {
    void send($, { event: "tool", name: e.tool, phase: "PreToolUse" })
    return next(e)
  })
  on("classic.PostToolUse", ($, e, next) => {
    void send($, { event: "tool", name: e.tool_name, phase: e.hook_event_name })
    return next(e)
  })
  on("classic.PostToolUseFailure", ($, e, next) => {
    void send($, { event: "tool", name: e.tool_name, phase: e.hook_event_name })
    return next(e)
  })
  on("classic.PermissionRequest", ($, e, next) => {
    void send($, { event: "tool", name: e.tool_name, phase: e.hook_event_name })
    return next(e)
  })
  on("classic.PermissionDenied", ($, e, next) => {
    void send($, { event: "tool", name: e.tool_name, phase: e.hook_event_name })
    return next(e)
  })
  on("session.stop", ($, e, next) => {
    void send($, { event: "stop" })
    return next(e)
  })
  on("classic.Interrupt", ($, e, next) => {
    void send($, { event: "interrupt", reason: e.reason })
    return next(e)
  })
  on("turn.complete", ($, e, next) => {
    if (!e.agentId) void send($, { event: "turn", reason: e.reason })
    return next(e)
  })
}
