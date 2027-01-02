# Chat and agents

## Open Chat from your shell

In a fresh local shell, run the program normally. The original interface appears first. Finish sign-in and project trust prompts there.

- Type `claude`, `codex` or `opencode` in a default Bash or Zsh shell. Click **Chat** or press **F6** to use the same managed conversation. Use **F6** again to return to the CLI. Exiting returns control to the shell.
- On Linux, run `agy`. **Chat** then shows the [conversation of this terminal](#antigravity-in-its-terminal).
- Run `codebuddy`, `qodercli`, `dsh` or another recognized [ACP program](acp-agents.md). Right-click its tab and choose **New ACP conversation**, or find it in the command palette, to start a separate conversation in a new tab using the foreground program's working directory. History, input and approvals stay in the original TUI, which keeps running in its own tab.
- For a direct ACP session in the current shell, run `gladterm inline opencode --acp`. Use `gladterm inline NAME --acp -- ARG ...` for custom arguments. Exit ACP when idle to return to the shell.

The desktop looks at the local foreground process and known interpreter scripts. Arbitrary wrappers and remote process names may be unavailable. For a recognized native Claude Code or Codex process, switching views never starts another program. **Chat** is on the left and **Terminal** is on the right. Other ACP programs and ACP conversations have no such switch.

Chat also opens for a `claude` that is already running without this integration, for example after `command claude`. It shows the recent messages, follows `/clear` and `/resume` to the new conversation and keeps your draft. If Chat closes, continue in Terminal. Use **F6** for decisions and to check delivery.

- **What appears.** Your messages and those of Claude, from up to the last 4 MiB of the transcript. While Chat is open, it leaves out a single entry larger than that, such as one with a big picture. If more than 32 MiB arrive between two looks, it leaves out everything before the last 4 MiB. A command beside an entry that was left out can look finished until its result arrives. Chat also shows commands that Claude Code runs itself and what they printed, such as `/context`. `/skills`, `/cost` and other panels leave nothing in the transcript, so they appear only in the original screen.
- **Pictures and files.** In a local conversation, pictures that you pasted into Claude Code, pictures that it read with its Read tool and pictures that it sends you show small previews. Click one to open it in Editor. Right-click it, or press the **Menu** key on it, to open it elsewhere, copy or save it with the same entries as [in the terminal](guide/terminal.md#limits). **Open with default app** and **Copy path** use the file that Claude Code sent. A picture from the conversation itself, such as a pasted one, gets a file as in the terminal. Without a preview, it has no such entries. A picture that was read looks as Claude Code saw it if the conversation contains it. Otherwise Chat shows and uses the file as it is now. Save for a picture without a file of its own, such as a pasted one, asks where to keep it. Files that Claude Code sends appear as its message, with the caption and the size of each file. A video that it sends also has a small preview, with a picture from the video. Click it to [play the video](guide/workspace.md#play-a-video) in Editor. **Open in Editor** in its menu shows the video without playing it. A file that is missing shows only its name. The findings of a review appear as a list. Pictures that are on the screen of the terminal and not in the conversation appear in a row above Chat. Chat never loads a picture from the web, and a picture link in an answer stays a link.
- **Follow-ups.** Chat and local history search include follow-ups that Claude accepts between tool calls. They skip pending queue entries, background notifications and messages from other agents.
- **Background sessions.** If `/resume` or the list of agents opens a background session in this terminal, Claude Code does not say which one it shows. Chat then closes instead of sending your message to a conversation that you do not see. GladTerm notices this only on this computer, not over SSH.
- **Without events.** A shared Codex server can hold unrelated threads. Without a verified event source, Chat shows only the current terminal viewport and cannot reconstruct off-screen history or display structured tool events.

**How it works.** Opening Chat checks the local foreground job again. GladTerm matches the PID and process start time against the session metadata of Claude Code and reads that session's JSONL transcript. If its shell set another `CLAUDE_CONFIG_DIR`, GladTerm reads that folder instead. Sending still requires a matching foreground program and an empty native prompt. The terminal service checks the foreground process group and screen revision before writing.

### Antigravity in its terminal

On Linux, Chat and Terminal show the same conversation of a local Google Antigravity CLI, whether you started `agy` from the **+** menu or typed it in a shell. GladTerm installs no hooks and changes none of its files.

- **The conversation.** The program locks a file of the conversation it shows. GladTerm looks at the locks of exactly this process and reads the transcript in the same data folder. Chat follows `/new`, `/resume` and `/rewind`. A program that just started has no conversation yet, so Chat is empty and takes the first message. GladTerm sends it only while the screen still shows nothing but the welcome and the process has opened no conversation. If no conversation appears within 15 seconds, GladTerm asks you to check Terminal. It keeps your text and never sends it again on its own. Otherwise there is no Chat without exactly one lock, and Terminal works as usual. If another terminal has the conversation open, GladTerm says so.
- **What appears.** Your messages, answers, tool calls with their command or file, errors and plans. Reasoning stays hidden. Messages that wait for the end of a turn in Terminal stand above the composer as **Queued**, if the screen shows them in the layout that GladTerm knows. Antigravity saves an answer when it is complete, so Chat shows whole answers instead of streaming them. An edit shows its file. Click it to show the [changes](#follow-what-the-agent-is-doing). On opening, Chat reads up to the last 4 MiB, and it leaves out a single entry larger than that.
- **Sending.** GladTerm types your message into the empty prompt of an idle Antigravity and checks the screen again right before. During a turn, with a draft in the original prompt, a dialog or an unknown screen, your text stays in Chat. Messages that start with `/` or `!` belong in Terminal.
- **Dialogs.** The approval of a command or a new file and questions with options open as [forms](#answer-questions-and-permission-requests-in-chat), if the transcript holds exactly one matching request. For a permission every character must agree, and the form adds what the dialog leaves out: the folder of a command, and that a new file replaces one that exists by then. A command that leaves the sandbox or stays in the background, and a call with arguments that GladTerm does not know, open as the original prompt, like all other dialogs. While a subagent waits for an approval, Antigravity keeps its own prompt. Chat then shows that an approval is needed and sends no messages until you answer the request in the original prompt or in Terminal.

The state comes from the program's own [OSC 7501 report](#status-of-agents-without-events). GladTerm was developed with the screens of version 1.6.4. On macOS and Windows no simple way tells which conversation a process holds, so `agy` has no Chat for its terminal there. A conversation [over ACP](acp-agents.md) is a separate one on every system.

### Bash and Zsh shortcuts

The [helper](../shell/gladterm-chat.sh) loads after shell settings and defines functions for Claude Code, Codex and OpenCode. Bash reads your .bashrc. Zsh installs the helper at the first prompt. GladTerm leaves your dotfiles and PATH unchanged.

- Simple aliases like `alias cc=claude` and `alias cx=codex` use the shortcuts. An existing alias or function named `claude`, `codex` or `opencode` wins. A wrapper that calls the bare name may itself call the shortcut.
- Codex also uses the same private event stream as **New Codex** when you pass only interactive model, sandbox, approval or search options. Supported options are `-m`/`--model`, `-s`/`--sandbox`, `-a`/`--ask-for-approval`, `--search`, `--yolo` and `--dangerously-bypass-approvals-and-sandbox`. GladTerm passes your options to the TUI unchanged. The last two disable Codex safeguards and are never added automatically. `codex resume` and `codex resume ID` without other arguments work the same way. When Codex exits, the terminal usually shows the command that continues the conversation.
- OpenCode gets [Chat](#opencode-in-chat) without arguments and with `--continue`, `--session`, `--prompt` and `--auto`. Its subcommands and other options run as usual.
- Other arguments, pipelines, redirection and noninteractive scripts retain their original behavior. Use `command claude`, `command codex` or `command opencode` for direct execution. If startup fails, check the error in Terminal before trying again.
- Set `GLADTERM_CHAT_SHORTCUTS=0` before opening the desktop to opt out. Explicit commands, remote launches, detached launches and custom PTY startup programs skip automatic setup. After handing a local shell to another host, use `command` to bypass a shortcut in that existing shell.
- Use a daemon and shell of the same version. A shell created before the daemon upgrade lacks the socket environment variable. Start a fresh shell on the updated service. Keep existing work open until you are ready to end those sessions.

### Launch from the desktop

Run `gladterm open`. Hover over **+** to [choose a tab or split](guide/workspace.md#launch-a-tab-or-split). Choose **New tab** (the default), a split direction or **New window** at the bottom. GladTerm hides missing programs. The first row starts with **Terminal**, followed by **Claude Code**, **Codex**, **Antigravity** (`agy`) and **OpenCode**. Press **Esc** to cancel before launching.

Each agent has one icon, even if its terminal program and its ACP adapter are separate programs, such as `amp` and `amp-acp`. A small **ACP** on the icon means that a click opens Chat over ACP.

| Installed | Click | Right-click |
|---|---|---|
| The terminal program of one of the [22 agents with screen rules](#status-of-agents-without-events) | The original program in a terminal. Claude Code, Codex, OpenCode and, on Linux, Antigravity also have Chat of the same session | For example **Codex TUI** |
| An [ACP command](acp-agents.md) of one of them as well | The same | For example **OpenCode TUI** or **OpenCode ACP** |
| Only an ACP command, or an agent without screen rules | A new conversation in Chat over ACP | For example **goose ACP** |

The terminal program starts with the arguments that you set in [Settings](#choose-and-change-agents), by default none. GladTerm does not change the settings files of the agent. No shell runs before it or after it. The tab shows the name and logo of the agent. When the program exits, the pane keeps the last screen. The tooltip shows what a click runs. The command palette lists the same choices, for example **OpenCode TUI**. **New OpenCode** there still opens Chat over ACP.

Commands keep their meaning. `gladterm agent start NAME` and `--agent NAME` use ACP for an agent that has it, because Chat can take messages. They start Hermes, Letta, Maki and others without an ACP command in a terminal. To start another terminal program, use `gladterm tab new -- agy`.

#### Choose and change agents

**Settings → Agents** has two tabs. **TUI** lists the programs that start in a terminal and **ACP** the commands for [Chat over ACP](acp-agents.md#custom-acp-launchers). Installed agents come first with their command. The others are under **Not installed**. GladTerm only looks for the executables and runs none of them.

- **Show or hide.** Every installed agent is in the **+** menu and the command palette until you turn its switch off. With TUI and ACP on, both share one icon. A hidden agent still works by its name, for example with `gladterm agent start`. Its running sessions, saved tabs and shortcuts stay, as do Chat and status when you type its command in a shell.
- **Change.** Select an agent to edit its name, program, arguments or logo. **Edited** marks it in the list. GladTerm saves only what differs, so the rest follows later versions. **Reset** brings back the built-in entry and leaves its switch alone.
- **Add your own.** **Create** adds another entry, for example **Claude Opus** with the program `claude` and the arguments `--model opus`. GladTerm recognizes a program by its file name. If it is one of the [22 agents with screen rules](#status-of-agents-without-events), the entry has the same Chat and status. Any other program is only a terminal. **Remove** deletes your entry.
- **Arguments.** They apply when you start the agent from GladTerm. Options for the model, permissions and similar settings also apply when it [continues that conversation after a restart](#continuing-after-a-restart). GladTerm sets `--settings` of Claude Code and `--remote` of Codex itself for Chat, so the form refuses them. It warns about options with which this agent runs commands without asking, such as `--yolo` of Codex or `--always-approve` of Grok. Only options confirmed for the agent's terminal interface count, so a program that GladTerm does not know gets no warning. An entry that you added yourself gets it if its program is a known one, such as `claude`. OpenCode has Chat only with `--auto`, `--continue`, `--session`, `--prompt` and a folder.

**Ctrl+Shift+A** opens Claude Code in a new tab and **Ctrl+Shift+D** opens Codex. Press **Ctrl+PageUp** to return to the original tab. These agent launchers require a local session and are unavailable with an explicit `--socket`.

These desktop shortcuts inherit the [current directory](guide/workspace.md#launch-a-tab-or-split) of the program in the selected session when available. Run `gladterm agent start claude` from a shell to use the directory of that shell explicitly. Existing processes, chat history and drafts stay in the original tab. A new window can reattach to an existing managed session. Upgrading the program files leaves the running daemon and its sessions unchanged.

If you add [hooks for sending and displaying messages](worker.md#add-lua-hooks-to-built-in-chat), you must confirm any rewritten input a second time.

### Read and write in Chat

Click a message or tool heading to fold or reopen its contents. Choose **Source** on a message with Markdown to inspect it, in a reply after any display hooks, then **Preview** to return to the rendered text. The message's **Copy** and **Quote** actions use the entire message with Markdown intact. To select text, drag across it, or click at the start and **Shift+click** at the end. **Quote** then appears below the input box and puts the selected text there. The selection stays while a reply grows below it. Copying it uses the visible text in the current view. When the selection covers several messages, each one starts with **You:** or the agent's name. Text from a single message is copied as is. **Copy code** copies only the contents of a fenced block.

In the status lines below the message box, drag to select text, double-click a word, or triple-click a full row, including text hidden by an ellipsis.

The buttons in messages also work without the mouse. Press **Ctrl+Alt+J** twice, move to the messages with **Tab** and press **Enter**. **Ctrl+Shift+E** also moves the keyboard to the messages when it collapses the input box. A line on the left marks the current message, and a ring marks the current button.

- **↑** and **↓** go to the previous or next message.
- **Tab**, **Shift+Tab**, **←** and **→** move between the buttons and links of the message, from its heading to its end and around. Chat scrolls to each one. New output moves neither the keyboard nor the text while a button is current.
- **Enter** or **Space** presses the button. If you scrolled away from it, the first press only brings it back. **Quote** takes you to the input box, where you still send the message yourself.
- **Menu** or **Shift+F10** opens the menu of the current link and of the selected text.
- **Esc** returns from a button to its message, and from there to the input box if it is open. Chat goes back to the end if it was there before the first button and you did not scroll away. After a click in the text, or when a form, a request or the original prompt closes while you use it, **Esc** does nothing until one of these keys marks a message.
- Text that you type while the messages have the keyboard goes to the input box, for example after a click in a reply. This does not apply after a form, a request or the original prompt closed. Keys that come late must not change your draft, so click or press one of the keys above first.

These keys never send a message and never answer a permission request or a question.

Claude Code also records background task results and the summary of a compacted conversation as if you had sent them. Chat folds each of these to one line, such as *Agent "Review" finished*. Click the line to read the start of it. A Claude Code session that GladTerm started shows only that line, and *Context compacted* instead of the summary. If you paste a whole task notification as your own message there, it is folded too. Folded lines are not copied.

Codex can take a message while it works, and it can work without one, for example after `/compact` or `/review`. Chat shows **You** only for messages that somebody typed.

Click the status next to the agent name to see how GladTerm receives events and whether the agent can accept input. An **SSH** badge identifies a remote session. In a narrow pane the host name stays in the bottom status bar.

### Follow what the agent is doing

In Claude Code, Codex, OpenCode and Antigravity, Chat shows a run of tool calls as one line, much like the original program.

- While the agent works, the line says what it is doing now, such as *Reading the test results…*. This is the agent's own progress update, or the description, command or path of its latest call.
- When it moves on, the line becomes a count, such as *Ran 3 commands, read 2 files, launched 1 agent*. Edits add the number of added and removed lines if it is known. A single call keeps its own line.
- Click the line to list the calls. Each one has its name and its description, command or path. Long text is shortened. The output stays in the original program.
- In a session on this computer, a run with an edit starts with its list open, and changes of up to 40 lines appear below their edit. Click the edit to show longer changes, up to 120 lines, or to hide short ones. Chat keeps your choice. It reads the changes from what the program itself keeps. OpenCode and Antigravity do not keep what a file held before they overwrote it, so Chat cannot show such a change.
- A failed call is marked with a warning, counted in the title and shown in red in the list, with the first line of the error for Claude Code. A call that you did not allow says **Declined** and has a count of its own.
- The answers that you gave to the questions of an agent appear below the question.

The list includes every call that Chat [still keeps](#long-conversations-and-search). A permission request from a subagent is listed under **Agent** and left out of the count. Codex plans appear as a checklist. A plan that Claude Code asks you to approve appears below its call. *Interrupted*, *Failed* or the error from the agent marks where a turn ended early.

For a managed Claude Code session on another computer, Chat shows the names and counts of the calls, without their descriptions. Codex shows most of the details there, too. ACP sessions and Lua adapters keep a card for each call. For an ACP agent, the card shows the command, paths or title that the agent reports.

After scrolling up to earlier replies, click **↓ Latest** at the top of the message area to return to the latest reply. Narrow panes show only **↓**. Press **Shift+Enter** for a line break. The input box grows as text wraps, and you can scroll within it to read long drafts. Editing a draft leaves the original PTY's row and column counts unchanged. If sending pauses, read the reason next to the input box, then press **F6** to see the original program or diagnostics.

### Status of agents without events

Sessions, the [notifications](guide/workspace.md#read-notifications) and `gladterm list --details` show whether an agent works, waits for you or is ready. The first source with an answer wins.

1. Events from Claude Code hooks, Codex, OpenCode, ACP or a Lua adapter. A session with such a source never uses the screen, even while its status is unknown.
2. A status that the program reports itself with OSC 7501.
3. Rules that recognize what the agent shows on its screen, in its window title or as progress.
4. Otherwise the status is **Unknown**.

The rules cover Amp, Antigravity, Claude Code, Cline, Codex, Cursor, Devin, Droid, Gemini, GitHub Copilot, Grok, Hermes, Kilo, Kimi, Kiro, Letta, Maki, Muse, OpenCode, Pi, Qoder and Qwen Code. They come from [herdr](https://github.com/herdrdev/herdr) with a few [additions](../src/rules). GladTerm reads the rows at the live end of the terminal, also while you scroll back.

- The status is only for display and notifications. It never sends, approves or allows anything, and Chat ignores it.
- **Ready** from the screen means that a prompt is visible. It does not prove that the work is finished.
- Rules can miss a new version of an agent. Some agents, including OpenCode, Pi, Qoder, Droid, Kimi, Cursor and GitHub Copilot, have no rule for an idle prompt. Where the program does not report its status itself, they return to **Unknown** after a turn and give no notification of the end.
- Claude Code and Codex were tested with recorded prompts of versions 2.1.353 and 0.179.0.
- On December 30, 2026 sixteen other agents were [started with their real programs](../.github/workflows/agents-trial.yml), each in a new home directory without an account: Amp 0.0.1798632045, Cline 3.0.77, GitHub Copilot 1.0.129, Cursor 2026.12.29, Devin 3000.18.13, Droid 1.42.0, Gemini CLI 0.74.1, Hermes 1.1.2, Kilo 7.11.3, Kimi 2.12.0, Kiro 3.14.0, Letta 0.34.130, Maki 0.8.3, Muse 1.5.5, Pi 1.12.0 and Qwen Code 0.35.0. GladTerm recognized all of them. Cline, Copilot, Gemini CLI, Hermes, Kilo, Kimi, Letta, Maki, Muse, Pi and Qwen Code also took a turn with a test model on the same computer.
- Copilot, Hermes, Kimi, Maki, Muse, Pi and Qwen Code report their status themselves. Copilot says that it is ready even while it asks whether you trust the folder.
- Amp, Cursor, Devin, Droid and Kiro ask you to sign in first. Their status stays **Unknown** on that screen, and nobody has tested it after signing in. Their rules, and those of Antigravity, Grok and Qoder, were tested only with screens written from the texts in the rules.

**Agents with a name only.** Other agents of the New menu open in Chat over ACP. They get their name and logo in Sessions when you start their terminal program yourself. There are no screen rules for them, so their status stays **Unknown** unless the program reports it with OSC 7501. Started through ACP, they have their full status from events.

- By program name: Auggie (`auggie`), Autohand Code (`autohand`), CodeBuddy Code (`codebuddy`), crow-cli (`crow-cli`, `crow-agent`), DeepAgents (`deepagents-code`), DimCode (`dimcode`), fast-agent (`fast-agent`), Freehand (`freehand`), GitLab Duo (`duo-linux-x64`), Junie (`junie`), Kimchi (`kimchi`), Minion Code (`minion-code`), Poolside (`pool-linux-amd64`), siGit Code (`sigit`), Stakpak (`stakpak`) and VT Code (`vtcode`).
- Only when the installation path proves it, because other programs share the name: Bob (`bob`), Dirac (`dirac`), DeepSeek Harness (`dsh`), GitLab Duo (`duo`), Nova (`nova`), MiniMax Code and Minion Code (`mcode`), Mistral Vibe (`vibe`), short names such as `ah`, `cbc`, `dcode` and `dim`, Cortex Code (`cortex`) from its own installer and goose (`goose`) from Homebrew.
- Not recognized: `pool`, `duo` and `goose` from their install scripts, which leave nothing but a shared name in `~/.local/bin`. Harn is a programming language, and Corust Agent and GLM Agent offer only an ACP adapter.

The names come from the packages and documentation of each project. None of these programs was started for a test.

The service reads the screens, so a service started before an upgrade needs a [restart](guide/README.md#restart-after-an-update) first.

**Find out why.** Run `gladterm explain ID` to see the agent, the source and the rule with its file. Add `--screen` to print the text the rules read. That can include your conversation, so check it before sharing.

**Use your own rules.** Create `~/.config/gladterm/agent-rules/NAME.toml` on the host that runs the session. `explain` prints the exact path as `user_file`. The format is the one of the [bundled files](../vendor/herdr). A rule with the ID of an existing rule replaces it. A new ID adds a rule. The rule with the highest priority that matches decides.

```toml
id = "opencode"

[[rules]]
id = "my_idle_prompt"
state = "idle"
priority = 10
region = "bottom_non_empty_lines(5)"
contains = ["ask anything"]
```

States are `working`, `blocked`, `idle` and `unknown`. Saving the file takes effect at the next change on screen. An invalid file is ignored as a whole, and `explain` shows the error as `warning`. A file can hold up to 128 rules, counting the bundled ones.

**Update the bundled rules.** A [weekly workflow](../.github/workflows/agent-rules.yml) runs [update_agent_rules.py](../scripts/update_agent_rules.py), tests the new files and offers them as a pull request. It fails if they need a newer engine.

### Read and copy tables

Chat lays out Markdown tables with up to eight columns. Plain web addresses, inline links, file references and inline code can appear in the same row. Columns share the available width based on their contents. An inline link shows its destination beside its label so you can check where it leads.

Drag across the cells and copy to paste tab-separated text into a spreadsheet. The message's **Copy** button keeps the Markdown source, including the header separator. Rows that are still arriving and a table with unsupported formatting, such as images, show their Markdown source. In a cell, `<br>` starts a new line, which copies as a space. Other HTML tags stay visible as text.

### Open links and files

Click a visible HTTP or HTTPS address in Chat to open it in your default browser. To copy the address instead, right-click it and choose **Copy link**, or **Copy path** for a file. The copy icon in a code header copies the block without its fence.

A click on a file name opens it in Editor. An archive, such as `backup.zip`, is selected in Files instead.

For local sessions, click a path such as `./src/main.rs:12:3` or `~/notes.md#L7` to reveal it in Files and open it in Editor. Directories open in Files alone. Relative paths start from the folder of the program or the conversation. Paths are detected from text, so ambiguous names may be missed. A `file://` address of this computer, such as `file:///tmp/report.html`, works like its path. One that names another computer is not a link. GladTerm checks the target only when you click. Remote paths are never opened as local files.

### Answer questions and permission requests in Chat

When Claude Code or Codex asks a question, wants a plan approved or requests a permission, Chat shows its dialog as a form above your draft. This works in local sessions from the launcher and in an agent that you started in a shell. Questions of [Antigravity](#antigravity-in-its-terminal) and its approval of a command or a new file appear in the same way. Click a choice or press **Tab** in the composer to reach the form. A draft stays as it is. If a completion is shown, **Tab** accepts it first.

| Key | In the form |
| --- | --- |
| Up, Down | Move between the choices |
| Space or a digit | Choose, or check a box |
| Enter | Choose the marked row, or confirm if it is already chosen. With boxes, confirm. |
| Left, Right | Go to the previous or next question |
| PageUp, PageDown | Scroll the plan or the request |
| Ctrl+Enter | Approve the plan with the text you typed, if the program offers it |
| Esc | Leave the text field, or cancel the dialog |
| Tab | Return to your draft |

A question, permission request or page that the program opens takes no keys for its first half second, also in the original prompt. A key meant for something else cannot answer it, and a held key counts only after you release it. Clicks count at once. In the original prompt, the half second starts when the program reports its dialog, which can be a moment after you see it.

Choices stay in the form until you confirm them. GladTerm then moves the original dialog key by key and checks after each key that the screen shows the expected change. If it does not, GladTerm stops, explains why and shows the original prompt. It never repeats a key. Your choices also stay while you look at Terminal, another tab or the original prompt, until the dialog ends. With several questions, a click on a tab moves the original dialog to that question, and the last page lists your answers before you submit them. If you changed an answer and did not confirm it, GladTerm names the question instead of submitting. After Claude continues, a card in the conversation shows each question with your answer. Codex has no page with all answers. **Submit** on its last question sends them.

A permission request shows the whole command, change, address or tool call with the reason and remarks of the program. If GladTerm cannot match it exactly to the screen, you see the original prompt instead. Nothing is chosen in advance, and a warning marks each choice that allows more than this one time. The choices keep the words of the program, including shortcuts that only work in its own dialog.

- **No.** In Claude Code, text under **No** tells Claude what to do instead. Codex has no such field. After **No** it waits for your next message.
- **Several requests.** If Claude counts several waiting requests, the form shows the place of this one, such as **1/3**. More requests do not disturb your answer.
- **Changes.** In a Claude Code file change, `...` marks lines that Claude Code does not show between changes or at either end of an overwritten file.
- **Working directory.** For Codex, the form also names the working directory, which its dialog leaves out.

GladTerm compares the dialog on the screen with what the program recorded about the pending call, and every character must agree. The original prompt also appears in these cases:

- The dialog leaves out a required part of the change.
- A tool call has fields that the dialog does not mention.
- The text contains characters that a terminal hides.
- A narrow window hides the place of a subagent's request. The form returns with your text when the window is wide again.
- Two pending calls are equal and Claude shows no place. A call that Claude never finished no longer counts once you send your next message.

In a form of Antigravity, options that allow more than this one call have the color of a warning. To write your own answer to its question or to change a command, use the original prompt. Canceling an approval chooses its last option, **No**.

A plan approval of Claude shows the plan from `plans` in Claude's configuration folder, but only the file that the dialog names. If the file name ends with a session ID, it must be the ID of this session. If a narrow window cuts the path, only a file name with the ID of this session counts. Otherwise the dialog stays in the original prompt. Nothing is chosen in advance, and the choice that turns off all further permission prompts has a warning. Text under the last choice goes to Claude as feedback and rejects the plan. If you typed text, **Approve with this feedback** can approve the plan instead. It is not offered while the dialog has the choice without further prompts. A plan with HTML, front matter, footnotes, link definitions, notes beside the language of a code block or surplus table cells appears as source text, because a preview would leave out parts of it. GladTerm reads the file again before it sends an answer and asks you to review a changed plan.

GladTerm reads the form from the live screen and accepts only layouts it knows, based on Claude Code 2.1.358, Codex 0.180.0 and Antigravity 1.6.4. These stay in the original prompt:

- A dialog that does not fit in the terminal, and text that was typed before Chat saw the dialog
- Permission requests and plans over SSH, and every form of Codex over SSH
- In Claude Code, an edit of several places that are not all visible, an MCP tool with a shortened description, the same request from two agents in different folders or with an argument that the dialog does not show, and a command that leaves the sandbox
- In Antigravity, a command that leaves the sandbox, a file with tabs, two equal requests at once and arguments that GladTerm does not know
- In Codex, a command with tabs or an unusual shell, which its dialog does not name, access to a single host, changes of more than 500 lines, an MCP tool with more than three arguments, a form of an MCP server and the question whether to submit without all answers. On Windows, usual shells are Windows PowerShell and a PowerShell in `C:\Program Files\PowerShell`, not one from the Microsoft Store.
- On Windows, a request of Claude Code for its PowerShell tool. Its Bash tool has a form.

**Original prompt** in the header opens the dialog itself at any time.

### Use the original prompt inside Chat

In Claude Code and Codex, **Original prompt** appears in the Chat header when the native input area is visible. Choose it to type directly in the running CLI. GladTerm shows the part of its terminal around the cursor. Drag the divider to adjust the height or double-click it to reset. Choose **Show composer** to return to your local draft, or press **F6** for the full terminal. Both views keep the same PTY and process.

When a draft, a blocked prompt or a permission request prevents sending, the original prompt can appear above your draft as a preview. Click inside the preview to give the CLI keyboard focus. Opening the preview never sends text or accepts a request. Use **F6** if the preview cuts off part of a decision.

### When both the terminal and Chat have drafts

Chat pauses sending when the original Claude Code or Codex input box contains text. If GladTerm recognizes a single line of input with the cursor at the end, the top bar shows **Draft in Terminal** and a preview appears above the Chat input box.

1. To combine both drafts in Chat, click **Add to Chat**. GladTerm appends the visible text on a new line without replacing your selection or using the clipboard. It checks the original input and foreground program and sends **Ctrl+U** once to clear that line. If the line already appears in Chat, GladTerm skips the import.
2. Choose **Edit in Terminal** to keep editing the original. If the terminal changed or the CLI ignored **Ctrl+U**, the copy stays in Chat. Press **F6** to check and clear the original before sending.
3. Make sure the send button is active, review the draft, and press **Enter**. Switching views or importing text never submits a message. Save any Chat drafts you want to keep before closing the window.

If the cursor is elsewhere, the input spans multiple lines, the text has styling, or a pasted block is collapsed, GladTerm may be unable to reconstruct the full input. Press F6 and handle it in the original program. The preview shows only visible text. It cannot recover attachments or hidden parts of a paste. The theme, version and display mode of the program can also affect whether GladTerm recognizes its prompt.

### Developing GladTerm inside GladTerm

After installation with `scripts/install.sh`, `~/.local/bin/gladterm` points to a separate copy under `~/.local/lib/gladterm/`. Run `./gladterm` in the repository to use the development build. Rebuilding leaves the installed files untouched. Both builds connect to the same daemon by default, so use the separate socket described below when testing daemon changes. Use `./gladterm` for both the program under test and the launcher.

Choose **Keep running** when closing the window to leave the original PTY running. Find it with `gladterm list` and reconnect with `gladterm attach ID`. To resume a saved conversation after the original Codex process exits, run `gladterm open -- codex resume` as the same user in the same project directory. You can append a specific session ID. [Codex manages its own conversation history](https://learn.chatgpt.com/docs/codex/cli). This command opens a regular terminal. Handle the environment, unsent drafts, and in-process state separately. Let the original session finish its work first so two clients do not modify the same project at once.

### Trying a new version while keeping the old daemon running

If `gladterm list` shows sessions you need to keep, open two more shells on the same machine. In the first shell, start a separate temporary daemon.

```bash
d=$(mktemp -d)
echo "$d/control"
gladterm --socket "$d/control" serve
```

In the second shell, replace the path below with the absolute path printed above. Run the command from your project directory and check that you can access the local program and event file.

```bash
gladterm --socket /tmp/your-directory/control codex --cd "$PWD"
```

You can replace `codex` with `claude`. Once you have saved all work in the temporary session, press Ctrl+C in the first shell to stop the temporary daemon. To switch to the new version for everyday use, save your work and [restart the service](guide/README.md#restart-after-an-update). This ends all sessions on the original daemon. Existing PTYs cannot move between daemons.

### Let an agent use GladTerm

An agent can open tabs, read other terminals and start other agents with the [command line](cli.md#agents). Run `gladterm skill --install claude` or `gladterm skill --install codex` once to teach it the commands. GladTerm [asks you](cli.md#permissions-of-agents) before an agent reads other terminals, types in them, starts programs or ends sessions. These questions are separate from the permission requests of the agent itself, which you answer in its own terminal or Chat.

## Continuing after a restart

A terminal session ends when its service stops or the computer restarts. GladTerm can continue the agent conversation that ran in it. Reopen the main window. Each agent pane returns to its place in the [saved layout](guide/workspace.md#restore-a-window). When you first show its tab, GladTerm starts the agent's own resume command in the saved folder. Hidden tabs start nothing. Their titles say what they will resume, such as **Resume Codex · project**.

| Agent | Continues with | GladTerm learns the ID from |
|---|---|---|
| Claude Code | `claude --resume ID` | Event hooks of the GladTerm launcher, or the session list that Claude Code keeps for its running processes. One with another `CLAUDE_CONFIG_DIR` than the window does not come back |
| Codex | `codex resume ID` | The app-server used by the GladTerm launcher. For Codex started with `--no-daemon` on Linux or macOS, the transcript that it wrote last. Otherwise only the ID in `codex resume ID`, also after `/new` |
| OpenCode, if it started with [Chat](#opencode-in-chat) | `opencode --session ID` | The Chat connection |
| Antigravity, on Linux | `agy --conversation ID` | The lock on the conversation that it shows |
| [ACP agents](#continuing-a-saved-acp-conversation) | `gladterm run NAME --acp --resume ID` | The ACP session, if the agent can load or resume sessions |
| Pi and other known agents that report it | The reported command | [OSC 7577](#programs-that-report-how-to-resume-them) |

A conversation can be continued after its first message. GladTerm saves the agent, conversation ID, folder and whether its launcher was used. It never saves prompts, replies or the options you typed. Options that you typed, such as `--yolo`, a model or a profile, are not repeated. GladTerm never sends a message or answers a permission request when it continues a conversation.

A conversation that you started from the **+** menu, the command palette or `gladterm agent start` also gets the arguments of its entry in [Settings → Agents](#choose-and-change-agents), as they are now. This applies only if all of them are options from this list:

| Agent | Options that are repeated |
|---|---|
| Claude Code | `--model`, `--fallback-model`, `--effort`, `--system-prompt`, `--append-system-prompt`, `--disable-slash-commands`, `--permission-mode`, `--dangerously-skip-permissions`, `--allow-dangerously-skip-permissions`, `--add-dir`, `--allowedTools`, `--disallowedTools`, `--tools`, `--mcp-config`, `--strict-mcp-config`, `--setting-sources`, `--plugin-dir`, `--restricted`, `--safe-mode`, `--ax-screen-reader`, `--chrome`, `--no-chrome`, `--ide`, `--verbose` |
| Codex | `--model`, `--profile`, `--config`, `--strict-config`, `--enable`, `--disable`, `--sandbox`, `--ask-for-approval`, `--approve-for-me`, `--yolo`, `--dangerously-bypass-approvals-and-sandbox`, `--add-dir`, `--oss`, `--local-provider`, `--search`, `--no-alt-screen`, `--no-daemon` |
| OpenCode | `--auto` |
| Antigravity, on Linux | `--dangerously-skip-permissions` |

With anything else, such as a prompt, `--continue` or `--worktree`, the agent continues without any arguments. This way a restart never repeats a prompt or opens another conversation. The same applies if you typed the command in a shell, or if the entry was removed or now runs another program. An agent that you started with `--detached`, or that had no message yet at a restart, also resumes without its arguments. If a conversation started with permission prompts and its entry skips them now, it continues without the arguments, so the prompts stay.

An ACP agent repeats the arguments of its entry only if it started from there. Otherwise a built-in one gets its original arguments. For an agent that you added, GladTerm first asks you to choose **Continue here**.

While agents run, the main window saves the layout about every 15 seconds. A restart without closing the window loses at most the latest changes. Sessions you ended yourself and agents you already quit do not come back.

If the original session is still running, the window attaches to it. GladTerm does not start a second process for a conversation that it finds in another tab, window or local terminal. If it cannot tell, it starts nothing by itself. The pane says so and offers **Continue here**. Close the conversation everywhere else first, because two programs can damage it.

An agent can switch to another conversation in its own list, so its command line is not enough. GladTerm looks at these signs:

- **Claude Code** lists the current conversation of each running process. GladTerm asks only if a Claude Code in the same folder is missing from that list, for example an older version.
- **Codex** keeps the files of its open conversations open. Plain Codex terminals can share one background server, which keeps them open even after a terminal closes or switches. GladTerm asks if this server has the conversation open while a plain Codex terminal runs, or if the saved pane used the GladTerm launcher, which starts its own server. It also asks if a Codex in the same folder shows no sign of its conversation.
- **Antigravity** locks the conversation that it shows, on Linux. GladTerm asks only if an Antigravity without a lock has the files of this conversation open. A conversation in another data folder than the usual one does not come back.
- **ACP agents** are known if GladTerm started them. GladTerm asks if the original program of the agent runs in the same folder, because it does not tell which conversation it shows.
- **Programs that report how to resume them** tell the service their current conversation. GladTerm asks if the same program runs in the same folder without a report, for example in another terminal app.

If the folder or program is missing, or the agent reports an error, the pane explains why. Fix the cause and choose **Try again** or press **Enter**. **Open a shell** opens a separate tab. The saved pane stays until you close it.

The continued agent runs directly in the pane, even if you first typed `claude`, `codex`, `opencode` or `agy` in a shell. The pane keeps the last screen when the agent exits. OpenCode comes back if it started with [Chat](#opencode-in-chat). Antigravity comes back on Linux, also if you typed `agy`, once its conversation has a message. Terminal programs that do not report how to resume them, such as Gemini CLI, do not come back. This includes those started from the **+** menu. GladTerm cannot learn their conversation ID without changing their settings. Sessions on SSH hosts do not come back either.

To turn this off, clear **Settings → Terminal → Startup → Continue agent conversations**.

### Programs that report how to resume them

A program can tell its terminal how to start it again with the [Program Resume Protocol](https://www.superlogical.com/rex/docs/build/program-resume), OSC 7577. Pi sends these reports. GladTerm sets `OSC7577_TOKEN` in a terminal that starts such an agent directly, for example from the **+** menu, and accepts a report only if it is signed with that token, is less than a minute old and names a running process of the same user in that terminal. A service that runs as root sets no token. Output of a remote host, a log or a replayed recording cannot create a report. The token is never saved. An agent that you type in a shell gets no token and does not come back. Codex hides its program and folder from GladTerm if it finds a token, and Chat could not send to it.

The window layout stores the reported arguments and folder. The same rules apply as for other agents. GladTerm starts the program directly with these arguments and never through a shell. It looks for a bare program name on the desktop PATH, so shell startup files do not run first. GladTerm uses only the reports of agents that it knows from its launcher, Claude Code, Codex and Pi. It ignores the reports of other programs, such as editors. A report continues without a click if it names the agent by its plain name or by the path with which its terminal started, and has only options that choose the conversation, the model or how long it thinks, or arguments with which the terminal started. With anything else, the pane shows the command and waits until you click **Continue here**.

## Launching Codex in one step

[Install GladTerm](guide/README.md#build-and-install). The commands below use a source checkout. With an installed copy, write `gladterm` instead of `./gladterm`. Make sure the daemon can find the original `codex` executable on its PATH. Check `codex app-server --help` and `codex --help` for Unix socket support with `--listen` and `--remote`, respectively. The tested version was 0.179.0. Run `./gladterm serve` in one terminal unless a daemon of the same version is already running. In another terminal, run one of these commands.

```bash
./gladterm codex                  # Start in the caller's current working directory
./gladterm codex --cd ~/project   # Specify a project directory
```

1. Sign in and confirm trust in the original Codex CLI. Chat opens automatically when GladTerm detects an empty prompt. Press **Enter** or click **Send** to submit a regular message. Use **Shift+Enter** for a line break and **Quote** to quote a reply. Use [native commands](#native-commands-in-chat) for the model picker and shell mode. Answer approvals and questions in the [form](#answer-questions-and-permission-requests-in-chat). Press **F6** for a dialog without a form. To cancel, [stop the turn](#stop-a-turn-or-change-the-mode-in-chat) in Chat.
2. When closing the window, choose **Keep running**. Run `./gladterm attach ID` to reopen this session. You can also append `--detach` to the launch command to print just the ID. When you reattach as the controller, F6 still shows replies from that session. Unsubmitted text in the original program stays there. Closing the window discards the local draft.
3. To delete the session's event log, save your work in the program, find the ID with `./gladterm list`, and run `./gladterm close ID`. This ends the entire session. To leave only the reading view, press F6.

**What gets saved**

Each PTY launched this way gets its own local app-server. A private directory (0700) next to the control socket holds `app.sock` and a plaintext `events.jsonl` (0600). The log contains assistant text, statuses, types, and related IDs. For each call it also contains the one line that Chat shows, cut to 160 characters: the command or the names of the files it reads, the paths of changed files with the number of added and removed lines, a search query, an image path, the server and tool name of an MCP call or the path of a new agent. For a failed command it adds the exit status. It keeps the steps of the current plan at the same length and up to 320 characters of a final error or a warning. These lines can contain sensitive information, such as a password in a command. The log omits prompt text, command output, the text of changes, MCP arguments and errors, the tasks of agents and approval details, although replies can repeat sensitive information. In a local session, Chat reads the text of your messages from the history that Codex keeps, also of those typed in Terminal or sent before the window was reopened, and holds it in memory only. It reads the reason of a failed MCP call, the task of a new agent, your answers to questions and the changes of edits in the same way. Messages before the last 4 MiB of that history and those of a session on another computer show **Sent from terminal**, unless this tab sent them. While Codex waits for an answer, `requests.json` (0600) in the same directory holds the request with its command or changes for the [form in Chat](#answer-questions-and-permission-requests-in-chat). The observer removes each request after its answer, and a plan when the next turn starts. Logging continues when you close Chat or detach the window. GladTerm keeps [recent turns](#long-conversations-and-search) in a rolling log. You can still use the original screen. Closing the session or stopping the daemon normally removes the directory. Killing the daemon may leave files behind. Signing out of Windows can leave them, too, and the next start of the daemon removes them. Codex manages its own history and settings.

**When you can send**

Sending needs an empty prompt on the original screen and no pending approvals. GladTerm also checks the foreground program and that the screen has not changed in the meantime. After submitting, wait for the original program's turn event. If it never arrives, press F6 to check first. The client never resends automatically.

**When input pauses**

Press F6 to check the original input box. Handle any drafts or approvals there first. If the box is empty and GladTerm asks you to check `gladtermd`, an older service may still be running after an upgrade. [Restart it](guide/README.md#restart-after-an-update) when your sessions are finished, or [try the new version beside it](#trying-a-new-version-while-keeping-the-old-daemon-running). F5 reloads only the view.

**Limits**

The desktop can open events for managed sessions locally or through the [SSH host picker](remote.md#pick-up-a-running-claude-code-or-codex-session). A regular `./gladterm open -- codex` starts without an observer, and you cannot add live events to it later. Read-only sessions skip automatic Chat. In a managed SSH tab, use F6 to read the conversation. Each session follows one conversation at a time and may miss updates emitted before subscription.

**Switching conversations**

Chat follows the conversation in the terminal, also after `/new`, `/clear`, `/fork`, `/resume` or a choice in the Command Center of Codex. A message that waits in Codex stays with its own conversation. The earlier messages of a resumed or forked conversation are in the terminal and in [search](#long-conversations-and-search). A conversation that goes on in the background does not appear in Chat. When the goal of such a conversation changes, GladTerm sometimes cannot tell which one the terminal shows. Chat then stops with **Conversation changed**. Continue in the terminal. After `/new`, press F6 to open Chat again.

If a subagent of Codex waits for your answer, Chat and the tab say **Needs approval**. The [form](#answer-questions-and-permission-requests-in-chat) names the thread that asks, as the terminal does.

The [Rust launcher](../src/bin/gladterm-codex) uses the [Codex app-server protocol](https://developers.openai.com/codex/app-server/) over a separate local connection. The observer only verifies the thread, subscribes to events, and filters them. It never creates turns or answers approval requests. The connection itself has broader privileges. Tests used only an [isolated local model](../research/codex-live/README.md). Cloud accounts, real tool approvals, and other versions still need testing.

## Launching Claude Code in one step

[Install GladTerm](guide/README.md#build-and-install) and make sure the daemon can find `claude` on its PATH. In another terminal, run `./gladterm claude`. It uses the caller's current working directory by default. You can also specify a project or start a detached session and attach later.

```bash
./gladterm claude --cd ~/project
# Or start detached
sid=$(./gladterm claude --cd ~/project --detach)
./gladterm attach "$sid"
```

1. Choose a theme, sign in, and confirm trust in the original CLI. The local controller window automatically opens Chat when it detects an empty prompt line. **F6** switches between Chat and the original screen of the same process. Running `command claude` directly skips these hooks.
2. Click **Send** or press **Enter** to submit a regular message. Use **Shift+Enter** for a line break, **Quote** to quote a reply or selection, and **Copy code** to copy code. **Ctrl+Shift+E** collapses or expands the input box. While it is collapsed, typed text goes nowhere, and the status bar says how to open it. Use [native commands](#native-commands-in-chat) for the model picker and shell mode. Answer approvals and questions in the [form](#answer-questions-and-permission-requests-in-chat). Return to the original screen for a dialog without a form. To cancel, [stop the turn](#stop-a-turn-or-change-the-mode-in-chat) in Chat.
3. Choose **Keep running** when closing the window, then reattach from the session list or with `./gladterm attach ID`. The local controller window opens Chat again when it detects an empty prompt line. To end the session and remove its temporary settings and event file, confirm the ID with `./gladterm list` and run `./gladterm close ID`. A regular `./gladterm open -- claude` starts without GladTerm hooks.

### Stop a turn or change the mode in Chat

While Claude Code, Codex, OpenCode or Antigravity works in its terminal, click **Stop** above the conversation or press **Esc** twice within a second in the composer. GladTerm sends one Escape to the program, or asks the service of OpenCode to stop. Your draft stays. A single **Esc** only closes a list, such as the command suggestions.

Except with OpenCode, press **Shift+Tab** in the composer to pass that key to the program. Claude Code changes its permission mode with it. The line of the program below the composer shows the current one.

The keys that GladTerm sends need the original prompt on the screen. While a dialog is open, use its form or the original prompt. For other keys, such as **Ctrl+O**, press **F6**.

### Native commands in Chat

In Claude Code Chat, type `/` to see common commands, custom commands and skills directly above the input. See [Chat suggestions](guide/terminal.md#chat) for the folders and for skills of Codex. Narrow the list with `/mo`, then click **/model** or press **Tab** or **Enter** to complete it locally. Use **↑** and **↓** to change the selection and **Esc** to dismiss the list. Choosing a suggestion leaves the command in Chat for review.

In Claude Code and Codex, type a complete single line starting with `/` or `!` and press **Enter** or click **Send**. For example, `/model` opens the original CLI's model picker. A command like `!pwd` can execute immediately with your shell permissions. Check it before submitting. GladTerm shows the original terminal so you can select a model, cancel a dialog or inspect command output. GladTerm does not store the output of a `!` command in Codex and OpenCode, so it stays in Terminal. Press **F6** to return to Chat.

For the CLI's full list, including project commands, type `/` or a prefix such as `/mo`, then click **Terminal suggestions**. You can also press **Tab** when no local suggestions are visible. This passes the prefix to the CLI without Enter. The original CLI controls the suggestions, keyboard, permissions and available commands.

Submitting a command and opening native completion use the same live prompt checks and hooks as messages. A rewritten draft requires another explicit action. Commands clear from the composer after the guarded terminal write succeeds. A write does not confirm that the CLI ran a command. These actions work with Claude Code and Codex. In ACP Chat, GladTerm keeps `/model` and shell commands in the draft. Use the original interactive CLI to run them.

**Display and sending limits**

Claude Code and Codex share the same GPUI message list, editor, and status area. Each gets its messages from its own session events. Chat supports headings, bold text, lists, block quotes, inline code, syntax highlighting, and simple tables. It preserves unrecognized source text and never executes HTML. The status area uses each program's prompt pattern to extract up to five lines below the prompt. Long content gets truncated. Press F6 for the full original screen. Detection can vary with the version, theme, and prompt style.

When Claude Code offers a dim suggestion in its empty prompt, Chat shows the text in the empty composer. Press **Tab** or **Right**, or click **Terminal suggestions**, to copy it into a local draft. Review or edit it before pressing **Enter**. Typing your own message ignores the suggestion. Chat never submits the suggestion on its own. If the original input is ambiguous, check **Adapter → Sending** or press **F6** to inspect the prompt.

To send a follow-up while Claude works, press **Enter**. Claude decides when it reads the message. The draft stays until Claude reports the message. If no report comes within 15 seconds, for example because one of its hooks refused the message, the wait ends. The draft also stays if you press **F6** before the report. Look at the original prompt before you send again, or you risk a duplicate.

- **During a permission request.** Claude replaces its prompt with the dialog, so Chat accepts messages again soon after you answer, even if the approved tool is still running.
- **Text in the original prompt.** Chat sends only while that prompt is empty. Press **F6** to check any text there. A status label in the upper border of the prompt is fine.
- **Cleaned text.** Before sending, Chat turns tabs and no-break spaces into ordinary spaces and removes trailing newlines, color codes and other invisible characters. Emoji and icon-font symbols stay. The draft shows the cleaned text.
- **Length.** Drafts can contain up to 64 KiB.

**How it works.** GladTerm requires the foreground Claude process, an empty live prompt and bracketed paste.

- Right before writing, GladTerm reads a fresh frame and checks the prompt again, so animations and a changing status line do not matter. The service writes only if that frame and the foreground program are still current. It sends one bracketed paste followed by Enter.
- If the service refuses, nothing was sent, and Chat checks everything again for up to three seconds. A write with an unknown result is never repeated.
- In a managed session, `UserPromptSubmit` confirms a regular message. In a local session, an exact match in Claude's live queue does too, also for direct sessions such as `claude --resume`. Chat then clears an unchanged draft. Both confirm that the program received the message. Model processing may still be pending.

In a local session, Chat lists prompts that Claude has not read yet as **Queued**, including those typed in the original terminal. The short progress updates that Claude shows while it works become part of [the line for its tool calls](#follow-what-the-agent-is-doing). Chat reads both from the session transcript. Private reasoning is never shown.

Codex also takes a message while it works. It adds the message to the running turn after the next tool call, or keeps it for the next turn if the running one cannot take it, for example during a review. Until Codex reports the message, Chat lists it as **Queued** if the original screen does. If you withdraw or edit it in Terminal, Chat removes it too. After you stop a turn, Codex can put waiting messages back into its own prompt.

If the first turn of a new Codex session ends before GladTerm can follow it, Chat keeps your draft and asks you to check the terminal.

If you withdraw a queued follow-up in the original Claude Code prompt and edit it, Chat marks the withdrawn text **Not sent**. The replacement is a separate submission. Messages that you take back with `/rewind` disappear from Chat when you send the next one. Claude Code records nothing if you go back to before the first message, so Chat then keeps the old ones. If the queue state is uncertain, check the original with **F6** before sending again.

A new permission request pauses terminal input. Answer it in the [form](#answer-questions-and-permission-requests-in-chat) or click the original prompt to handle it there. If GladTerm cannot identify the foreground program or an input method is composing text, it pauses on the full terminal instead. Claude Code omits the call ID from a permission request, so GladTerm waits for [PostToolBatch](https://code.claude.com/docs/en/hooks#posttoolbatch) from the requesting agent. Finishing another call to the same tool cannot clear the badge. Without a batch event, the badge can remain until the turn or subagent ends. Clearing the badge alone never enables sending.

Claude Code can also ask in a dialog that its hooks do not report, for example about network access or for the input of an MCP server. In a local session, Chat then shows **Check Terminal** and the original prompt. Answer there.

After `/resume`, `/clear` or `/branch` in the original Claude Code, Chat follows the new conversation. It drops the messages of the previous one from view, keeps your draft and shows **Session started**. In a local session, the recent messages of a conversation that you resumed or branched appear above that line. A name that you give the conversation with `/rename` appears in the tab, unless the tab has a name of its own. A message that is not written yet when the conversation changes is not sent. Messages from before the change are in the [history](#long-conversations-and-search). A session that started with an older GladTerm needs a new tab for this. Another program that reports to the same journal never replaces the conversation. Chat stops with a message instead, and the conversation in Terminal goes on. Chat also goes on when `/tui` or `/restart` starts Claude Code again with the same conversation. On this computer, it ignores the copy that `/fork` starts in the background. If that copy was stopped and starts again later, or if GladTerm finds no session file of Claude Code, Chat stops. GladTerm recognizes a copy only from Claude Code 2.1.214 on. An older version reports it like `/resume`, so Chat follows the copy while Terminal shows the original. Use Terminal after `/fork` in such a version. `/background` and `←` move the conversation away from this terminal, and Chat closes. Over SSH, GladTerm cannot tell them from `/fork`, so Chat stops at all three. Continue in Terminal there or start Claude Code in a new tab.

Missing display fragments can leave gaps in a reply. Once Claude reports that the turn has stopped, a delayed tool result updates the transcript without pausing input again. If the end event never arrives, press **F6** to check the original program before continuing.

**Data and permissions**

For Chat, GladTerm saves an event file on the computer that runs the session, until the session is removed. It leaves out your prompts and what tools receive and return.

Saved in the event file:

- markers for submitted messages with a short checksum, without their text
- the size of the transcript at each event
- assistant replies and the progress updates shown in the original screen
- the one-line summary of a finished background task
- the error of a failed request
- tool names, call IDs, phases, batches and session IDs
- for a subagent, only its permission requests with the tool name and subagent ID, and the batch completion or stop event that settles them

Never saved there:

- user prompt fields
- tool arguments and execution results
- approval details
- messages and other tool activity of subagents

Assistant text can still contain that information.

Chat keeps some more in memory only:

- In a local session, it uses the call ID to read the description, command or path of a call, the number of changed lines and the first line of an error from the transcript that Claude Code keeps. It shortens these lines and never writes them to the event file.
- The current tab keeps the last 32 prompts sent from Chat for display.
- In a local session, it reads other messages from the same transcript, such as those typed in Terminal or sent before the window was reopened. This includes queued messages and your own slash commands, `!` commands and built-in commands with their output, calls that Claude Code refused, and the earlier messages of a resumed conversation. Long output is cut. Messages that it cannot find there, such as those before the last 4 MiB of the transcript or in a session on another computer, show **Sent from terminal**.

Only the most recent part of long conversations appears in Chat. Press F6 for the full original screen.

**How it works.** The [Rust launcher](../src/bin/gladterm-claude.rs) uses [`--settings`](https://code.claude.com/docs/en/cli-reference) to load command hooks for this session, leaving personal and project settings untouched. On Windows Claude Code starts the hook program [directly, without a shell](https://code.claude.com/docs/en/hooks), so its folder can have any name and Git for Windows is not needed. Each hook invocation writes only filtered JSONL and returns no content or approval decision to Claude Code. After an upgrade, update the service, launcher and desktop together. An older desktop shows the records of subagents as part of the parent conversation.

**What gets saved**

A private directory (0700) next to the control socket holds `settings.json` and a plaintext `events.jsonl` (0600). A `summaries` file remembers how much of the transcript was read for progress updates. An empty `agent-*` file marks each subagent that asked for approval. The upstream hooks keep running when you close the window or reading view, or disable plugins. GladTerm keeps [recent turns](#long-conversations-and-search) and stops following events on a malformed or oversized record. The original screen stays usable. Shutting down the daemon normally also removes these files. Killing the daemon may leave files behind. Signing out of Windows can leave them, too, and the next start of the daemon removes them. A managed SSH tab reads complete records through the host daemon.

**Requirements and tests**

Chat needs the [MessageDisplay hook, introduced in 2.1.152](https://github.com/anthropics/claude-code/blob/main/CHANGELOG.md#21152), and permission to run session hooks. [Tests](../research/claude-live/README.md) used the original program with local, fixed responses. Conversations, questions and plan approvals with a signed-in account were tried by hand. Permission prompts were tested only with local responses.

## OpenCode in Chat

Chat and the TUI of OpenCode 2 show the same conversation. Click **OpenCode** in the **+** menu, type `opencode` in a default Bash or Zsh shell, or run `gladterm run opencode --native`. Press **F6** to switch.

- **Conversations.** Chat follows `/new`, `/sessions` and other switches in the TUI. It shows the last 100 messages of a conversation that was there before, up to 512 KiB. The conversation of a subagent is read-only, so you also stop it in Terminal. Chat does not show reasoning.
- **Sending.** A message goes to the conversation that the TUI shows. If you switched in the meantime, GladTerm keeps the draft and tells you. During a turn the message waits in the queue of OpenCode. On the home screen GladTerm types the first message into the empty prompt, because OpenCode creates the conversation from there. Nothing is sent twice. If the TUI has another agent or model selected than the conversation uses, Chat sends nothing and keeps the draft. Send once in Terminal or switch back.
- **Stopping.** Click **Stop** above the conversation or press **Esc** twice within a second in the composer. Messages in the queue stay there. OpenCode takes them along with your next message.
- **Commands.** Use Terminal for `/` and `!` commands.
- **Requests.** Permission requests and questions, including those of subagents, appear in both views. The first answer counts, and the other view closes the request. **Allow** in Chat allows a request once. Use Terminal for a permanent rule and for questions that Chat cannot show in full.

**How it works.** OpenCode runs a service on this computer for all its windows. GladTerm finds it through the private `service.json` of OpenCode, accepts only a loopback address and keeps the password in memory. A small [plugin](../src/bin/gladterm-acp/opencode/plugin.js) tells GladTerm which conversation the TUI shows. GladTerm passes it to this one process in `OPENCODE_CLI_CONFIG_CONTENT`, together with the plugins from your `cli.json`, and writes nothing to your configuration.

**Without Chat.** OpenCode then starts unchanged:

- with `--standalone`, `--server`, a subcommand or an option that GladTerm does not know
- if you type a folder as the first argument in a shell, as in `opencode ~/project`. An absolute path in the arguments of [Settings → Agents](#choose-and-change-agents) keeps Chat.
- if GladTerm cannot read or merge the plugins in `cli.json` or in your own `OPENCODE_CLI_CONFIG_CONTENT`, for example a path with `~` or a substitution
- if you have settings of OpenCode 1 but no `cli.json` yet. Version 2 creates it when it starts.
- with `command opencode`, in Fish, PowerShell or another shell, or if `opencode` is your own alias or function
- on SSH hosts, and on Windows if you type `opencode` in a shell
- if it started before you updated GladTerm

OpenCode starts once its service answers. If that takes longer than 30 seconds, it starts without Chat. If a conversation cannot be read, Chat tries again for about three minutes, with growing pauses. Press **F5** to start over. If OpenCode is not version 2, Chat says so in one line and Terminal keeps working. OpenCode calls its interfaces experimental, so a new version can have the same effect.

**What gets saved.** The private `events.jsonl` (0600) of the session holds in plaintext the folder of the conversation, your messages, the replies, the agent's questions with your answers and one line for each call, such as a command or a path. For a failed call it also holds the start of the error message. Short notes name errors, background tasks, the model and the usage. It omits reasoning, all other tool results and the contents of permission requests. It disappears with the session. OpenCode manages its own history.

## Long conversations and search

In Chat, press **Ctrl+Shift+F** or click **Find in conversation**. The search window opens at **AI conversations** with this conversation selected. Results list every matching line of your messages and the replies, newest first, with the local time to the second. Clear the query to browse all lines. **Alt+C** matches case, **Alt+W** whole words and **Alt+R** takes a regular expression.

Chat itself shows up to the last 200 lines, without counting blank ones. Scroll up with the wheel, the scrollbar, **Page Up** or, after a click in the messages, **Home**, and earlier messages load above while the text you read stays where it is. This reaches up to 2,000 lines of what Chat still holds in memory. Going back to the end removes the additional lines, unless a selection covers some of the messages. Above the oldest line, **Find earlier messages** opens the same search for the rest. In an ACP conversation with another agent than OpenCode or Antigravity, search covers only the messages that Chat still holds in memory. Older ones are not found.

- Use **↑**, **↓**, **F3** and **Shift+F3** to select a line and **Ctrl+Shift+C** to copy it.
- Press **Enter** or click to open the [session page](#search-saved-conversations) at that message, with the matches highlighted. **Ctrl+C** or **Ctrl+Shift+C** there copies every selected message.
- Press **F5** to include newer messages and **Esc** to return to the draft.
- To search a folder or all projects instead, open the list below the query with **Alt+Down**.

For a session on this computer with Claude Code, Codex, OpenCode or Antigravity, results come from the transcript the CLI saves. GladTerm finds it by the exact session ID and never guesses by folder or time. It covers the whole session, and text that a [Chat display hook](worker.md#add-lua-hooks-to-built-in-chat) hides or changes can still appear.

Other ACP agents, Claude Code and Codex over ACP, and sessions over SSH have no transcript here. The same applies if the file is missing. Search then reads the messages Chat holds, after display hooks run. The page shows all of them, without a time for messages that arrived before this Chat opened. Prompts sent outside this tab have no text to search. Chat holds up to 198 messages, and up to 1,000 entries including tool calls, and trims older text to a 1 MiB budget as new turns start. A large current answer can use more. Reopening Chat can show a different slice of history.

To search the original output, click the magnifying glass or press [Ctrl+Alt+P](guide/terminal.md#choose-sessions). That view can also include text hidden by Chat display hooks.

The built-in Claude Code, Codex, OpenCode and ACP launchers keep a temporary plaintext journal. Once it exceeds 2 MiB, the next submission can remove older turns. Up to 768 KiB of recent turns stay, so a single very long turn can be missing from Chat. If part of a Claude Code reply never arrives, for example after you press Esc, GladTerm keeps the text it has. Rebuilding the view never sends a prompt or answers a permission request.

A single event can be at most 1 MiB and the whole journal 16 MiB. If a turn exceeds a limit, check Claude Code or Codex in Terminal. For ACP, check the result of the last request before starting a new session. Use the original application's history for older work. Closing the session removes the temporary journal during normal cleanup.

Files attached with `--events` and event logs for custom Lua adapters must stay append-only and fit in 1 MiB.

### Search saved conversations

The search covers the histories of Claude Code, Codex, OpenCode and Antigravity (`agy`), including ACP sessions of these four that the agent saves in the same place. Each agent decides where its history lives. Other ACP agents have their own formats and are not searched.

Press **Ctrl+Alt+A** to open **AI conversations**. Enter part of a prompt or reply. Searches match literal text without regard to case, including text inside words, paths and CJK sentences. Toggle **Match case** with **Alt+C**, **Whole word** with **Alt+W** and **Regex** with **Alt+R**.

- Click the button below the query or press **Alt+Down** to choose what to search: **All** local projects, the **Current conversation** while the active tab shows one in Chat, or a folder from the [same menu as in Files](guide/workspace.md#change-the-project-of-files-and-git). Results include conversations from subfolders. The folder can be a link or contain `..`. In a network folder, GladTerm waits up to one second to find out where links lead. Without an answer it looks for the path as given.
- With **All** or the **Current conversation**, the button takes the place of the path. Choose the checked row again to return to the last folder, or press **Ctrl+L** to enter a path.
- **Alt+A** switches between **All** and the last folder. The next search [remembers](guide/terminal.md#what-search-remembers) your choice and the filters.
- The newest messages come first, across all agents and sessions. Results of older files can still arrive below and between them. The row that you selected stays selected. If there are more than 2,000 results, the list keeps the newest.
- Below the folder, choose an agent, a sender and a time to see only those messages. A filter in use is highlighted and shows its choice. **Tab** and **Shift+Tab** move through the fields and filters, **Enter** or **Space** opens a filter.
- Enter a **Session ID** or its beginning, such as `2fe4e906`, to search only that session. Without a query, this lists every line of its prompts and replies. The chosen folder still applies, so press **Alt+A** if the session belongs to another project.
- A search of the **Current conversation** has the filters for sender and time.
- Each result shows the logo of its agent, its local time to the second and the first part of its session ID. Hover over it for the name of the agent and the full ID. A search of all projects also names the project.
- Use **↑** and **↓** to select a result and **Ctrl+C** to copy its excerpt. Press **Enter** or click to open its session at that message.
- A session page shows the title, project path, full session ID, first and last activity, Git branch and model where the CLI recorded them. Scroll up or down to load the rest. **Home** and **End** jump to the first and last message, **↑** and **↓** select a message. **Ctrl+click** adds or removes a message, and **Shift+click** or **Shift** with **↑** or **↓** selects a range. **Copy**, **Ctrl+C** or **Ctrl+Shift+C** copies all selected messages in order, each with its author and time. To copy only some text, drag over it, in the messages or in the information at the top. Double-click selects a word and triple-click a whole message. Then the same keys copy exactly that text. **Esc** returns to the results.
- Press **F5** to search again after the CLI writes new messages. If a selected message has changed, refresh before opening it.

The desktop reads these files on demand.

| Agent | Files | Variable |
|---|---|---|
| Claude Code | `~/.claude/projects` | `CLAUDE_CONFIG_DIR` |
| Codex, also compressed as `.jsonl.zst` | `~/.codex/sessions` and `~/.codex/archived_sessions` | `CODEX_HOME` |
| OpenCode 2 | `~/.local/share/opencode/opencode.db` | `XDG_DATA_HOME` |
| Antigravity | `~/.gemini/antigravity-cli/brain`, with titles and folders from `conversation_summaries.db` | |

The folders in this table can be links, for example to a larger disk. Links inside them are skipped.

GladTerm opens the two databases read-only for short moments and never creates files next to them. It reads no accounts or credentials from OpenCode's database. If another version changed the format or the database is busy, the search says so and still shows the results of the other agents.

Searches start with recently modified files and read newer messages first within each file. A message that has no time counts as old as the next newer result in its session. The time filter skips files that have not changed since then. GladTerm skips unreadable records, single records over 8 MiB and compressed files that hold more than 512 MiB. It searches prompts and replies, excluding tool output, private reasoning and the separate sessions of subagents. A visible message may still contain sensitive information.

**Related conversations** looks for a file path in supported edit requests, including Claude Code's Edit and Write tools, Codex's apply_patch and the edit and write tools of OpenCode and Antigravity, then shows the preceding user prompt. A request can fail or be declined. Edits made through ordinary shell commands may be missing.

These searches contact no remote services and never start an agent, resume a session or execute a recorded command.

#### The local index of conversations

The first search reads the transcripts directly. Afterwards, a background thread with low priority copies the prompts and replies of each transcript it read into a private index, so that later searches read little more than that. Results are the same with and without it, because every result still comes from the transcript. The index also lists the paths of requested edits for **Related conversations**. Only a search with some text starts this work. Closing the search window stops it after the current transcript. GladTerm indexes new and changed transcripts again. It adds the new part of a transcript that grew after it checks that the indexed part is the same. Each OpenCode session counts as one transcript.

- **It contains conversation text.** The copy is not encrypted and never leaves this computer. Only your account can open the folder. On Windows, the folder relies on the protection of your user profile.
- **Location.** `$XDG_STATE_HOME/gladterm/conversation-index/`, by default `~/.local/state/gladterm/conversation-index/` on Linux and macOS and `%LOCALAPPDATA%\gladterm\conversation-index\` on Windows. A second profile has its own folder. Each version of GladTerm uses a folder of its own inside, so windows of an old and a new version can stay open side by side. After a week without a change, the folder of the other version goes away.
- **Size.** In a test with 321 MB of generated transcripts, the index took 6.7 MB, about 2 percent. Transcripts with fewer tool results need a larger share. The limit is about 512 MB. The most recent transcripts come first, and GladTerm searches the others directly.
- **Delete it.** Remove the `conversation-index` folder at any time. The next search creates it again. After you delete a transcript, its copy stays until the next search of all projects, a folder or a related file. Remove the folder to delete it at once.
- **After you redact a transcript, remove the folder too.** The index can keep the old text until the next searches. If the edit left the length of the old part as it was and less than 256 KB of new text follows, searches can also miss the edit until the transcript grows further.

If GladTerm cannot write the index, it searches the transcripts directly. It replaces a damaged index and one from another version during a search.

## Tool call cards

An ACP session or a Lua adapter shows a card with the name and state of each tool call. For ACP, the card also has one shortened line with the command, the paths or the agent's title of the call. If the agent reports none of them, the card shows only its kind and state. Claude Code, Codex, OpenCode and Antigravity [combine a run of calls](#follow-what-the-agent-is-doing). Return to the original CLI for native prompts. An ACP permission request requires a choice in the running Chat. Reopening an event log cannot approve a request or send input.

## Two-way ACP

See the [ACP agent catalog](acp-agents.md) for additional programs and arguments.

Use a local window to open a new [ACP v1](https://agentclientprotocol.com/protocol/v1/overview) session. Before launching, sign in as required by your chosen agent and check which directories and tools it can access. The launcher never downloads software or retrieves credentials. For a quick trial, run `gladterm run opencode --acp` in your project directory.

| Program | GladTerm command | Required executable |
|---|---|---|
| OpenCode | `gladterm run opencode --acp` | [opencode acp](https://opencode.ai/docs/cli/acp/) |
| Claude Agent | `gladterm run claude --acp` | [claude-agent-acp](https://github.com/agentclientprotocol/claude-agent-acp) via the Claude Agent SDK |
| Codex | `gladterm run codex --acp` | [codex-acp](https://github.com/agentclientprotocol/codex-acp) via Codex App Server |
| A trusted ACP server of your choice | `gladterm run my-agent --acp -- --stdio` | `my-agent` on PATH. Set the trailing arguments according to the program's instructions. |

The Claude Agent SDK runs inside the external bridge. GladTerm does not bundle it. Starting an ACP bridge creates a separate process. To keep working in an existing Claude Code or Codex terminal, use **F6** in that terminal.

The launcher searches absolute directories on the caller's PATH for the program. Child processes inherit the daemon's environment, including the search path for interpreters such as Node. Install the bridges as needed, for example with npm using `@agentclientprotocol/claude-agent-acp` or `@agentclientprotocol/codex-acp`. Your chosen program determines sign-in, available models, subscriptions, and costs. A signed-in TUI alone cannot tell you which settings apply. For the original terminal interface, use `gladterm run claude --native`, `gladterm run codex --native`, or `gladterm run opencode --native`.

### Continuing a saved ACP conversation

From the same directory where the agent worked, ask for its saved conversations. For example, with Antigravity installed and signed in, run the following command.

```sh
gladterm run agy --acp --list-sessions
```

GladTerm asks the local agent for each [session list](https://agentclientprotocol.com/protocol/v1/session-list) page in this directory. The output shows session IDs, update times and titles when provided. The command starts the agent to query metadata without opening a PTY or loading conversations. Use `--cd DIR` to choose another folder. For a custom command, use the same arguments after `--` for both listing and continuing.

To find a conversation, add a word or phrase after `--list-sessions`. For example, `gladterm run agy --acp --list-sessions "release notes"` checks the displayed titles and session IDs on every page, ignoring case. GladTerm filters the results locally. The agent receives the same list request as before. This search does not load message bodies or resume any sessions.

Replace `SESSION_ID` with the agent's ID from the first column. Choose how to open it.

```sh
gladterm run agy --acp --resume 'SESSION_ID'
gladterm inline agy --acp --resume 'SESSION_ID'
```

The first opens a new GladTerm window. The second runs in the current GladTerm shell. If another window already runs the conversation, switch to it instead. For a detached GladTerm PTY, use `gladterm attach` with its numeric ID from `gladterm list`.

GladTerm checks the agent's [session capabilities](https://agentclientprotocol.com/protocol/v1/session-setup). It prefers `session/load` and shows up to 32 recent assistant replies, each clipped after 64 KiB. Earlier user prompts, private reasoning, tool results and approvals stay out of the replay. If the agent supports only `session/resume`, it restores its context without replaying earlier messages. If the requested conversation cannot be restored, GladTerm stops. It never silently starts a new conversation or sends a prompt. Listing and continuing are independent capabilities. Some agents support only one.

### Reading live ACP status

To add OpenCode to an open window, run `gladterm run opencode --acp --cd "$PWD" --detach` in a local shell on the same host. Note the session number, press **Ctrl+Shift+O** in the window, select that session and press **Enter**. In a checkout, use `./gladterm` for both the window and the new session.

Click the Chat status strip for the full values, including the launch directory. This is the folder passed to the agent at startup. It does not follow directory changes inside a tool. Narrow windows can show fewer fields in the strip. **Copy details** omits the directory and live metrics.

- [Session configuration](https://agentclientprotocol.com/protocol/v1/session-config-options) can identify the model, mode and reasoning effort. Agents can omit any of these.
- [OpenCode usage updates](https://opencode.ai/docs/cli/acp/#usage) can supply context tokens used, window size and cost. The percentage is the fraction of context in use. Last-turn token totals can cover multiple model calls. Neither value measures a subscription balance.
- **Tool calls** counts the running and pending calls the server has reported. **Child sessions seen** counts distinct child sessions observed during the current or last turn, including work carried into the turn. **Running child sessions** requires explicit lifecycle reports such as [OpenCode’s optional extension](https://github.com/anomalyco/opencode/blob/v2.0.32/packages/cli/src/acp/child.ts). A background child can outlive the parent turn. On a narrow strip, child activity takes priority over tool and plan counts. Click the Chat status strip for the separate numbers.
- Child reply text stays out of the parent answer. Review child requests during an active turn. A new permission request after the parent has stopped is canceled. Run the task in the foreground to review such requests.
- The [agent plan](https://agentclientprotocol.com/protocol/v1/agent-plan) shows progress on reported checklist entries. A checklist cannot establish how many independent processes or agents are running.

Reattaching restores the latest reported values. Missing data stays absent. These indicators have no effect on sending, stopping or approving.

### Sending, stopping, and approving

- Press **Enter** to send and **Shift+Enter** for a line break. Each text message can contain up to 64 KiB. Replies stream in as they arrive, and tool cards update by ID. **Stop** requests an interruption. Wait for the agent to end the turn before sending again.
- When a [permission request](https://agentclientprotocol.com/protocol/v1/tool-calls) arrives, review the command, directory, and full request before choosing **Reject** or **Allow once**. Approval requires a clear description of the action and exactly one option for a one-time grant. **Reject** uses a one-time rejection if available and otherwise cancels the request. Stopping cancels all pending approvals. An agent may act without asking GladTerm if it already has permission. Some agents go on by themselves after a turn, for example when a background command ends. Chat shows these replies and calls below the turn, and you can send a message at any time. A permission request without a running turn is canceled, and the connection log says so.
- Click the Chat status strip to see the event source, foreground program, sending method, hooks, and reason for any current pause. **Copy details** omits drafts and chat text. Press **F6** or choose **Connection log** in the tab menu for read-only diagnostics. Press **F6** again or click **Return to Chat** to go back. ACP servers communicate over standard streams and have no original TUI. If sign-in fails, resolve it in a regular terminal and reopen the session.
- [Chat hooks](worker.md#add-lua-hooks-to-built-in-chat) can process messages before submission and before display. `event.harness` is the NAME from the launch command. If a hook rewrites your input, submit it again to confirm. **F5** rebuilds the Chat view and hooks without starting a second agent or resending messages.
- Use `--cd DIR` to set the working directory and `--detach` to start in the background. Choose **Keep running** when closing the window, then use `gladterm attach ID` to reattach to the same running session. Resolved approvals never reappear as actionable requests. End the session with `gladterm close ID`. This launch method does not support `--socket` forwarding.

### Lifecycle and data

The same local daemon manages each [ACP helper process](../src/bin/gladterm-acp/main.rs) and its diagnostic terminal. Each helper starts one agent, opens one new or explicitly selected session, and handles at most one turn at a time. It provides a control socket in the private session directory. The UI verifies the peer process. The helper checks the turn and the current approval ID. The UI fetches approval details on demand from the running helper. Replaying a log cannot grant permission. This design trusts local programs running as the same system user and cannot isolate a malicious process running under that account. Start only programs you trust.

The event file stores assistant replies, submission markers, tool IDs, kinds and statuses, approval sequence numbers, reported configuration identifiers, usage and plan summaries, and errors in plaintext. For each tool call it also stores the one line that Chat shows, cut to 160 characters: the command, the paths of the files or the title from the agent. A later update of the call can add another line. These lines can contain sensitive information, such as a password in a command. The file omits tool output, file contents, changes, all other tool input and the content of approval requests. The launch directory is provided separately when connecting. Only the sending tab keeps the original prompts, with the most recent 32 available for redrawing. Replies and errors may also contain sensitive information. If you close the window and reconnect, placeholders appear for submitted prompts. The helper [reclaims old turns](#long-conversations-and-search) as you work. If it runs out of space within a turn, check the last request before starting another session. Closing the session on the daemon removes the directory. The agent manages its own history and credentials.

Each single-line protocol message can be up to 8 MiB. Up to 16 approval requests can be pending at once. GladTerm disables approval when the request, as Chat shows it, has more than 44,000 characters. The command appears twice there, so about 20,000 characters of it fit. Startup times out after 90 seconds. If the agent fails to acknowledge a stop request within 12 seconds, the connection closes. Check the state of your project before continuing.

GladTerm currently supports ACP v1 over standard streams, plain-text conversations, tool status, and one-time approvals. Interactive ACP sign-in, images, model switching, and client file and terminal requests are unavailable. The PTY is for diagnostics only and never sends messages. If you need to sign in or resolve a missing local dependency, use the original program.

## ACP and the original program

An [ACP prompt turn](https://agentclientprotocol.com/protocol/v1/prompt-turn) belongs to an explicit session. Starting ACP from the Chat button creates a new session. It does not import history or pending requests from the original TUI. Return to that tab for any prompts already in progress.

For an executable outside the built-in list, put its directory on PATH and pass the server arguments after `--`. For example, `gladterm run my-agent --acp -- serve --stdio` launches `my-agent serve --stdio`. The process must speak ACP over standard input and output.
