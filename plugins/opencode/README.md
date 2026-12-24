# GladTerm Chat adapter for OpenCode 2

To send messages directly from a separate composer, use [`gladterm run opencode --acp`](../../docs/agents.md#two-way-acp). For daily use, [Chat of the original TUI](../../docs/agents.md#opencode-in-chat) is built in and needs nothing from this folder. The Lua adapter below is an example of an adapter with a plugin of its own.

This setup was tested on Linux with OpenCode 2.0.32. Build the CLI, daemon and GPUI client from this repository first. Make sure the daemon can find `opencode` on its `PATH`. From the repository root, install both files and start OpenCode.

```bash
./gladterm plugin install plugins/opencode.chat.lua
install -Dm644 plugins/opencode/index.js \
  "${XDG_CONFIG_HOME:-$HOME/.config}/gladterm/plugins/opencode/index.js"
./gladterm run opencode
```

Draft a message in Chat. Click **Copy**, press **F6** to return to OpenCode and paste with **Ctrl+Shift+V**. Check the prompt and press **Enter**. Press **F6** again to see the reply and tool cards. Always handle permission requests in OpenCode. Chat omits the Send button because the adapter cannot verify an empty prompt in OpenCode's full-screen interface.

- The [Lua adapter](../opencode.chat.lua) starts `opencode --standalone --session ID` in a new PTY. Each launch gets a unique session ID and its own private OpenCode server. Chat follows only that initial session, even if you switch tabs inside OpenCode, open another session or start a subtask.
- The [observer plugin](index.js) subscribes to updates through OpenCode's [official server events API](https://opencode.ai/docs/build/plugins/server/#events). OpenCode loads the JavaScript itself, so you can skip installing Node and npm packages. The adapter overrides any existing `OPENCODE_CONFIG_CONTENT` value for this launch only. It leaves your configuration files and both the project and global OpenCode plugin directories untouched.
- The event file records assistant replies, submission markers, session and message IDs, tool names and states, and permission request IDs. It omits user prompts, attachments, tool arguments, command output and the contents of permission requests. Assistant replies can still contain sensitive information. When the log reaches 1 MiB, continue in Terminal or start a new session. GladTerm removes the log when the PTY closes. OpenCode manages its own storage separately.
- If Chat shows no new messages after you send one, press **F6** to inspect OpenCode. Check the version, the installation path for `index.js` above and the plugin configuration. **F5** reloads only Lua. Start a new session after replacing the observer plugin.

Run `native-ui/tests/run.sh tests/opencode_live.py` for the integration test. It uses a temporary `HOME`, Xvfb, the real OpenCode TUI and a test model that responds over the loopback interface. It needs no account or API key. The test copies a draft through the UI, pastes and sends it in the TUI, then copies the Markdown code block from the reply in Chat.

To uninstall, run `./gladterm plugin remove opencode.chat.lua` and delete `opencode/index.js` from the plugin directory shown above.
