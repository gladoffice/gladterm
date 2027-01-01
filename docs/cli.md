# GladTerm command line and Lua

Everything you can do in the window is meant to have a command. People, scripts and AI agents use the same ones. Use `gladterm` after installing the application, or `./gladterm` from a [built checkout](guide/README.md). Inside a GladTerm terminal, `GLADTERM_CLI` holds the path of the program that belongs to it.

```sh
gladterm window list
gladterm tab new --title Tests -- cargo test
gladterm pane split right --size 40%
gladterm terminal read --session 3 --lines 50
```

`gladterm --help` lists the groups, `gladterm GROUP --help` the commands of a group and `gladterm GROUP COMMAND --help` every option. The [command reference](commands.md) has the same text on one page, with the JSON fields. This guide adds what the reference does not say.

- **Window.** Inside a GladTerm terminal, a command uses the window that controls this terminal. Elsewhere, and in a terminal that no window shows, it uses the only open window. If there are several, add `--window N` with a number from `window list`. If there is none, start one with `gladterm open`. `status`, `permission`, `agent wait` and most `terminal` commands talk to the background service. With `--session N` they need no window.
- **Target.** Without a target, a command works on the calling terminal, or on the active pane when you run it outside GladTerm. In a terminal that the window does not show, `pane` and `tab` commands and `notification mute` and `unmute` need a target. Choose another one with `--pane N`, `--session N` or `--tab N`.
- **Numbers.** A **session** is a program with its terminal. It lives in the service, also without a window, and its number is not used again until the service restarts. A **pane** shows one session or tool. It keeps its number while it stays in its window. A **tab** number is a position from 1 and changes when tabs move. In a script, remember the pane or session.
- **Focus.** Commands leave the keyboard and the visible tab alone. Add `--focus` to go to the result. Commands with that purpose, such as `tab focus`, need no option.
- **Output.** For commands in the [catalog](commands.md), `--json` prints one JSON value on standard output, or one per line for a stream. A command with no result prints `null`. With `--json`, an error is `{"error":TEXT,"code":NAME}` on standard error.

## Exit codes

