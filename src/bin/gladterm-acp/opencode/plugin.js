// Tells GladTerm which conversation this window of OpenCode shows. GladTerm
// loads it for one process only and never installs it.
import { Plugin } from "@opencode/plugin/tui"
import { createEffect } from "solid-js"
import * as fs from "node:fs"

export default Plugin.define({
  id: "gladterm.route",
  setup(context) {
    const { report, own } = context.options
    // Programs that OpenCode starts, such as its service or another OpenCode
    // in a tool, get what the user had.
    if (typeof own === "string") process.env.OPENCODE_CLI_CONFIG_CONTENT = own
    else delete process.env.OPENCODE_CLI_CONFIG_CONTENT
    let again
    const tell = (row, tries) => {
      clearTimeout(again)
      try {
        // Without a reader this must fail and not wait.
        const { O_WRONLY, O_NONBLOCK = 0 } = fs.constants
        const file = fs.openSync(report, O_WRONLY | O_NONBLOCK)
        try {
          fs.writeSync(file, JSON.stringify(row) + "\n")
        } finally {
          fs.closeSync(file)
        }
      } catch {
        // Windows refuses a report that follows another one at once.
        if (process.platform === "win32" && tries) again = setTimeout(tell, 20, row, tries - 1)
      }
    }
    const model = () => {
      try {
        const { providerID, modelID } = context.ui.model.current()
        return { providerID, modelID }
      } catch {}
    }
    createEffect(() => {
      const route = context.ui.router.current()
      const row = {
        pid: process.pid,
        version: context.app.version,
        type: route.type,
        session: route.sessionID,
        model: model(),
      }
      tell(row, 10)
    })
  },
})
