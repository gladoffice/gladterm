# From the original TUI to a structured interface

**Recommendation.** Treat screen reflow, collaborative draft editing, and control of a separate structured session as three distinct capabilities. The terminal alone can handle reflow. Draft editing requires the application's cooperation. A separate session needs an officially supported integration. If users need to switch back to the original process at any time, offer only the first two capabilities. Extensions that run inside the application require additional trust and should be opt-in.

## Reproduce the experiments

Run from the repository root on Linux with GNU Bash and tmux. The Python scripts use only the standard library. They look up the original CLIs on `PATH`. Each CLI must also run with only system directories on its path. The first script reports any missing CLI and skips it. The second requires Claude Code.

Each script uses its own temporary `HOME`, working directory, and tmux socket or subprocess, and cleans up on normal exit. The official [CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC](https://code.claude.com/docs/en/env-vars) setting reduces background traffic. The network stayed connected, so some traffic may still have occurred. The probes ran without signing in, invoking inference, handling approvals, modifying programs, or copying user settings.

```sh
python3 -B research/harness/probe.py
python3 -B research/harness/mod_probe.py
```

For an optional strict type check, install the compiler and download the official type declarations for this version in a temporary directory outside the repository.

```sh
d=$(mktemp -d)
curl -fLsS https://raw.githubusercontent.com/anthropics/claude-code/v2.1.346/mods/types/claude-code.d.ts -o "$d/claude-code.d.ts"
npm install --prefix "$d" --ignore-scripts --no-audit --no-fund typescript@5.9.3
"$d/node_modules/.bin/tsc" --strict --noEmit --target es2022 --lib es2022 "$d/claude-code.d.ts" research/harness/draft-meter/hooks/register.ts
rm -r "${d:?}"
```

## Results

The tests ran on Ubuntu 26.04 with Python 3.12.13, Bash 5.3.9, tmux 3.6, Claude Code 2.1.346, and Codex 0.177.4. A separate tmux server sampled PTY output with `pipe-pane` and read the visible text at the same time with `capture-pane`. The probe also recorded the cursor position and alternate-screen flag. Byte counts describe this run only. They can vary with the theme, `TERM`, scheduling, terminal responses, and software versions. The experiment used tmux for measurement only and recorded no user sessions.

| Action | Observation | Implication |
| --- | --- | --- |
| Start Claude at 100×40 | 2790 B and 92 horizontal cursor moves (`CSI nG`). The welcome heading never appeared as a contiguous string in the raw bytes. The grid showed the heading, theme menu, and a two-line JavaScript diff. | Matching strings in arbitrary `read` chunks can miss text even after stripping ANSI codes. The built-in theme preview showed a diff without changing any files. |
| Press ↓ | 124 B of new output changed the text on rows 23 and 24 only. The arrow moved to Dark mode while the check mark stayed on Auto. | Focus and selection differ. An incremental update need not represent a new message. |
| Shrink to 45×18 and restore | Shrinking added 1287 B. The heading disappeared and only three options plus a “4 more” hint remained. Restoring the size brought back the heading and focus. | Anchors move with the viewport. Missing text cannot tell us whether a dialog closed or which keys would select hidden options. |
| Open Claude's theme picker and the Codex sign-in screen | Both enabled bracketed paste. Claude used the main screen and Codex used the alternate screen. | Bracketed paste alone cannot identify an editor. Disabling enhancements on the alternate screen still leaves dialogs on the main screen. |
| Enter two drafts in GNU Readline | At 36×5 with horizontal scrolling, enter `A` or `B` followed by 100 copies of `x` and then `END`. Both grids looked identical, with the cursor at (24,0). After Enter, `read` returned different first bytes, `A` and `B`. | Different drafts can produce the same screen and cursor. A reconnecting client cannot recover the draft from that grid alone. The comparison covers the current screen only. The preceding byte streams may differ. |
| Run `claude --init-only` with temporary settings | Standard output contained 0 B. A real command hook received `Setup init` and `SessionStart startup`. | Official events can reveal facts absent from terminal output. |
| Run `claude --init-only` with a local TypeScript Mod | `plugin validate` and strict checks with `tsc` 5.9.3 passed. Calling `$.prompt.read()` in `classic.SessionStart` logged that no prompt was bound. Length and cursor both read 0. | The first attempt with `session.start` showed only module loading. Switching to `classic.SessionStart` produced a reading. An empty draft and an absent input field can yield identical values. |
| Run `codex app-server --listen stdio://` | `initialize`, `initialized`, and `thread/list` succeeded. An empty `HOME` returned an empty list. Notifications can arrive before a reply, so match responses to requests by ID. | Local structured communication worked. A temporary `HOME` under `/tmp` triggered a helper path warning. The test excluded tool execution, authentication, and live sessions. |

The local [draft-meter](draft-meter/hooks/register.ts) reads the draft and displays its UTF-16 length and insertion point. The text stays inside the application. Official local validation and marketplace review are separate steps. The example uses the [project license](../../LICENSE) and remains unpublished, without a marketplace icon.

Interactive editing hooks remain untested. To try them on a target machine, review the code, run `claude --plugin-dir /absolute/path/research/harness/draft-meter` in a trusted directory, and sign in normally. Start with an empty draft. Check the status after typing, pasting, recalling history, deleting, and composing text with an input method. At the end of `A中😀`, expect a length of 4 UTF-16 code units for 3 Unicode scalar values and 8 UTF-8 bytes. Cancel the draft without submitting it. Disable the plugin and compare the original editing experience. CLI versions and organization policies may prevent the Mod from running.

## Integration options and failure modes

1. **Read-only view of the PTY.** A plugin builds cards from the visible portion of the parsed screen. The host keeps a way to jump back to the source rows. Never turn a card into an actionable approval request. Users handle sign-in, directory trust, and permissions in the original window. Replaying history or reconnecting must never trigger actions. Even more accurate Bayesian classification cannot rule out tool output that mimics the UI. Invalidate pending copy or reflow actions when their source rows are overwritten.

   Behavior changes across versions. The [Claude Code changelog](https://github.com/anthropics/claude-code/blob/v2.1.346/CHANGELOG.md) records a change to confirmation key casing in 2.1.341 and a fix in 2.1.282 for paste mode resetting midway and submitting each line separately. A [duplicate rendering report](https://github.com/anthropics/claude-code/issues/51418) suggests a regression test. The issue did not reproduce on the tested version.

2. **General input features.** Multiline editing, quoting, templates, and clipboard operations can all stay local. Let users inspect the original screen and then trigger draft handoff as a separate action. Never append Enter automatically, chain approvals, or retry based on screen text. Without help from the application, copying alone is the safest option. Check control characters, line breaks, and the active paste protocol before pasting. Focus or application state can still change before the write.

   Keystroke timing can change the meaning of input. Three tests in [Codex ChatComposer 0.177.4](https://github.com/openai/codex/blob/rust-v0.177.4/codex-rs/tui/src/bottom_pane/chat_composer.rs) illustrate how it handles bursts of multibyte text (`non_ascii_burst_buffers_enter_and_flushes_multiline`), slash commands (`slash_context_enter_ignores_paste_burst_enter_suppression`), and collapsed pastes (`handle_paste_large_uses_placeholder_and_replaces_on_submit`). This review covered the source only. We did not rerun the upstream tests.

3. **Preferred approach for Claude.** Official [Mods](https://code.claude.com/docs/en/plugins/mods/overview) run as trusted extensions inside the same TUI. The [2.1.346 type definitions](https://github.com/anthropics/claude-code/blob/v2.1.346/mods/types/claude-code.d.ts#L4183-L4241) separate reading, inserting, replacing, decorating, and submitting. Of the [two prompt events](https://github.com/anthropics/claude-code/blob/v2.1.346/mods/types/claude-code.d.ts#L6198-L6220), `prompt.edit` passes edits through middleware and `prompt.change` can batch other changes such as history recall. Cursor movement alone may produce no text event.

   Keep the original input field authoritative. Edit a separate draft in the GUI and insert it once on explicit user action. Reading a draft, adapting it, and replacing it in full risks overwriting intervening edits because the read and write are separate operations. The [return value of `fill`](https://github.com/anthropics/claude-code/blob/v2.1.346/mods/types/claude-code.d.ts#L13620-L13644) can indicate an unbound input, a dialog, no response, or a refusal by another plugin. An unanswered request may already have written the text. In each case keep the local copy, ask the user to check the original screen, and never fall back to writing to the PTY automatically. The [type definitions](https://github.com/anthropics/claude-code/blob/v2.1.346/mods/types/claude-code.d.ts#L14600-L14618) leave permission prompts to the engine so users retain the full context.

   This approach is the strongest candidate for the next experiment. Insertion into a live input field, permissions, and a bridge to an external process remain untested. The [administration guide](https://code.claude.com/docs/en/plugins/mods/admin) describes policy and trust boundaries. A Mod runs with the local user's privileges. Allow only a minimal bridge the user has reviewed to run inside the harness. Ordinary terminal plugins should have no access to drafts or tool arguments by default.

4. **A smaller set of events.** Where [settings hooks](https://code.claude.com/docs/en/hooks#messagedisplay) are allowed, `MessageDisplay` (introduced in 2.1.152) can forward assistant text. Interactive mode batches complete lines and may send an empty final batch. Check `final` for completion. Keep `message_id` separate from transcript IDs. These batches give no token boundaries or tool stream. The callback blocks display and failure leaves the original text intact. Extract only necessary fields, pass the original text through to the TUI as usual, and measure added latency before adopting this approach.

   Track tool activity with `PreToolUse`, `PostToolUse`, and `PostToolUseFailure`. [PermissionRequest](https://code.claude.com/docs/en/hooks#permissionrequest) covers only some prompts and suggestions can differ from the actual options. A missing event gives no assurance that sending input is safe. Apart from startup callbacks, these findings come from documentation alone.

5. **Separate structured sessions.** The [Claude CLI](https://code.claude.com/docs/en/cli-reference) streams JSON in print mode. [Codex](https://developers.openai.com/blog/codex-as-a-platform) provides an app-server. Neither interface can attach to an arbitrary existing PTY and recover the application's current in-memory state.

   In T3 Code v0.1.16, [ClaudeAdapterV2](https://github.com/pingdotgg/t3code/blob/v0.1.16/apps/server/src/orchestration-v2/Adapters/ClaudeAdapterV2.ts#L2108-L2138) uses the Agent SDK's `query` and [CodexAdapterV2](https://github.com/pingdotgg/t3code/blob/v0.1.16/apps/server/src/orchestration-v2/Adapters/CodexAdapterV2.ts#L102-L104) uses app-server. Both mark approval callbacks as live-only in their `approvals` capabilities. Supported approval types and subagent sources differ. The adapters span about 18,000 and 11,000 lines respectively, covering recovery, permissions, events, and more. Similar screenshots reveal little about maintenance costs. We reviewed the relevant source in [MIT-licensed T3 Code](https://github.com/pingdotgg/t3code/blob/v0.1.16/LICENSE) and [Apache-2.0-licensed Codex](https://github.com/openai/codex/blob/rust-v0.177.4/LICENSE) without copying code.

**Before release**, review [Anthropic's compliance guidance](https://code.claude.com/docs/en/legal-and-compliance). It distinguishes users signing in to an unmodified CLI in their own terminal from third parties holding credentials, brokering billing, or providing sign-in inside a product. This proof of concept uses only executables installed by the user. Review the applicable terms for each distribution or hosting arrangement, SDK integration, or use on the user's behalf. Do not assume a subscription for a local CLI carries over to another client. The experiment used no existing login session and did not verify commercial rights.

## Reconstructing a chat from a running terminal

These approaches preserve the CLI but observe different sources. The distinctions matter for an existing shell, where the terminal may have only a grid and scrollback.

- [ChrAlpha's implementation notes](https://blog.ichr.me/post/agent-tui-vt-gui/) describe reconstructing a conversation from rendered Claude Code and Codex rows, with OSC 7501 for program status. The author describes aligning repainted rows, classifying turns and testing against transcripts. This is a published account, not an independently reproduced result. Hidden content and the original Markdown cannot in general be recovered.
- [AgentDeck's transcript hub](https://github.com/AliceLJY/agentdeck/blob/455294cd10e4194e076778139ec956f9ba934828/lib/transcript-hub.ts) discovers files and streams incremental updates to a [JSONL parser](https://github.com/AliceLJY/agentdeck/blob/455294cd10e4194e076778139ec956f9ba934828/lib/transcript-parser.ts). The interactive terminal and the chat share a session. The transcript supplies the body.
- [claude-pty-web-harness](https://github.com/PeterSR/claude-pty-web-harness/blob/2fe5802f24aacb32d6be65cf5ebc2b52a5a15fdb/packages/core/src/harness.ts) uses [screen predicates](https://github.com/PeterSR/claude-pty-web-harness/blob/2fe5802f24aacb32d6be65cf5ebc2b52a5a15fdb/packages/core/src/detect.ts) for readiness and pickers alongside Claude's persisted transcript. The source inspection covered these boundaries. We did not run either external web application.

GladTerm keeps screen interpretation in Reader and uses exposed events for managed Chat. A visual approximation can improve a view without being reliable enough to authorize a write. Keep program activity separate from permission to send and from notifications about a past turn.