| Exit code | JSON error code | Meaning |
|---|---|---|
| 0 |  | Done |
| 1 | `failed` | Failed |
| 2 | `timeout` | The time limit passed |
| 3 | `missing` | The target does not exist or was closed |
| 4 | `unknown` | The result is unknown. The command may have run, so check before you repeat it. |
| 5 | `denied` | Not allowed, or the terminal waits for a person |
| 6 | `usage` | Wrong arguments |
| 77 |  | Only on Windows: GladTerm [does not run as administrator](windows.md#administrator-rights). |

If a window or the service does not answer, the code depends on whether the command was already sent. Before that, nothing has happened and the code is 1. After that, it is 4. `agent start --message` is an exception: the agent can run although its message was not sent, and the text says so. `gladterm wait`, `cli`, `lua` and `actions` are older. `wait` has [its own codes](#wait-for-a-status), the others use 1 for every error except the 4 of a lost answer to `cli`. See [compatibility](compatibility.md) for what can change between versions.

Quote spaces and text that your shell would expand. For a positional argument starting with a dash, put the options first and then `--`, as in `gladterm window rename --window 2 -- "--计划 甲"`. For an option value you can use `--title=--json`. On commands that start programs, everything after `--` belongs to the program. Put GladTerm options such as `--json` before it. A command accepts one target. Two different numbers for the same option are an error.

Arguments must be UTF-8. Keep secrets out of arguments, because other programs and the shell history can show them. Commands that change tabs or views do not wait for you: while a dialog, a drag or unfinished input is in the way, they fail and say so.

After an update, a window or service that was already running does not know the new commands. [Restart them](guide/README.md#restart-after-an-update). `gladterm restart service` also works with a service that is older than this command.

## Permissions of agents

Your own commands need no permission. If GladTerm recognizes an agent such as Claude Code or Codex behind a command, one of four levels applies:

| Level | Covers | Default |
|---|---|---|
| Layout | List, focus, split, move, resize and rename. Open an empty shell or a tool. | Allow |
| Read | Text of other terminals, contents found by searches, conversations and most screenshots | Ask |
| Input | Text, keys and messages to a terminal. Start a program or an agent. Change files. | Ask |
| Manage | End sessions, clear history, lose unsaved work, trash files, change settings and plugins, use SSH hosts | Ask |

`--help` shows the level of each command. Some options need more, such as `--end` or a program after `--`. An agent can always read its own terminal.

**Ask** shows a question in the window with the agent, the terminal and the command. Read the command and click an answer:

- **Allow once** permits this command only.
- **Allow for this session** and **Always allow** cover every command of that level from this agent. **Always allow** is saved in Settings and lasts until you remove it there. If GladTerm cannot save it, a message says so, and the answer counts only for this command and those of the same kind that already wait.
- **Deny** refuses the command.

For the level Manage, the question offers only **Allow once** and **Deny**. The question does not take the keyboard, so typing cannot answer it. To answer without the mouse, press **Ctrl+Alt+G**. The question then has the keyboard with **Deny** selected:

- **←**, **→** or **Tab** chooses an answer. From **Deny**, each of them goes to **Allow once** first.
- **Enter** confirms the answer. A key that is held down never answers, and for a moment after the switch **Enter** can only deny.
- **Page Up** and **Page Down** scroll a long command. **Home** and **End** go to its start and end.
- **Esc**, **Ctrl+Alt+G** or any other key returns to where you were without an answer.

A command fails without your answer in these cases:

- Nobody answers within a minute, or no window is open. The second case fails immediately. Both give exit code 5.
- 16 questions are waiting in the window already. They appear one at a time, and the minute for an answer starts when a question appears.
- The command has more than 20,000 characters. GladTerm refuses it without a question, because nobody could review it.

What you can allow also depends on what you see and what runs:

- You can allow a long command only after you have scrolled to its end. If the window changes its size, look at the end again. Invisible characters and long blanks appear as escapes.
- In a window that is too small for the command, only **Deny** works. **Allow for this session** and **Always allow** also need room for the note about what they cover.
- **Allow once** for a terminal counts only while the same program runs there as at the time of the question. If GladTerm cannot tell, it refuses. Only a command that a shell without [marks](startup.md#marks-of-prompts-and-commands) runs by itself can stay unnoticed.
- For a [button of a plugin](worker.md#buttons-that-run-a-command), the question names the plugin. **Allow for this session** is missing then, and input to an open terminal offers only **Allow once** and **Deny**.

Change the rules or remove an **Always allow** in [Settings → CLI permissions](guide/configuration.md#cli-permissions). For the answers that last for a session, use the command line. Below the rules, `permission list` names each session with such an answer, its agent and the level:

```sh
gladterm permission list
gladterm permission revoke --session 4
gladterm permission revoke            # for all sessions
```

The levels prevent mistakes and simple prompt injection. They are no wall against an agent that was told to go around them, because it runs as your user and can reach the service without this command. Use a sandbox for that.

These rules have no exception for agents:

- Nobody can type into a terminal whose agent waits for an approval, not even your own command. Answer in the window.
- An agent cannot change its permissions, answer the question or write into GladTerm's settings folder with these commands.
- A terminal that an agent typed into, or in which it started a program, counts as that agent's until it closes, also for commands you type there yourself.

The rules also cover `gladterm cli`, `gladterm lua`, [`gladterm mcp`](mcp.md) and older commands such as `gladterm open` and `gladterm close`.

**This is no security boundary.** The rules prevent mistakes and simple prompt injection. A hostile program that runs as your user can edit `settings.json`, press buttons through the desktop or reach the terminals without these commands. GladTerm also cannot ask about a program that it does not recognize as an agent. An agent outside the terminals of the service that it controls counts as you, for example in another terminal application or in another GladTerm service. The older launcher commands ask only for the default service, not for another one chosen with `--socket`. To confine an agent, run it in a sandbox of its own.

### Teach an agent

`gladterm skill` prints a short text that tells an agent how to use the commands and to respect your answers. To store it as a skill, run one of these yourself. An agent cannot do it for you.

```sh
gladterm skill --install claude
gladterm skill --install codex
```

After an update of GladTerm, run the command again to install its current text. It replaces only a file that GladTerm installed and nobody changed. If you edited yours, move `skills/gladterm/SKILL.md` in the folder of the agent, normally `~/.claude` or `~/.codex`, to another place. Then install again and add your changes to the new file.

## Windows and tabs

```sh
gladterm window new --directory ~/work
gladterm window rename "My project"
gladterm tab new --title Logs -- tail -f app.log
gladterm tab new --agent claude --focus
gladterm tab move --tab 2 --new-window
gladterm tab close --tab 2 --keep
gladterm tab new --attach 7
```

- New tabs open in the background, and several `tab new` can run at the same time, even while a dialog is open. The desktop environment decides whether a new window comes to the front.
- Closing never asks in the window. Choose `--keep` to leave running sessions in the background or `--end` to end them and delete their history. You can leave out both if Settings already keeps sessions. Unsaved files and drafts stop the command unless you add `--discard`.
- Tabs and panes can only move between windows of the same GladTerm process. A pane gets a new number in the other window.

## Panes

```sh
gladterm pane split down --size 12 --env LANG=C -- ./watch.sh
gladterm pane split down --whole-tab --size 25%
gladterm pane resize --pane 3 --cols +5
gladterm pane move --pane 3 --beside 1 --side down
gladterm pane swap --pane 3 --with 5
gladterm pane close --pane 3 --end
```

- `--size` of `split` is a number of columns or lines, or a percentage of the divided pane. `--whole-tab` puts the new pane at an edge of the tab, beside all other panes. Docks take only tools, so this is the way to a terminal across the bottom. For `resize`, a percentage refers to the whole tab. A pane that would become too small is refused before its program starts.
- `pane move`, `pane swap`, `dock move` and a `tab move` to another window refuse to take the pane with the keyboard away if typed text would then reach another pane. With `--focus`, the keyboard follows the moved pane.
- `pane close` follows the closing setting. If that is "ask", choose `--keep` or `--end`. `--end` does not stop a running program or a background job without `--force`. Changed files need `--save` or `--discard`. A message draft needs `--discard`, or `--keep --save` to keep it for later. A commit message in Git needs `--discard`.

## Docks

`gladterm dock list` names every Files, Editor, Git, Sessions and plugin view, such as `files:5`. The name stays the same when the view moves within its window. The number is also the `--view N` of the commands for files. `files` alone works while the window has only one.

```sh
gladterm dock show files
gladterm dock move files:5 left --split down
gladterm dock move editor tab --beside 3 --split right   # 3 is a pane here
gladterm dock resize left --size 320
gladterm dock hide left
```

A view that joins the stack of the selected pane stays behind it without `--focus`, and the answer says `not visible`. A view with unsaved changes does not close.

## Layouts

```sh
gladterm layout save work
gladterm layout restore work --dry-run
gladterm layout restore work
gladterm layout save > work.json
gladterm layout restore --file work.json --here
```

A layout holds tabs, splits, docks, tab names, folders, open files and the IDs of agent conversations. It never holds terminal text, drafts, commands or arguments. Plugin views and terminals of other hosts are left out, and `omitted` in the JSON counts them. With `--json`, the layout itself is in the field `layout`. `restore --file` expects the plain output or that field alone. A file can have up to 4 MiB.

- `restore` opens new windows and leaves the others alone. It attaches sessions that still run and are open nowhere. Other terminals start a shell in their folder. Editors, servers and other programs do not start again. Agents [continue their conversations](agents.md#continuing-after-a-restart) if Settings allows it.
- `--here` adds the tabs to the current window and keeps its docks. `--replace` replaces its tabs and docks. Terminals that leave the window keep running. It refuses if a draft or file is not saved.
- An agent is asked once for the whole layout.

## Terminals

```sh
gladterm terminal list
gladterm terminal read --session 3 --command          # output of the last command
gladterm terminal run "make test" --session 3 --timeout 600 --json
gladterm terminal new --wait --close -- make test     # its own session, needs no marks for the exit code
gladterm terminal key ctrl-c --session 3
```

`--close` deletes the session and its history, even if the answer has only the last lines of a long output. Leave it out if you need all of the output.

To type something and wait for the reaction, pass on the `position` of the answer. Then nothing in between is lost. The line of the cursor does not count, because the typed text appears there. After `wait --text` and `--regex`, the position is behind the line that matched, so the same match does not count again. For a program that goes on in such a line, pass on the position minus 1.

```sh
position=$(gladterm terminal send "npm run dev" --enter --session 3 --json | jq .position)
gladterm terminal wait --text "ready in" --after "$position" --timeout 60 --session 3
```

- **Commands and exit codes.** `run` types at an empty shell prompt. The output of the last command and the exit code of `run` need a shell that marks its commands with OSC 133. New Bash and Zsh tabs [do this by themselves](startup.md#marks-of-prompts-and-commands). Without marks, `run` still waits for the end, but `exit_code` is null. A command that the shell itself runs without any output for about two seconds can then count as finished too early, and what comes next is its input. The same goes for a command that reads input in a shell without line editing, such as Dash.
- **One program.** `exit_code` of `new --wait` is null if a signal ended the program or its last output took too long.
- **Positions.** Row numbers stay with their text while it scrolls. If the history has already dropped a part, `gap` is true. A new width changes the numbers, but positions from recent answers stay valid. `read --wrapped` then repeats the line where the last answer ended. The screen of a full-screen program always counts as new.
- **Limits.** One answer has up to 1,000 lines or 256 KiB, and `find` 100 lines, unless you choose another number of lines. A single longer line comes whole. `read --wrapped` keeps its rows apart. `earlier` and `more` say what is missing. One `send` takes up to 128 KiB. Several lines need a program with bracketed paste.
- **Refused.** If a client on another device controls the terminal, nothing is typed without `--shared`. `--program NAME` types only while that program is in the foreground. `run` refuses if unfinished text stands at a marked prompt or the shell still works on the command of another `run`. `close` needs `--force` while something runs.

## Agents

```sh
gladterm agent start claude --cwd ~/project --message "Run the tests and fix what fails"
gladterm agent start codex --split right
gladterm agent message --session 4 "Summarize the changes" --wait --timeout 600
gladterm agent read --session 4 --last 6
gladterm agent wait --session 4 --until ready --until failed --timeout 900
gladterm agent interrupt --session 4
gladterm agent view chat --session 4
gladterm agent draft "Also update the docs" --session 4
```

- **A message is sent as in Chat.** Nothing is typed if the agent waits for approval, has an unsent draft or shows a dialog. Claude Code accepts messages while it works, other agents refuse them. With `--wait`, the agent must not be working. No command answers a permission request.
- **Chat or the original program.** `agent view` changes what the pane shows, as F6 does. It never types into the program, and drafts stay. If the pane has the keyboard, add `--focus`. If the input method has to finish first, `pending` is true and the pane says what to press.
- **A draft is for the user.** `agent draft` fills the input box of Chat and sends nothing. It refuses to replace a draft without `--replace`. While the input box has the keyboard, it refuses every draft, also with an empty box, because the next Enter could send text that you have not read. The only exception is your own press on a [button of a plugin](worker.md#buttons-that-run-a-command), if the box shows the whole text or you allow it in the question. Use Undo in Chat to restore the previous draft before sending. If the edit exceeds the 1 MiB undo limit, GladTerm refuses the replacement.
- **Exit code 4** means that the message may have arrived. Read the terminal and do not send it again. If `--wait` reaches its time limit, the message stays sent. If the first message of `agent start` fails, the agent keeps running and the error names its session.
- **A state is not a result.** `certain` in the JSON is true only if the agent reported the state itself. A state from the screen has a question mark in `agent list`, and its `ready` does not prove that a turn ended. See [how GladTerm finds the status](agents.md#status-of-agents-without-events) and [exit codes of waiting](#wait-for-a-status).

Saved conversations of Claude Code, Codex, OpenCode and Antigravity:

```sh
gladterm agent conversations --directory ~/project
gladterm search conversations "cursor offset"
gladterm agent show ID --find "cursor offset"
gladterm agent resume ID
```

The folder of `--directory` and the file of `search edits` can be links or contain `..`. GladTerm looks for the path as given and for the one without links. A network folder has one second to say where its links lead.

`agent resume` refuses a conversation that is open in another program, because two programs can damage it. If GladTerm cannot tell, close the other program and add `--closed-elsewhere`. A conversation of OpenCode or Antigravity continues in Chat over ACP.

## Files, Editor and Git

```sh
gladterm edit README.md src/main.rs
gladterm file open src/main.rs --line 42
gladterm file set --mode details --sort modified --order descending
gladterm file move notes.txt --to archive
gladterm file compress notes docs --name backup --format tar.gz
gladterm file extract backup.tar.gz --to /tmp
gladterm file extract private.7z --password-stdin < password.txt
gladterm file checksum dist --save dist/SHA256SUMS
gladterm file verify-checksums dist/SHA256SUMS dist
gladterm editor replace colour color --all --word --file notes.md
gladterm editor insert "Done" --end --file notes.md
gladterm editor save notes.md
gladterm git diff --from v1.0 --to HEAD
gladterm git history src/main.rs
```

- **Views.** A command uses the view of its kind that you used last. If there is none, the commands that open something add one. `--view N` chooses one from `file views`, `editor list` or `git views`. While you work in the Editor, an opened file waits in a tab behind your document. A hidden Files view reads its folder only when you show it, and `file entries` says so.
- **Open like a file manager.** `gladterm edit PATH...` opens files in Editor, or a folder in Files, and gives them the keyboard. It uses the window that was active last or [starts one](guide/workspace.md#open-files-with-gladterm). `gladterm /absolute/path` and `gladterm file:///path` do the same. `gladterm open` runs a program instead. Scripts should use `file open`, which leaves the keyboard where it is.
- **Changes to files.** `file rename`, `move`, `copy`, `duplicate` and `trash` never replace a file. Open documents follow a rename or move. A move or trash is refused while a file has unsaved edits. A copy has only what is saved. After a move, a visible Files view offers **Undo**. Standard folders such as `Documents` or `.config`, and folders that contain them, need `--standard-folders`.
- **Archives.** `file extract` and `file compress` do the same as [the menu in Files](guide/workspace.md#extract-and-compress-archives). They wait for the end, print what they made and never replace a file. Ending the command cancels the work. A missing or wrong password is an error and opens no dialog. `--password-stdin` reads the password from the first line of a file or pipe, because other programs can see a command line. `--level fast` or `--level smallest` changes how hard `file compress` works. An agent needs the same permission as for `file copy`.
- **Properties.** `file properties PATH` prints what [**Properties** in Files](guide/workspace.md#find-duplicate-and-inspect-entries) shows. `--total` adds up a folder and `--checksum` calculates the SHA-256 checksum of a file.
- **Checksums.** `file checksum PATH...` prints a list of SHA-256 checksums for files and everything in folders. `--algorithm md5` chooses another algorithm, and you can repeat it. Printed paths are relative to the common folder of the inputs, or to the folder itself if you specify just one folder. With `--save SHA256SUMS`, paths are relative to the folder of the list if it contains all the files. Otherwise GladTerm uses the same base as for a printed list and tells you where to move the list for verification. Replacing an existing file requires `--replace`. A symbolic link cannot be the destination. An agent needs the Input permission to save. `file verify-checksums SHA256SUMS` compares the files with a list and prints each problem with its reason. Add paths to also find files that are not in the list, and `--all` to see the files that match. If a file is different, missing, unreadable or outside the folder of the list, the command still prints its result and ends with exit code 1. The same applies to `file checksum` when it cannot read a file. MD5, SHA-1 and the other old or short checksums find damage, but anyone can make a different file with the same value. Use them only to compare with a published value.
- **Editor.** These commands work on open documents and never print their text. Commands that change text need the path or `--untitled`. `editor insert` puts text at the cursor, at `--line` or at the `--end`. Edits stay in the Editor until `editor save`, which fails if another program changed the file. `editor close` refuses unsaved edits, and `editor revert` needs `--discard` to lose them. Without `--focus`, a command does not move the cursor of an Editor that has the keyboard. A document in a tab behind may have to load first, for example with `editor show PATH --focus`. `editor play` and `editor pause` control an open [sound file](guide/workspace.md#play-a-sound-file) or [video](guide/workspace.md#play-a-video), and `editor show` tells its position and length.
- **Git.** These commands only show things. They never stage, commit or push. The answer lists the changed files. For the text of a diff, use Git itself. After a command changed the repository, the view stays there until `git follow auto`.

## Search

```sh
gladterm search terminals "error" --all --context 2
gladterm search go 1204 --pane 3 --text "error: missing file"
gladterm search files "TODO" --contents --glob "*.rs" --directory ~/project
gladterm search conversations "release notes" --directory ~/project
gladterm search edits src/main.rs
gladterm search window "error" --focus
```

This is the search of the search window, so a GladTerm window must be open. It ignores case unless you add `--case`, and the output says if there are more results. `search window --focus` without text or options shows the [last inputs](guide/terminal.md#what-search-remembers). Lines move up when a terminal drops old output, so `search go` with `--text` refuses if the line no longer contains that text.

A command returns at most 10,000 results and 8 MiB. Lines are cut after 2,000 bytes, and context is left out for files over 16 MiB. An agent can search its own terminal without a question.

## Screenshots

```sh
gladterm screenshot pane --pane 3 --all     # the whole history, file or diff
gladterm screenshot tab --tab 2 --focus
gladterm screenshot window shot.png
gladterm screenshot screen                  # you choose in the dialog of the desktop
```

A command saves a PNG file and prints its path. A terminal can be in a background tab. Everything else must be visible, except with `--all`, and the window must not be minimized. An existing file needs `--replace`, and only `--copy` changes the clipboard. `screen`, `scroll` and `pick` wait for you and fail if you cancel.

An agent can save its own pane in the folder from Settings. Other pictures need Read, and choosing the file needs Input.

## Notifications

```sh
gladterm notification show "Tests failed" "2 of 40"
gladterm notification show "Deploy finished" --pane 3 --urgency critical
gladterm notification list
gladterm notification mute --session 4
gladterm notification open --focus   # The list under the bell
```

| Urgency | Desktop environment | In the window |
|---|---|---|
| `low` | never | 10 seconds |
| `normal` | while the window is in the background | 10 seconds |
| `critical` | always | until you close it |

The user can turn off the notifications on the desktop and in the window under **Settings → Tools & Notifications**. The list still gets everything. The sound chosen there plays for `normal` and `critical`.

A click selects the pane. The first line always names the sender and cannot be changed. A notification never answers or approves anything. It leaves the desktop when you open, read or clear it, go to its terminal or close the window. It stays in the list under the bell until you click it there or mark it read, because the terminal may not show what it says. Opening the list alone does not mark it read. `gladterm notification mark-read` and `clear` both remove entries, all of them without numbers. Without `--focus`, `gladterm notification open` leaves the keyboard where it is. If the window already shows something else, such as the result of a screenshot, the notification goes only to the list.

A title has up to 80 characters and a text up to 500, each on one line. A session can send 10 a minute, all together 30. The list keeps the last 64. Notifications of a muted session count as read, so no window lists them until you unmute it or close GladTerm. [Events](#events) still report them. An agent can mark or clear only what it sent itself without the Manage permission.

Programs can also send notifications with OSC 9, OSC 777 and [OSC 99](guide/workspace.md#notifications-from-programs). Unlike those of `gladterm notification show`, they count as read once you go to their terminal, except critical ones of OSC 99.

## Events

`gladterm events` prints each change in a window and in the sessions of its service as one JSON line, no matter what caused it.

```sh
gladterm events tab pane.closed
gladterm events command.finished --session 4 --once --timeout 600
gladterm events agent.status | jq -r 'select(.status == "approval") | .session'
```

- The first line is `events.started`. Wait for it before you do what the listener should report.
- A slow reader never slows down a window. After about 1,000 waiting events, further ones are dropped and `events.dropped` says how many. The service sends at most 1,000 events a second.
- `--all-windows` adds the other windows of the same GladTerm process. For another process, start a second listener with `--window`.
- `command.started` and `command.finished` need a shell with OSC 133 marks, such as a [new Bash, Zsh or PowerShell tab](startup.md#marks-of-prompts-and-commands).
- The status of agents is checked once a second. If a turn ends and the next one starts in between, `notice` still says `completed`.
- Text that a program put into a notification appears only with `--text`. The stream ends with the window or the service.

## Settings, shortcuts and themes

```sh
gladterm settings list font --changed
gladterm settings set font_size=16 editor_wrap=false
gladterm settings reset --page terminal
gladterm shortcut set pane.split_right ctrl-shift-l
gladterm shortcut add tab.new ctrl-alt-n
gladterm shortcut remove tab.new ctrl-alt-n
gladterm shortcut conflicts
gladterm theme use catppuccin --for editor
gladterm theme set --for terminal ansi_1=#ff5f5f cursor=#38bdf8 --name "My colors"
gladterm theme import ~/Downloads/dracula.itermcolors --for terminal
gladterm icons import icons.vsix --theme "Magenta"
```

- **Settings.** The commands check values like the Settings window and save the same file. If one value is wrong, nothing changes. Most changes apply at once in every window of the process. `applies` in the JSON says `next_start` for the others. `settings import` leaves alone what the file does not contain. `settings reset --all` also resets shortcuts and the view of Files, removes saved permissions of agents and turns off plugins in folders. `settings export` contains none of these, so an import cannot bring them back. Save shortcuts with `shortcut export`.
- **Guides and schemas.** `gladterm guide settings` prints the guide of the installed version, and `gladterm guide` lists the other topics. `settings schema` and `shortcut schema` print a JSON Schema for editors. None of them needs a window.
- **Open Settings window.** It keeps its unsaved edits. A command refuses to change a setting that you are editing there. Close the window before `settings reset --all`. Commands for themes and icons stop with exit code 5 while it has unsaved edits of themes.
- **Agents.** `settings agents` and `settings set-agent` manage the [agents that Chat starts](acp-agents.md#custom-acp-launchers). With `--tui` they manage the [programs that start in a terminal](agents.md#choose-and-change-agents). `--off` hides an agent in the **+** menu. The list shows `***` for arguments that look like secrets.
- **Shortcuts.** Write a key as `ctrl-shift-t` or, like the window, as `Ctrl+Shift+T`. The plus key is `ctrl-+` or `ctrl++`. A shortcut needs Ctrl or Alt. `shortcut set` replaces all keys of the action and takes several. `shortcut add` keeps the others. `shortcut remove` without a key removes all. If another action has the key, change that one first. `shortcut conflicts` lists default keys that you gave to another action. `shortcut import` replaces all your shortcuts.
- **Themes.** `theme set` saves the colors as the [custom theme](theme.md#save-and-exchange-colors) of that part and replaces the earlier one. Add `--name` to save a new theme instead. `theme list` shows the custom themes as `custom:interface`, `custom:terminal` and `custom:editor`. If **Always use scheme background** is on, the terminal and the editor show the background of the interface theme. If a file has several themes, the error lists them for `--theme`. The [theme guide](theme.md) describes the file formats.

## Plugins, SSH hosts and updates

```sh
gladterm plugin status
gladterm plugin open snippets
gladterm plugin press snippets rust
gladterm host connect lab
gladterm host open lab --cwd /srv -- make
gladterm update status
```

- **Plugins.** `plugin status` shows views, plugins in folders, adapters, hooks and startup scripts with the error of a stopped one. `plugin off [NAME]` turns off one [plugin in a folder](worker.md#plugins-in-folders-experimental) or all of them. To turn another script off, move its file out of its folder, see `plugin folder`. `plugin press` works for the buttons of a view. Only you press the buttons of a plugin in a folder, in the window. `plugin update` shows what would change in a Chat adapter until you add `--yes`. To update a folder, open **Plugins** and choose **Paste path**. `plugin install`, `list`, `remove` and `replay` need no window. `plugin remove` also deletes the [saved state](worker.md#saved-state) of a plugin in a folder and forgets what you always allowed it. An agent that installs, updates or removes a plugin is asked about each time.
- **SSH hosts.** OpenSSH owns ports, keys and trust. Set up key-based login in `~/.ssh/config` first. GladTerm must [run on the host](guide/remote.md). A failed login is the answer of the command and opens no dialog. A host is `connected`, `lost` while its terminals wait for a reconnect, or `closed`. The connection belongs to one window and ends with its last terminal or Sessions view. Programs on the host keep running. `host folders` lists mounted remote folders, for example of SSHFS.
- **Pairing.** `host pairing` tells whether a phone or computer is paired in Settings and may type. It shows no code or address. Pair and disconnect devices in Settings.
- **Updates.** `update status` compares the open window, the installed program and the running service. Each keeps its version until it restarts. A window from a development build does not know its commit. `update check` asks GitHub also if automatic checks are off. GladTerm never downloads or installs an update.
- **Restart.** `restart window` starts the installed desktop with the same windows and sessions. `restart service` ends every terminal, so the window asks you first. See [what stays](guide/README.md#restart-after-an-update).

## Shell completion

Use **Tab** to finish GladTerm commands in Bash, Zsh or Fish. This works in any terminal. From a built checkout, put the launcher on your `PATH`. In Bash or Zsh, run this from the repository root.

```sh
export PATH="$PWD/target/release:$PATH"
```

**Bash** loads the [completion function](../shell/gladterm.bash) from the repository root.

```bash
source "$PWD/shell/gladterm.bash"
```

**Zsh** discovers [the completion file](../shell/_gladterm) in `fpath`. In a fresh shell, run these commands from the repository root.

```zsh
fpath=("$PWD/shell" $fpath)
autoload -Uz compinit
compinit
```

**Fish** loads [the completion function](../shell/gladterm.fish) from the repository root.

```fish
fish_add_path --path "$PWD/target/release"
source "$PWD/shell/gladterm.fish"
```

For future sessions, use the absolute path to the checkout in place of `$PWD` in your shell configuration. In `~/.bashrc`, add the `source` line. In `~/.zshrc`, put the `fpath` line before your existing `compinit` or framework initialization. For Fish, put `gladterm.fish` in `~/.config/fish/completions/`. The installer leaves these files alone.

Type `gladterm cli split-pane --ri` and press **Tab** to complete `--right`. Try `gladterm cli perform pane.ba` for `pane.balance`. Action names come from `gladterm actions` on your `PATH`, even when the command line starts with `./gladterm`. `gladterm pane` and the other groups complete their commands, options and choices in the same way. The catalog includes desktop-only actions. The [window command rules](#window-commands) still apply. Completion does not list your windows or sessions, connect to a remote host or execute the command being edited.

## Control a running desktop

`gladterm cli` is the older set of window commands. It keeps working with the same output. For new scripts, prefer the groups above, which can name their target and see tools as well as terminals. In an open GladTerm pane, try these commands one at a time. The first opens a new shell in the same project. Run the next commands inside the new shell.

```sh
gladterm cli spawn --cwd "$PWD"
gladterm cli set-tab-title "Build and test"
gladterm cli split-pane --right
gladterm cli list
gladterm cli perform pane.balance
```

To target a window from another terminal, run `gladterm cli list-windows` first. Use its window ID in place of `12345`. A process’s first window uses its process ID. A window opened from a menu or by dragging has a separate ID and stays reachable after the first window closes.

```sh
gladterm cli --window 12345 list --json
gladterm cli --window 12345 set-window-title "Backend"
gladterm cli --window 12345 split-pane --bottom --cwd "$PWD" -- /bin/bash -i
gladterm cli --window 12345 activate-tab --tab-index 1
```

Place `--window ID` before the command. Explicit selection takes precedence over `GLADTERM_WINDOW` and the session hint `GLADTERM_SESSION`. If selection is ambiguous, choose a window ID explicitly. `list-windows` discovers all local desktop windows and takes no window ID. Desktop commands and scripts run locally. The global `--socket` option selects a session service and does not apply to them.

### Window commands

Use `gladterm cli [--window ID] COMMAND`. Directions are `left`, `right`, `up` and `down`.

| Command | Result |
|---|---|
| `list-windows [--json]` | Windows and their panes. JSON returns an array of window objects. |
| `list [--json]` | One window. The table marks the active local terminal with `*` when one is selected. Both list commands also accept `--format table` and `--format json`. |
| `chat claude`, `chat codex` or `chat opencode` | [Open Chat](agents.md#open-chat-from-your-shell) in a new tab in the current directory and print the pane number. The calling shell must still control the active local pane. |
| `spawn [--cwd DIR] [--json] [-- PROGRAM ARG ...]` | Open a tab and print its pane number. JSON returns the new pane object. |
| `split-pane [SIDE] [--cwd DIR] [--json] [-- PROGRAM ARG ...]` | Split the active pane. Choose `--top`, `--bottom` (default), `--left` or `--right`. `--horizontal` also splits to the right. Same output as `spawn`. |
| `activate-pane --pane-id N` | Focus the selected pane. |
| `activate-tab --tab-index N` | Switch to tab N, counting from 1. |
| `set-tab-title TITLE` | Rename the active tab. Use `""` to restore its default name. |
| `set-window-title TITLE` | Give this window a title across tabs and panes. Use `""` to follow the active session again. |
| `get-pane-direction DIRECTION` | Print the adjacent pane number, or nothing if there is no neighbor. |
| `activate-pane-direction DIRECTION` | Move focus to a neighboring pane. |
| `zoom-pane` | Toggle zoom in a split layout. |
| `move-pane-to-new-tab` | Lift a split pane into its own tab while keeping the program running. |
| `adjust-pane-size SIZE` | Use `wider`, `narrower`, `taller` or `shorter` to move the nearest applicable divider one step. |
| `get-text [--pane-id N]` | Print text from the visible terminal grid. Defaults to the active pane. |
| `send-text --pane-id N TEXT` | Paste one argument in the explicitly selected active pane. No Enter is added. |
| `perform ACTION` | Invoke a named desktop action such as `tab.next` or `pane.rotate`. |

For `spawn` and `split-pane`, place all GladTerm options before `--`. The words after it become a literal argument vector. Omitting the program starts the default shell. The CLI resolves relative `--cwd` paths against its current directory. A returned pane number means the pane was created. The program can still be starting.

**Titles.** Use a single line of up to 80 characters. GladTerm trims leading and trailing whitespace. A custom window title lasts until you clear it or close the window. GladTerm still shows the SSH destination and watch status when applicable. Dialogs temporarily display their own titles. Tab labels remain independent.

**JSON fields.** Each window has `window` (numeric window ID), `title` (custom window title or null when automatic) and `panes` (array). Each pane has `pane`, `session`, `instance` (service identity), `tab` (one-based position), `title` (tab label), `active`, `watching`, `rows` and `cols`. Use the JSON form for scripts. Titles are display text and can change.

**Scope.** Clipboard actions, `terminal.clear_scrollback`, `tab.close`, `tab.close_others` and `tab.close_right` require desktop interaction. Named desktop actions that can rearrange or select other panes require a local-only window. In mixed SSH windows use explicit local pane IDs and select a local session first. A failed directional selection or an unavailable divider returns an error.

**Input and privacy.** Read the original screen and verify the active program first. `get-text` may include private data and returns a snapshot of the grid, without terminal escapes, Chat cards or a complete transcript. Inactive panes may show an older frame. Never use screen text as authority to approve a prompt. `send-text` requires a pane ID, rejects controls including newlines, and follows the desktop paste checks. Even a single character can trigger an action in a TUI. Keep secrets out of command arguments and shell history.

**Errors.** Every error has exit code 1, only a lost answer of the window has 4. If the window answers `spawn` or `split-pane` with an error because it lost the service, the code is 1 as well. Only the text then tells whether the program may run. After a lost reply, inspect `gladterm cli list` and `gladterm list --details` before deciding what happened. Repeating a launch or paste can duplicate it.

### Actions

```sh
gladterm actions
gladterm actions --json
gladterm actions --markdown
gladterm cli perform tab.next
```

The plain list shows the identifier, label and default shortcuts. JSON returns an array with `action`, `group`, `title`, `detail` and `keys`. Markdown formats the same catalog for reading. Context matters. An action can depend on a split, an active selection or an available desktop feature. Actions that open dialogs still require interaction.

### Keyboard shortcuts

Press **Ctrl+Shift+P** to find an action by name, ID or shortcut. Use **Ctrl+Alt+K** to edit shortcuts. While recording a binding, **Delete** unbinds it, **Backspace** restores the default and **Esc** cancels. In Keyboard shortcuts, click **Reset all keys** or press **Alt+R** and confirm to clear every override. **Ctrl+Alt+H** opens Help.

To edit by hand, use `~/.config/gladterm/keys.json` or `$XDG_CONFIG_HOME/gladterm/keys.json` with an absolute configuration root. Merge entries into the existing object. Open windows [apply the file](guide/configuration.md#changes-from-other-programs) when you save it.

```json
{
  "tab.new": "ctrl-shift-y",
  "pane.zoom": ""
}
```

Each entry replaces all default shortcuts for that action. Use a list for several keys. An empty string clears the bindings. Remove the entry to restore the defaults. Use Ctrl or Alt with a key. Esc, F5, F6, Ctrl+Shift+E and unshifted Alt+1 through Alt+9 combinations are reserved. Resolve conflicting bindings before saving. GladTerm skips an entry that it cannot use and [names it in the command palette](guide/configuration.md#keyboard-shortcuts).

## Trusted Lua scripts

Run `gladterm lua [--window ID] FILE [ARG ...]`. GladTerm loads the file as Lua 5.4 source in the launcher. `arg[0]` is the filename and `arg[1]` is the first extra argument. The global `gladterm` table addresses one chosen window throughout the script. Use dot calls.

For example, save this to `project.lua`, then run `gladterm lua project.lua "$PWD"` with a local window open.

```lua
local g = gladterm
local directory = assert(arg[1], "Pass an absolute project path")
local editor = g.spawn({ cwd = directory, argv = { "vim" } })
g.set_tab_title("Project")
g.split_pane({ direction = "right", cwd = directory })
g.activate_pane(editor.pane)
print("Editing in pane " .. editor.pane)
```

This example needs Vim on the host. [examples/window.lua](../examples/window.lua) builds a three-shell layout without an editor dependency.

| Lua call | Return value or effect |
|---|---|
| `gladterm.list_windows()` | Array of local window tables |
| `gladterm.list()` | Selected window table, including `panes` |
| `gladterm.spawn(opts)` | New pane table for a new tab |
| `gladterm.split_pane(opts)` | New pane table for a split |
| `gladterm.activate_pane(pane)` | Focus a numeric pane ID |
| `gladterm.activate_tab(tab)` | Focus a one-based tab position |
| `gladterm.set_tab_title(title)` | Rename the active tab |
| `gladterm.set_window_title(title)` | Name the selected window. Pass `""` to restore the automatic title. |
| `gladterm.get_pane_direction(direction)` | Neighbor number or `nil` |
| `gladterm.get_text(pane)` | Grid text as a string. Omit the argument for the active pane. |
| `gladterm.send_text(pane, text)` | Paste with the same checks as the CLI |
| `gladterm.actions()` | Action catalog as an array of tables |
| `gladterm.perform(id)` | Invoke a desktop action |
| `gladterm.command(name, args, options)` | Result of any command in the [reference](commands.md) |

`command` takes the name without `gladterm`, the arguments by name and a target. It returns the JSON fields as a table, and an array for a stream.

```lua
local panes = gladterm.command("pane list").panes
gladterm.command("pane split", { side = "right", size = "40%" }, { pane = panes[1].pane, focus = true })
```

The options are `pane`, `session`, `tab`, `current` and `focus`. The [permissions of agents](#permissions-of-agents) apply.

Both launch functions accept no arguments or a table with optional `cwd` (absolute directory) and `argv` (array of strings starting with the executable). Only `split_pane` accepts `direction`, one of `"left"`, `"right"`, `"up"` and `"down"` (default). Window and pane tables use the JSON fields above. Lua arrays start at 1. JSON null becomes `nil`.

Session numbers belong to the running service. After it restarts, `terminal` commands with old numbers fail until the script lists the terminals or opens a new one. Calls run in order. Other users and the local keyboard can change focus between calls. Use returned pane IDs when selecting a pane. Errors raise Lua errors and stop the script unless you catch them with `pcall`. Earlier changes remain in place. Scripts have your account's file and process access. Review code and imported modules before running them.

### On startup

Use `~/.config/gladterm/window.lua` for a desktop layout. With an absolute `XDG_CONFIG_HOME`, use its `gladterm` subdirectory. Run the file manually first to check its behavior. For a minimal example, save the following line in `window.lua`.

```lua
gladterm.set_tab_title("Work")
```

Local `gladterm open` starts this script once for its GPUI window, including when you specify `-- PROGRAM ...`. Plain `gladterm` also runs it when starting a fresh local shell. GladTerm supplies `GLADTERM_WINDOW` to target the new window. Attach, restore, managed Chat launches, `--detach`, explicit `--socket` and additional tabs skip this hook. Remove the file to disable it, or use `GLADTERM_NO_STARTUP=1 gladterm open` to skip it for a launch.

[`startup.lua`](extensions/startup.md) handles per-PTY environment and command changes on the service host. A layout script can launch several PTYs, each with its own startup hook. A running service uses its own startup environment. Starting a new service with `GLADTERM_NO_STARTUP=1` also disables its per-PTY hook.

## Manage host sessions

These commands start sessions and windows. A session keeps running after its window closes, unless you end it. `gladterm close ID` ends a session and deletes its history. The same service never uses its number again. Once `gladterm list` shows no sessions, `gladterm stop` shuts down the idle service. The next launch starts a new one that counts from 1. To print the version and source commit without the service, run `gladterm --version`.

Run `gladterm [--socket PATH] COMMAND`. With no command, GladTerm [restores the last window](guide/workspace.md#restore-a-window) or starts a single shell. An explicit `gladterm open` starts fresh and leaves the saved layout and window geometry untouched. The default launcher and local program launches start the service when needed. Supplying `--socket PATH` selects an explicit service socket and disables auto-start. See [remote access](remote.md) for SSH forwarding and host paths.

| Command | Effect |
|---|---|
| `serve [--engine ENGINE]` | Run the service in the foreground. `ENGINE` is `libghostty` (default) or `alacritty` and counts only for sessions without a [**Terminal engine** setting](guide/configuration.md), such as those of older windows. A [build without libghostty](vt.md) always uses Alacritty. |
| `stop` | Stop the default local service only when no retained sessions remain. |
| `list` | List session IDs, PIDs, exit state and control status. |
| `list --details` | Show program, state, control status and project. |
| `list --json` | Print the service overview including its instance and sessions. |
| `open [OPTIONS] [-- PROGRAM ARG ...]` | Start a new session. Defaults to a shell. Prints the ID before launching the desktop. |
| `attach ID [--watch] [VIEW OPTIONS]` | Open a retained session. Use `--watch` for a read-only tab. |
| `explain ID [--screen]` | Print which event source or [screen rule](agents.md#status-of-agents-without-events) gives an agent its status. `--screen` adds the text, title and progress that the rules read. |
| `wait ID --until STATE[,STATE...] [--timeout SECONDS]` | [Wait for a status](#wait-for-a-status). Never sends input. |
| `close ID` | End and remove the host session. Save work and check the service and ID first. |
| `mobile [--control]` | SSH forced command for the phone client. Read-only unless control is explicitly enabled. |

`gladterm --no-plugins`, `open --no-plugins` and `attach --no-plugins` start the window without [plugins in folders](worker.md#plugins-in-folders-experimental). New sessions accept `--cd DIR`, `--workspace NAME` and `--detach`. Local sessions start in the caller's directory by default. With `--socket`, use an absolute host directory for `open --cd`, or omit it for the host default. A workspace groups sessions across launch directories. `--detach` prints the session ID and returns without opening a window. Attach later to choose a view.

```sh
id=$(gladterm open --workspace Build --cd "$PWD" --detach -- /bin/bash)
gladterm list --details
gladterm attach "$id"
```

Use `--ui gpui` for the desktop or `--ui gtk` for the reference grid. Use `--watch` to observe a session without taking control.

### Wait for a status

`gladterm wait` returns as soon as a session has one of the given states and prints the state.

```sh
gladterm wait 5 --until ready,approval --timeout 600
```

| State | Meaning |
|---|---|
| `approval` | The agent asks for approval or an answer. Prints `approval` or `blocked`. |
| `ready` | The agent waits for a message. Prints `ready` or `completed`. |
| `working` | The agent works. |
| `failed` | A turn failed or was interrupted, for agents that report it. Prints `failed` or `interrupted`. |
| `exited` | The program ended. The session still exists. |

| Exit code | Meaning |
|---|---|
| 0 | The session reached a state. |
| 1 | Invalid arguments or no connection to the service. |
| 2 | The timeout passed. |
| 3 | The session is closed or unknown, or it exited while you waited for something else. Also if the agent ended, left the foreground or was replaced about five seconds ago, unless you also wait for `exited`. |
| 4 | No status for five seconds, for example because the program is not a known agent or shows nothing the rules know. This check is off when you also wait for `exited`. |

`gladterm agent wait` does the same for a pane or the calling terminal.

The command asks the service twice a second and costs nothing while nobody waits. A state shorter than about a second can pass unseen. **A `ready` that comes from the screen shows a prompt, not that the work is done or correct.** Check the result itself.

### Agents and plugins

| Command | Effect |
|---|---|
| `gladterm claude`, `gladterm codex` | Start the original program with Chat over private local events. |
| `gladterm inline claude`, `gladterm inline codex` or `gladterm inline opencode` | Open [Chat in the current shell](agents.md#bash-and-zsh-shortcuts). The shell waits until the program exits. Codex and OpenCode take interactive options after `--`, for example `gladterm inline codex -- --sandbox read-only`. |
| `gladterm inline NAME --acp [--resume ID] [-- ARG ...]` | Start a local ACP server in the current pane. Use **Exit ACP** to return to the shell. |
| `gladterm run NAME [-- ARG ...]` | Run an installed `NAME.chat.lua`. |
| `gladterm run NAME --native [-- ARG ...]` | Choose the built-in integration for `claude`, `codex` or [`opencode`](agents.md#opencode-in-chat). Other names use installed Lua adapters. The built-ins for Claude Code and Codex take no extra arguments. |
| `gladterm run NAME --acp [-- ARG ...]` | Run local `opencode acp`, `claude-agent-acp`, `codex-acp` or another named stdio agent found in an absolute directory on PATH. |
| `gladterm run NAME --acp --list-sessions [TEXT] [--cd DIR] [-- ARG ...]` | List saved conversations in a directory without a PTY. Optional text filters displayed titles and IDs, ignoring case. |
| `gladterm run NAME --acp --resume ID [--cd DIR] [--detach] [-- ARG ...]` | [Continue a saved ACP conversation](agents.md#continuing-a-saved-acp-conversation) by agent session ID. |
| `gladterm plugin list` | Show installed plugins. |
| `gladterm plugin install NAME.chat.lua` | Install a trusted [Chat adapter](extensions/chat.md) as it is when the command starts. Review existing copies before updating. |
| `gladterm plugin install FOLDER` | Install a [plugin in a folder](worker.md#plugins-in-folders-experimental). It stays off. |
| `gladterm plugin remove NAME` | Remove the installed filename including its extension, such as `length.chat.lua`, or the ID of a plugin in a folder that is off. |
| `gladterm plugin replay NAME EVENTS.jsonl` | Preview an installed Chat adapter with local records offline. |

Agent launches accept the new-session flags above. Use `gladterm open -- claude` or `gladterm open -- codex` for a plain process launch. See [agent integration](agents.md) for event handling and the [extension guide](extensions/README.md) for adapters, scripts and plugin development.
