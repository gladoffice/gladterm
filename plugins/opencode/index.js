// OpenCode 2 server plugin. Keep only the fields needed by opencode.chat.lua.
import { Plugin } from "@opencode/plugin"
import { constants, open } from "node:fs/promises"

function fields(event, data) {
  switch (event) {
    case "session.created":
    case "session.execution.started":
    case "session.execution.succeeded":
    case "session.execution.interrupted":
    case "session.execution.failed":
      return {}
    case "session.inbox.enqueued":
      // Do not store prompts or synthetic messages, such as shell output.
      return data.item.type === "user" ? {} : undefined
    case "session.text.delta":
    case "session.text.ended":
      return { id: data.assistantMessageID + "-" + data.ordinal, text: data.delta ?? data.text }
    case "session.tool.input.started":
    case "session.tool.called":
    case "session.tool.success":
    case "session.tool.failed":
      return { id: data.assistantMessageID + "-" + data.id, name: data.name }
    case "session.shell.started":
    case "session.shell.ended":
      return { id: data.shell.id, name: "Shell", exit: data.shell.exit }
    case "permission.asked":
    case "permission.replied":
      return { id: data.requestID ?? data.id }
  }
}

async function observe(ctx, path, session, signal) {
  const file = await open(path, constants.O_WRONLY | constants.O_APPEND | constants.O_NOFOLLOW)
  try {
    const full = '{"event":"log.full"}\n'
    let remaining = 1024 * 1024 - (await file.stat()).size - full.length
    if (remaining < 0) return
    for await (const { type, data } of ctx.event.subscribe({ signal })) {
      if (data?.sessionID !== session) continue
      const selected = fields(type, data)
      if (!selected) continue
      const line = JSON.stringify({ event: type, session, ...selected }) + "\n"
      remaining -= Buffer.byteLength(line)
      if (remaining < 0) {
        await file.writeFile(full)
        return
      }
      await file.writeFile(line)
    }
  } finally {
    await file.close()
  }
}

export default Plugin.define({
  id: "gladterm.observer",
  setup(ctx) {
    const { GLADTERM_OPENCODE_SESSION: session, GLADTERM_OPENCODE_LOG: path } = process.env
    if (!session || !path || ctx.location.directory !== process.cwd()) return
    const controller = new AbortController()
    observe(ctx, path, session, controller.signal).catch(error => {
      if (!controller.signal.aborted) console.error("GladTerm observer stopped", error)
    })
    return () => controller.abort()
  },
})
