# Launching other ACP agents

For the [current terminal pane](agents.md#bash-and-zsh-shortcuts), use `gladterm inline` in place of `gladterm run` in these examples. Running an original ACP CLI in the terminal leaves its TUI open. Right-click its tab and choose **New ACP conversation** to start a separate conversation in a new tab.

In a local desktop window, hover over **+**. Each time the launcher opens, it checks for installed programs, including Claude Code, Codex and OpenCode. Only executable files appear. Select a destination, then click the agent. An agent whose [terminal program GladTerm recognizes](agents.md#launch-from-the-desktop) starts there. Right-click it and choose the entry that ends in **ACP** for Chat over ACP. Agents with only an ACP command start Chat at once. Hover over the agent to check what a click runs. The menu checks executable paths without running agents or signing you in. It skips the VS Code Copilot installer shim. An executable name alone cannot establish compatibility.

GladTerm checks absolute directories on the desktop PATH, then `~/.local/bin`, then the default NVM Node.js installation under `$NVM_DIR` or `~/.nvm`. Numeric defaults such as `24`, `24.21` and `v24.21.0` select the newest matching installation. The aliases `node` and `stable` select the newest installed version. For other aliases, start GladTerm from a shell with the desired version on PATH. The search continues in `~/.cargo/bin`, `~/.bun/bin`, `~/.local/share/pnpm` and `~/.npm-global/bin`. OpenCode, Kimi Code and Grok also check their own `~/.opencode/bin`, `~/.kimi-code/bin` and `~/.grok/bin` directories, respectively. A menu launch passes the program's absolute path to the service, so an npm launcher such as `codebuddy --acp` can use its own Node.js installation.

The [desktop presets](../native-ui/src/tabs/launcher/acp.rs) cover 46 distinct executable names, combining duplicate registry entries for Kimi and OpenCode. Google Antigravity uses the [official `agy acp` command](https://antigravity.google/docs/cli/acp/). Antigravity and OpenCode appear in that order at the end of the first row when installed. Hover over OpenCode to see `OpenCode TUI    opencode`. A click starts this terminal program. **OpenCode ACP** in the context menu runs `opencode acp`. Claude Agent and Codex ACP require their separate adapters. If Claude Code or Codex is installed too, find them in the context menu of its icon. The regular Claude Code and Codex shortcuts still run the native TUIs. If you install a program into a directory already on PATH, reopen the launcher. If you change PATH, restart the desktop from that environment. Shell aliases and functions are local to the shell. Use the command line for a custom executable or different arguments.

First install and sign in to a trusted agent using its own instructions. In a project directory, start a new conversation with the installed executable. Put its ACP arguments after the second `--` separator.

```sh
gladterm run freehand --acp -- acp
gladterm run kimi --acp -- acp
gladterm run qodercli --acp -- --acp
gladterm run gemini --acp -- --acp
gladterm run qwen --acp -- --acp --experimental-skills
```

For OpenCode, Claude Agent and Codex, use the [built-in commands](agents.md#two-way-acp). These three have integration tests. A running TUI cannot be transferred into a new ACP session by launching another program.

[Freehand 0.1.4 or newer](https://github.com/microsoft/FreeHand/blob/main/docs/acp.md) uses `freehand acp`. Sign in first with `freehand login`. Freehand can execute local commands without asking for permission through ACP. Use it only in a trusted environment. To isolate a project, use a container or VM.

## Custom ACP launchers

Open **Settings → Agents** and choose **ACP**, or press **Ctrl+,**, **Ctrl+5** and **Alt+2**. The list starts with installed agents. The presets of other programs are under **Not installed**. The switch of an agent [hides it in the **+** menu](agents.md#choose-and-change-agents). Use **Create** for another command, or select a preset to override its command and branding. Only configure programs you trust. Checking an adapter runs the selected executable with your account's permissions.

| Field | Example | Behavior |
|---|---|---|
| ID | `my-agent` | Use the foreground CLI command name to get the Chat action in Terminal. A blank new ID uses the executable filename, on Windows without the extension. The ID of a preset cannot be changed. |
| Name | `My Agent` | Appears in the New menu, tab and Chat. |
| File path | `/opt/My Agent/bin/my-agent` | Enter the executable name or absolute path without quotes. |
| argv | `serve --stdio --profile 'Local work'` | Use quotes for arguments containing spaces. On Windows a backslash is an ordinary character, except directly before a double quote. No shell is invoked. Variables, globs and pipes are literal. Use the agent's own authentication configuration. Arguments appear in tooltips and are saved as plain text. |
| SVG | `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><circle cx="8" cy="8" r="7" fill="teal"/></svg>` | Paste optional vector artwork up to 256 KiB. Check the preview. External files and embedded raster images are disabled. |

**Check adapter** or **Ctrl+Enter** requests ACP v1 initialization only, with a 90-second timeout. It does not create a session or send a prompt. A successful response does not test login or model access. **Save** or **Ctrl+S** makes the launcher available in all windows. **Discard** drops unsaved changes to the form. **Esc** closes Settings once you have saved or discarded your changes. Hover over **+** and click the logo to start a new conversation. If the agent also has a terminal program, right-click the logo and choose the entry that ends in **ACP**. An override changes only the ACP command. The **TUI** tab has the terminal program.

Select a saved entry and use **Reset** to restore a built-in launcher, which stays on or off, or **Remove** to delete a custom one. Confirm the change. Existing processes keep their launch arguments. Only the fields that differ from the preset are saved, in `acp.json` in the [profile configuration directory](guide/configuration.md). Explicit command-line launches use their own arguments.

## Finding an entry point

These candidates come from the [ACP registry](https://github.com/agentclientprotocol/registry) and its [distribution metadata](https://cdn.agentclientprotocol.com/registry/v1/latest/registry.json) as of December 16, 2026. Entries include community bridges and legacy IDs. A listing does not establish compatibility, vendor endorsement or rights to redistribute a logo.

Agent names link to the registry artwork for identification. The [registry requires monochrome icons](https://github.com/agentclientprotocol/registry/blob/main/CONTRIBUTING.md). All builds use the same [bundled color marks](../NOTICE.md#product-names-trademarks-and-fair-use) where available across New, tabs and Chat. Some entries use a product family logo, including Kimi for Kimi Code, Snowflake for Cortex Code and LangChain for DeepAgents. The table shows Linux x86-64 executable names where available, otherwise package names. On macOS and Windows, the menu looks for GitLab Duo, Poolside and siGit Code under the names their installers use: `duo`, `pool` and `sigit`. For a package, look up the installed command in its documentation. Package names and registry IDs are not necessarily commands. Check your version's help before using these arguments. If no arguments are listed, omit the separator. GladTerm expects an ACP v1 server on standard input and output. A server may omit model, usage or task data.

| Agent | Registry ID | Executable or package | Arguments |
|---|---|---|---|
| [Amp](https://cdn.agentclientprotocol.com/registry/v1/latest/amp-acp.svg) | `amp-acp` | `amp-acp` | — |
| [Antigravity](https://cdn.agentclientprotocol.com/registry/v1/latest/antigravity-acp.svg) | `antigravity-acp` | `agy` | `acp --process-per-session` |
| [DeepSeek Harness](https://github.com/deepseek-ai/deepseek-harness/blob/master/docs/cli-help.md) | local preset | `dsh` | `--profile acp` |
| [Auggie CLI](https://cdn.agentclientprotocol.com/registry/v1/latest/auggie.svg) | `auggie` | `@augmentcode/auggie` (package) | `--acp` |
| [Autohand Code](https://cdn.agentclientprotocol.com/registry/v1/latest/autohand.svg) | `autohand` | `autohand` | `--acp` |
| [Bob](https://cdn.agentclientprotocol.com/registry/v1/latest/bob.svg) | `bob` | `@ibm/bob` (package) | `acp` |
| [Claude Agent](https://cdn.agentclientprotocol.com/registry/v1/latest/claude-acp.svg) | `claude-acp` | `claude-agent-acp` | — |
| [Cline](https://cdn.agentclientprotocol.com/registry/v1/latest/cline.svg) | `cline` | `cline` (package) | `--acp` |
| [CodeBuddy Code](https://cdn.agentclientprotocol.com/registry/v1/latest/codebuddy-code.svg) | `codebuddy-code` | `@tencent-ai/codebuddy-code` (package) | `--acp` |
| [Codex](https://cdn.agentclientprotocol.com/registry/v1/latest/codex-acp.svg) | `codex-acp` | `@agentclientprotocol/codex-acp` (package) | — |
| [Cortex Code](https://cdn.agentclientprotocol.com/registry/v1/latest/cortex-code.svg) | `cortex-code` | `cortex` | `acp serve` |
| [Corust Agent](https://cdn.agentclientprotocol.com/registry/v1/latest/corust-agent.svg) | `corust-agent` | `corust-agent-acp` | — |
| [crow-cli](https://cdn.agentclientprotocol.com/registry/v1/latest/crow-cli.svg) | `crow-cli` | `crow-cli` | `acp` |
| [Cursor](https://cdn.agentclientprotocol.com/registry/v1/latest/cursor.svg) | `cursor` | `cursor-agent` | `acp` |
| [DeepAgents](https://cdn.agentclientprotocol.com/registry/v1/latest/deepagents.svg) | `deepagents` | `deepagents-acp` (package) | — |
| [Devin](https://cdn.agentclientprotocol.com/registry/v1/latest/devin.svg) | `devin` | `devin` | `acp` |
| [DimCode](https://cdn.agentclientprotocol.com/registry/v1/latest/dimcode.svg) | `dimcode` | `dimcode` (package) | `acp` |
| [Dirac](https://cdn.agentclientprotocol.com/registry/v1/latest/dirac.svg) | `dirac` | `dirac-cli` (package) | `--acp` |
| [Factory Droid](https://cdn.agentclientprotocol.com/registry/v1/latest/factory-droid.svg) | `factory-droid` | `droid` (package) | `exec --output-format acp-daemon` |
| [fast-agent](https://cdn.agentclientprotocol.com/registry/v1/latest/fast-agent.svg) | `fast-agent` | `fast-agent-acp` (package) | `-x` |
| [Freehand](https://github.com/microsoft/FreeHand/blob/main/docs/acp.md) | local preset | `freehand` | `acp` |
| [Gemini CLI](https://cdn.agentclientprotocol.com/registry/v1/latest/gemini.svg) | `gemini` | `@google/gemini-cli` (package) | `--acp` |
| [GitHub Copilot](https://cdn.agentclientprotocol.com/registry/v1/latest/github-copilot-cli.svg) | `github-copilot-cli` | `@github/copilot` (package) | `--acp` |
| [GitLab Duo](https://cdn.agentclientprotocol.com/registry/v1/latest/gitlab-duo.svg) | `gitlab-duo` | `duo-linux-x64` | `acp` |
| [GLM Agent](https://cdn.agentclientprotocol.com/registry/v1/latest/glm-acp-agent.svg) | `glm-acp-agent` | `glm-acp-agent` (package) | — |
| [goose](https://cdn.agentclientprotocol.com/registry/v1/latest/goose.svg) | `goose` | `goose` | `acp` |
| [Grok Build](https://cdn.agentclientprotocol.com/registry/v1/latest/grok-build.svg) | `grok-build` | `@xai-official/grok` (package) | `agent stdio` |
| [Harn](https://cdn.agentclientprotocol.com/registry/v1/latest/harn.svg) | `harn` | `harn` | `serve acp` |
| [Junie](https://cdn.agentclientprotocol.com/registry/v1/latest/junie.svg) | `junie` | `junie` | `--acp=true` |
| [Kilo](https://cdn.agentclientprotocol.com/registry/v1/latest/kilo.svg) | `kilo` | `kilo` | `acp` |
| [Kimchi](https://cdn.agentclientprotocol.com/registry/v1/latest/kimchi.svg) | `kimchi` | `kimchi` | `--mode acp` |
| [Kimi CLI (Legacy)](https://cdn.agentclientprotocol.com/registry/v1/latest/kimi.svg) | `kimi` | `kimi` | `acp` |
| [Kimi Code](https://cdn.agentclientprotocol.com/registry/v1/latest/kimi-code.svg) | `kimi-code` | `@moonshot-ai/kimi-code` (package) | `acp` |
| [Kiro CLI](https://cdn.agentclientprotocol.com/registry/v1/latest/kiro.svg) | `kiro` | `kiro-cli` | `acp` |
| [MiniMax Code](https://cdn.agentclientprotocol.com/registry/v1/latest/minimax-code.svg) | `minimax-code` | `@minimax-ai/code-acp` (package) | `acp` |
| [Minion Code](https://cdn.agentclientprotocol.com/registry/v1/latest/minion-code.svg) | `minion-code` | `minion-code` (package) | `acp` |
| [Mistral Vibe](https://cdn.agentclientprotocol.com/registry/v1/latest/mistral-vibe.svg) | `mistral-vibe` | `vibe-acp` | — |
| [Muse Code](https://cdn.agentclientprotocol.com/registry/v1/latest/muse-code.svg) | `muse-code` | `muse` | `acp` |
| [Nova](https://cdn.agentclientprotocol.com/registry/v1/latest/nova.svg) | `nova` | `@compass-ai/nova` (package) | `acp` |
| [OpenCode](https://cdn.agentclientprotocol.com/registry/v1/latest/opencode.svg) | `opencode` | `opencode` | `acp` |
| [OpenCode (legacy ID)](https://cdn.agentclientprotocol.com/registry/v1/latest/opencode-v2.svg) | `opencode-v2` | `opencode` | `acp` |
| [pi ACP](https://cdn.agentclientprotocol.com/registry/v1/latest/pi-acp.svg) | `pi-acp` | `pi-acp` (package) | — |
| [Poolside](https://cdn.agentclientprotocol.com/registry/v1/latest/poolside.svg) | `poolside` | `pool-linux-amd64` | `acp` |
| [Qoder CLI](https://cdn.agentclientprotocol.com/registry/v1/latest/qoder.svg) | `qoder` | `@qoder-ai/qodercli` (package) | `--acp` |
| [Qwen Code](https://cdn.agentclientprotocol.com/registry/v1/latest/qwen-code.svg) | `qwen-code` | `@qwen-code/qwen-code` (package) | `--acp --experimental-skills` |
| [siGit Code](https://cdn.agentclientprotocol.com/registry/v1/latest/sigit.svg) | `sigit` | `sigit-linux-amd64` | — |
| [Stakpak](https://cdn.agentclientprotocol.com/registry/v1/latest/stakpak.svg) | `stakpak` | `stakpak` | `acp` |
| [VT Code](https://cdn.agentclientprotocol.com/registry/v1/latest/vtcode.svg) | `vtcode` | `vtcode` | `acp` |
