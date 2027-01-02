# Code review log

Each entry records which commit a review read, what it covered, which model read it and what it left out. Entries name commits instead of line numbers because lines move with every change.

## Find code written since the last review

Take the commit from the newest full review below.

```sh
# Files changed since that review, most changed first
git diff --numstat 36178313 -- '*.rs' '*.py' '*.sh' | sort -rn | head -40

# The new lines in one file
git diff 36178313 -- native-ui/src/chat.rs
```

`git blame` shows the commit behind each line. A line from an unreviewed commit has not been reviewed.

## Add an entry

- Commit the reviewed code first so that the entry can name it. Copy the commit from `git log`.
- List what was only sampled or not read. An unread file is more useful to the next reviewer than a general claim of full coverage.
- Count findings by severity: **P0** loses data, sends unintended input or breaks a security boundary. **P1** crashes, hangs or gives a wrong result. **P2** is minor.
- Say whether findings were reproduced or only read from the code, and what happened to them.
- Keep session text, credentials and private paths out of this file.

## Reviews

### 2027-01-02 · Chat compared with four terminal programs

| | |
|---|---|
| Code read | `43107bbb..51e2c30d`: what the terminal programs of Claude Code, Codex, OpenCode and Antigravity show, compared with Chat in about 210 cases, and the repairs. The drawing of Markdown in replies. `3981891b`, `0fd6bbcd` and `c36df654`: links with `file://` addresses. `d7158087` and `a70533b5`: typed messages of Codex |
| Models | Claude Opus 5.6 compared the programs and wrote the code. Codex (`gpt-6.3-astra`) read each part, then its repairs once, and at last the joined result with the conflicts that were solved by hand. |
| Findings | 56 in the parts and two in the joined result. The worst ones: a message queued for one Codex conversation appeared in the next, an OpenCode message ran with the old agent although the terminal showed Plan, `*` and `#` of a reply disappeared, and a marker of unread messages that pointed past the end closed the window. Since Ctrl+Z was repaired, the launcher of Claude Code stays its parent, and five places took it for Claude Code. |
| Outcome | Repaired, except for the points below. The worst ones have tests that failed before. |
| Known and left | Below about 44 columns OpenCode does not name its agent, so Chat cannot compare it. Progress of a queued Claude Code turn can stay after `/rewind`. Changes of an edit that arrive more than a second late need a click. Two addresses with an invisible character between them look joined. A code block that is still being written below a list marker alone on its line can take in the next item. Antigravity that ends in a hidden tab can continue after a restart. A `file://` address directly before a full-width bracket links to its folder. Some ways to open one conversation twice remain from before, such as an ACP pane and the own terminal program of the same agent. After an interrupted Antigravity edit, the missing result is marked only with the next message. A Claude Code conversation is resumed in the wrong configuration if GladTerm itself starts with another `CLAUDE_CONFIG_DIR` than before. |
| Not covered | The real Antigravity program. A stand-in played its screens and files. |

### 2027-01-02 · Settings asks before it drops changes

| | |
|---|---|
| Code read | `588d01e3`: closing Settings with changes in its form asks to save or discard them. `36a52d5b`: the repairs |
| Models | Claude Opus 5.6 wrote the code. Codex (`gpt-6.3-astra`) read it once and the repairs once. |
| Findings | Three. A discarded change could stay in the form when the main window was busy, and a later Save wrote it. The question took away the color of **Restore** in the color picker. A restart lost a theme name that was being typed. |
| Outcome | The first and the third were repaired, and the second where the window frame closes Settings. |
| Known and left | A click outside the color picker closes it, also a click on Close. When you open it again, **Restore** brings back the color it then shows, not the one before. |
| Found by its test | When a command closed a tab before it was drawn, the keyboard stayed in the removed tab. Codex read two versions of that repair. The first could take the keyboard from a new Editor, and the second missed Sessions. The last one, `6156a03f`, follows its advice and was not read again. |

### 2027-01-02 · Messages typed in the terminal, and marks of Arabic letters

| | |
|---|---|
| Code read | `e3191428`: Chat shows the text of messages that you typed in the terminal. `d963873a` and `eea9e2b2`: glyphs of one letter and its marks are placed together |
| Models | Codex (`gpt-6.3-astra`) read a first version of the first part, its replacement, and the second part once. Claude Opus 5.6 wrote the code and the repairs. |
| Findings | The first version matched messages by their text and had nine points, such as a withdrawn message that looked sent. The replacement uses the turn that Claude Code names and had two. One in the second part: a letter of some Persian words could not be selected. |
| Outcome | The first version was thrown away. The Persian words were repaired with one rule in `961ff254` and have a test with real fonts. Codex read that repair and found nothing. In the same reading it found nothing in `f5c1b8fc`, which lets the service recognize the desktop of the Nix package. |
| Known and left | A message that you type as literal `<agent-message>` tags can lend its text to the next queued one. Short literal `<pasted_content>` tags in a message are not shown. |

### 2027-01-02 · Before the release of beta.1

| | |
|---|---|
| Code read | Twelve late commits that only their author had read, from `2c96b58b` to `dfa4e5a7`. The joined result of `4f56ec42..9bf63781`. Every claim of the release notes, compared with the code. Then the repairs, up to `23162961` |
| Models | Codex (`gpt-6.3-astra`) read all of it in three parts and the repairs once. Claude Opus 5.6 wrote the repairs. Claude read the last two changes after that. |
| Findings | Eight in the late commits, seven in the joined result and 26 in the release notes. The most useful ones were in the notes: closing a window can end its sessions if the user chose that once, drafts saved with **Ctrl+S** in alpha.1 are lost on a restart, and two update commands did not fit every installation. |
| Outcome | The notes were corrected. In the code, a search on a host no longer takes a cut line for a whole one, a click on a video is decided once, and a file that an agent sends again has its own preview. One repair was taken back because it could move the caret while you type. |
| Known and left | After a click on an old match in a large file of a host, the hint that the match is gone can disappear when the rest arrives. Two windows that save different pictures under one new name in the same moment keep only one. A folded group of pictures can change its order while the keyboard is in it. A click on a video in a slow folder can open Editor after you closed it. Six windows full of large video previews at 3× scale load them again and again. Two different prompts of over 2,000 lines with the same beginning can be mixed up by **Copy** after **F5** in a conversation of more than 4 MiB. Settings drops changes without a question when you close it, as in alpha.1. |

### 2027-01-01 · One rule for Markdown in Chat, and videos in Chat

| | |
|---|---|
| Code read | `d2acd169` to `b9fcc355`: your own messages are formatted like replies. `05ecf22e` to `80a2b163`: previews of videos that Claude Code sends |
| Models | Codex (`gpt-6.3-astra`) read the first twice and the second three times. Claude Opus 5.6 wrote the code and the repairs. |
| Findings | Thirteen about Markdown, among them a panic after a pasted carriage return, much work for a message with tens of thousands of lines, and pictures missing below a table. Twelve about videos, most of them about a video that starts to play after you went elsewhere. |
| Outcome | The button that showed your own messages in another way than replies is gone, with about 250 lines. Eight findings about Markdown were repaired. The first repair of the videos brought new faults, one of which could lose unsaved text, so it was replaced by a smaller design: Editor decides when it draws the video. The last finding about it, a key pressed in the same moment, was repaired without another reading. |
| Known and left | A copied selection has the formatted text, as in replies. A message is shown up to its first 65,000 bytes or 2,000 lines. **Copy** gives all of it, but for a conversation read from a transcript without blank lines at its end and with a replacement character for a lone carriage return. |

### 2027-01-01 · Changes from the first trial of the beta

| | |
|---|---|
| Code read | `e6a56145` and `4398cd67`: the Markdown button of your own messages in Chat. `bc02f111` to `dcdcf2ee`: the menu of pictures in Chat. `a805da63`: Refresh beside Parent folder in Files, and how the three were merged |
| Models | Codex (`gpt-6.3-astra`) read the first two twice and the third once. Claude Opus 5.6 wrote the code and the repairs. |
| Findings | Four about the button, for example a late answer that left no way back to the source, and formatting every message when a conversation opened. Seven about the menu, for example a file created during **Save image as** could be replaced. Two about Refresh: the demo on the website cut off a button at 1,024 pixels, and in a pane of about 90 pixels Refresh stands below Parent folder. |
| Outcome | The demo was repaired. Panes that narrow stay as they are. All four about the button and four about the menu were repaired. Three are left on purpose: for a file on disk, the menu uses the file as it is now, like a click does, and it can offer an entry that then shows an error while the preview loads. After you confirm that **Save image as** replaces a file, it also replaces a newer version of that file. |

### 2027-01-01 · Text from right to left

| | |
|---|---|
| Code read | The branch for Hebrew and Arabic text up to `d667bc74`: the order of rows in GPUI, carets and clicks, Editor, Chat and Markdown |
| Models | Claude Opus 5.6 wrote two designs and the code. Codex (`gpt-6.3-astra`) read the first version twice and the second version three times. |
| Findings | 20 points in the first version, most of them from one cause: it broke lines by its own rules. The second design lets GPUI break the lines. In that version Codex named 11 points in the first part, 11 in the whole and 2 in the last repairs. |
| Outcome | Repaired were the faults that changed text without such letters, hidden passwords, and marks that took the width of a letter. Real fonts on Windows showed one more. The others are limits, named in the [guide](guide/workspace.md): in mixed lines the caret or a selection can be one place off, and a few words in Markdown can change their order. No reader of Hebrew or Arabic has tried it yet. |

### 2027-01-01 · The last changes of the beta and the packages of the website

| | |
|---|---|
| Code read | `eb79ec14..4f56ec42`: newer packages of the website, two of them major versions, bold text beside Chinese, Japanese and Korean letters, shorter paths in Chat on Windows, and five tests |
| Models | Codex (`gpt-6.3-astra`) read them. Claude Opus 5.6 wrote the repairs. |
| Findings | Five. The new rule for bold text could break code and addresses that contain two asterisks, which no page has, and took too long for very long paragraphs. Without a known folder, a tool line on Windows lost its first backslash. Two tests were less strict than before. |
| Outcome | Four were repaired. One test still waits up to five seconds for a port to close, because another process can hold it for a moment. |

### 2027-01-01 · The joined changes of the beta

| | |
|---|---|
| Code read | The merges of about 25 branches up to `7f8e24cd`, compared with both of their parents, in three parts: files on a host, Chat, and everything else |
| Models | Codex (`gpt-6.3-astra`) read them. Claude Opus 5.6 wrote the repairs. |
| Findings | None in Chat. Six elsewhere, each from two branches that met. The most serious: unsaved text of a file on a host did not hold back a logout of GNOME, and a held Enter that chose an encoding could replace selected text. |
| Outcome | All six were repaired. Window tests cover both of these. Codex read the repairs again and named seven smaller points, none of which loses text. Four were repaired. Three rare ones are left: a match chosen while an unknown save is being checked, the patch of a file deleted after an unknown save, and a held key that belongs to another window. |

### 2027-01-01 · The whole code, second complete reading

| | |
|---|---|
| Code read | `1616f09b`, in 17 areas: service, grid, control crate, command line, both halves of Chat, tabs, pages, plugins, Editor, viewers, Files, Git, remote access, platform code, phones, and packaging with the scripts |
| Models | Claude Opus 5.6 at medium effort read each area completely and tried to refute every finding in the code. Other agents of the same model wrote the repairs, in nine branches. Codex (`gpt-6.3-astra`) read each branch, most of them twice. |
| Found | About 40 findings, all from reading, none a crash in normal use. Examples: Backspace after a character of several bytes left part of it in programs that read whole lines. A service started with an ignored hangup passed this on, so programs could outlive a closed terminal. One reset connection could end the service on Windows. Files on volumes without file locks could not be saved. |
| Outcome | Nearly all were repaired. All of it went into beta.1. The rounds of Codex after the repairs found mistakes in several of them, such as a rule for clicks that missed two cases. Third rounds took only serious points. |
| Run | 1,531 unit tests of the desktop and its lint for Linux and Windows pass on the merged state `21a0d10a`. |
| Known and left | Some network drives are known under two names, and a click compares only the name. An older service and a program that stops reading can still disconnect after much mouse movement. An edit made while the check before a branch switch runs stays in Editor and shows a conflict. On drives without locks, an upload to a host can hold up other saves for some seconds. |
| Not tried | The questions before a logout of GNOME and KDE by a person, real phones, real network drives |

### 2027-01-01 · Search and source locations on an SSH host

| | |
|---|---|
| Change | The commits from "Search the files of a host from Files on the host" to "Open the first clicked place of a host and refresh old results" |
| Models | Claude Opus 5.6 wrote them. Codex (`gpt-6.3-astra`) read them twice, 12 and then 6 findings. A last small round was read by the agent that merged it. |
| Outcome | Repaired, except that rule files above the open folder and the global rules of Git do not count. The guide says so. |

### 2027-01-01 · Pictures of a terminal from their menu

| | |
|---|---|
| Change | The commits from "Use a picture of the terminal from its context menu" to "Save terminal pictures on drives without exclusive renames" |
| Models | Claude Opus 5.6 wrote them. Codex (`gpt-6.3-astra`) read them twice, 7 and then 5 findings. |
| Outcome | The first round changed which picture is used when a program replaces it, and keeps edited files out of the cleanup. Of the second, two were repaired. |
| Known and left | macOS 15 and later can refuse to replace a picture that has one dot in its name. On X11, a picture of more than 16 MB says that it was copied, but other programs cannot paste it. |

### 2027-01-01 · Benchmarks, tests, packages and website

| | |
|---|---|
| Change | The benchmark scripts with their published numbers, the newer tests, the packaging workflows and the website |
| Models | Codex (`gpt-6.3-astra`) read them. Claude Opus 5.6 wrote the repairs, and Codex read those of the benchmarks, packages and website again. |
| Findings | Most were about checks that could pass without testing what they name, and about published numbers that claimed more than was measured. |
| Outcome | Repaired. The numbers that could not be confirmed were measured again or taken out. The search of 105 GiB of conversations was run again with checks of every match. It showed that closing the search window did not stop the index, which is repaired. |

### 2027-01-01 · Editing and saving a text on an SSH host

| | |
|---|---|
| Change | The commits from "Share how a saved file replaces the old one" to "Wait for an unknown save before its text is discarded", and the merge with Git on the host after them |
| Models | Claude Opus 5.6 wrote them. Codex (`gpt-6.3-astra`) read them twice, 9 and then 5 findings. The agent that merged the last two repairs read those. |
| Outcome | All were repaired. A file that changed on the host is never replaced, a save with an unknown end is never repeated, and its text stays until that save can no longer arrive. |
| Run on Linux | 43 tests of the helper, 39 of the view, and the window tests over a real SSH server |
| Known and left | No system call compares and replaces a file at once, so another program can still write in that moment, as with Editor. After a save with an unknown end, someone who gives up the text, opens another file and comes back can see the old text while the save may still arrive. |
| Not tried | Hosts with macOS, real drives without file locks |

### 2027-01-01 · Pictures and sent files in Chat

| | |
|---|---|
| Change | The commits from "Show pictures, sent files and review findings in Chat" to "Describe saving a pasted picture" |
| Models | Claude Opus 5.6 wrote them. Codex (`gpt-6.3-astra`) read the first version, 8 findings. The agent that merged the repairs read those that save and open files. |
| Outcome | Seven were repaired. The most serious one: a pasted picture that was edited and saved went away when GladTerm quit. Save now asks for a place. |
| Run on Linux | All 1,533 unit tests of the desktop, and the window tests for pictures and bubbles in Chat. Saving such a picture from the hex editor and the refusal on the command line were not tried. |
| Known and left | If a program rewrites a conversation file and another picture takes exactly the same place, Chat shows that one. |

### 2027-01-01 · Questions, drafts and answers in Chat

| | |
|---|---|
| Change | The commits from "Keep the keyboard when a question changes its page" to "Keep the warning about an unconfirmed message when F6 opens Terminal" |
| Models | Claude Opus 5.6 wrote them. Codex (`gpt-6.3-astra`) read them twice, 6 findings each time. The agent that merged the last repairs read those. |
| Outcome | New questions take no keys for half a second, wherever Chat shows them. The text of an answer or a message stays until it is confirmed. |
| Run on Linux | 274 unit tests for Chat, and the window tests for forms, Codex and OpenCode. `chat_forms.py` failed once in 3 runs on a very busy computer, where two keys were ignored too long. The cause is not proven. |
| Known and left | Two dialogs without a form that follow each other at once count as one. |

### 2027-01-01 · Git on an SSH host

| | |
|---|---|
| Change | The commits from "Share the protected Git commands with the command line" to "Name the version of Git that a host needs" |
| Models | Claude Opus 5.6 wrote them. Codex (`gpt-6.3-astra`) read them twice, 7 and then 6 findings. |
| Outcome | The first seven were repaired before the merge. Five of the second six are repaired after it. |
| Known and left | F5 in Changes or History also prepares the hidden list of files again, which takes a moment with very large open folders. |

### 2027-01-01 · Rare cases left from earlier reviews

| | |
|---|---|
| Change | The commits from "Keep remote tabs connected during a long paste over a slow line" to "Leave the secret of a closed view to the tab that takes control" |
| Models | Claude Opus 5.6 wrote them. Codex (`gpt-6.3-astra`) read them twice, 8 and then 3 findings. The agent that merged the last repair read it. |
| Outcome | Repaired except for two. The limit for a paste over a slow line went back to the old one, because a longer wait could have let an old Return through late. |
| Known and left | A very long paste over a slow line can still disconnect a remote tab. Edits of a checkout that was deleted are not found through a link that still points to it. **Ctrl+Shift+Up** can stop one row above a prompt that follows a full row. More than 64 calls to a network folder that does not answer delay terminals. |

### 2027-01-01 · Build downloads after a dropped connection

| | |
|---|---|
| Change | The commit "Retry build downloads after a dropped connection", six build and packaging scripts. |
| Models | Claude Opus 5.6 wrote it. Codex (`gpt-6.3-astra`) read it. |
| Findings | None. |
| Run on Linux | A local server that drops its first answer: curl failed before and completes the file after. The builds themselves were not run again on this computer. |

### 2027-01-01 · Last repairs of beta.1

| | |
|---|---|
| Change | `809acd8c` erases whole characters in programs that read lines. `49708511` and `61b4dfd8` start programs with default signals. `3ece8e37`, `d0bf740c` and `6b62ceb4` ignore clicks and drops on panes and views that are gone. `ef79f6ac` sends a message to Codex that ends with a skill or a name. `a679c965` stops the website installer where no release can start. |
| Models | Claude Opus 5.6 wrote them. Codex (`gpt-6.3-astra`) read each area after the first version. |
| Findings | P1: a click on an old header of a dock could end the window, and a hangup could reach a new program before it had its own session. Both were repaired. The others were P2. |
| Second check | Codex read the last repair of each area, too. It found one older gap: Codex can take a slash command of more than 1,000 characters as plain text. |
| Run on GitHub | The checks for Linux, Windows (x64 and ARM64) and macOS (Apple silicon and Intel), and the packages, pass on `157bf5c0` or on `ef79f6ac`, which differs in one comment of a test. |
| Known | The installer check stopped at a style rule of ShellCheck until `f95b1d76`, so it ran only on that commit. |

### 2027-01-01 · Clicks in the frame after a pane changed

| | |
|---|---|
| Change | The commit "Drop a click on the picture of a pane that is gone". After a split, a click before the next frame gave the keyboard to a pane that was not selected, and all keys were lost until the next click. |
| Models | Claude Opus 5.6 found it through a test that failed now and then, and wrote the repair. Codex (`gpt-6.3-astra`) read two versions. |
| Findings | The first version, a rule in each pane, missed Chat and panes that move to another window. One rule for the whole window replaced it. In the second, Codex found a possible crash of a Files dock that has just left its window, which was repaired and not read again. |
| Run on Linux | On one processor, `end_tab.py` failed 6 times in 25 runs before. After it, 42 runs pass, 28 of them on one processor. 30 groups of window tests and the unit tests of the desktop pass. The 30 groups and the unit tests ran again with the repair of the Files dock. GitHub's checks for Linux, Windows and macOS pass on that version. |
| Known | For one frame, a click can still reach old content of Chat below a new row of tabs, a new footer or a dialog that is not drawn yet. |

### 2027-01-01 · Bookmarks

| | |
|---|---|
| Change | `21c23be9` adds bookmarks for folders and files. |
| Models | Claude Opus 5.6 wrote it. Codex (`gpt-6.3-astra`) read it. |
| Findings | Eleven, from reading only. The most serious: Enter after a right-click on a bookmark could clear the history. |
| Outcome | `7086404f` repairs all eleven. |
| Read only by the coordinating Claude | `7086404f` |
| Not checked | The list by hand on macOS and Windows |

### 2027-01-01 · Files on an SSH host

| | |
|---|---|
| Change | `9efcc26c` to `7dfeed04` show the files of an SSH host in a read-only view. `371ad66c` to `9f87f14b` add whole texts up to 4 MiB and pictures up to 8 MiB. |
| Models | Claude Opus 5.6 wrote them. Codex (`gpt-6.3-astra`) read the view twice. Another instance of Claude Opus 5.6 read the third round of the view, the whole texts and the pictures. |
| Findings | From reading only. The first round had 11 P1: a replaced folder could be shown in place of the opened one, a helper could outlive a crashed service, and starting one could hold up all terminals, among others. The second round left three. The last reading found nothing serious. |
| Outcome | Repaired, except that returning to a view reads the file again. |
| Later check | Codex read `5d078a15` and `94cd433a`, which answer the last reading, and found four points about the chosen encoding, long paths and slow transfers. `df1f0ce0` to `008bbca7` repair them. Codex read those too and found two small faults. |
| Read only by the coordinating Claude | `9615b942`, which repairs these two |
| Known | A transfer that takes longer than ten minutes says that the folder does not respond. |
| Not checked | Typing over a real slow SSH line, and the view by hand on macOS and Windows |

### 2027-01-01 · Input and drafts on phones

| | |
|---|---|
| Change | `fbc85758` to `bb8b5803` send keys as the desktop does, name every input without an answer as uncertain and let **Back** always leave. `a91baa88` keeps drafts after a lost connection. `904cd5a8` to `eb062054` keep the warning about waiting input. |
| Models | Claude Opus 5.6 wrote them. Codex (`gpt-6.3-astra`) read the apps twice, before and after the first repairs. Another instance of Claude Opus 5.6 read the commits up to `904cd5a8`. |
| Findings | From reading only. P0: a press that began on one prompt could answer the next one, and text typed during **Release** was lost. The last reading found nothing serious. |
| Outcome | Repaired |
| Later check | Codex read `b59549f1` and `eb062054`, which answer the last reading, and found nothing serious. An iPhone can give the wrong reason if a session ends while the user leaves it. |
| Not checked | Real phones, and Android before version 13 |

### 2026-12-31 · Light theme, small pictures and full-screen programs

| | |
|---|---|
| Change | `0832a5a5` to `569b4108` repair colors, copy buttons, small pictures and the keys of Settings. `82f1d385` and `d689dab9` settle rarer points of earlier reviews. |
| Models | Claude Opus 5.6 wrote them. Another instance and then Codex (`gpt-6.3-astra`) read them. |
| Findings | Seven in the colors and keys, two of them serious. Repaired once; the repairs were not read again by another model. |
| Taken back | `13560778` kept marks behind a full-screen program when the width changed. Three reviews found a mark on a wrong row, so `e90aa344` restores the former behavior. |

### 2027-01-01 · Chat layout, its page in Settings, forms and Reopen

| | |
|---|---|
| Change | `ffc9c12e` puts messages on two sides and shows their buttons on hover. `0664f17c` adds the Chat mode page and **Disable Chat mode**. `34dbc7ca`, `0962ca90` and `4f199ec1` tie each answer of a form to its conversation, dialog and frame. `28b02e71` and the commits up to `9dd5fe9a` reopen closed panes and views. |
| Models | Claude Opus 5.6 wrote them. Codex (`gpt-6.3-astra`) read the layout, the page and Reopen twice each, and the forms three times. |
| Findings | P1, all in code that no release contains: disabling Chat could drop a message without a report or leave Chat open, a plugin could reopen without the permission Input, an agent could start although the setting forbids it, and a form could keep its answer after the conversation had changed. The others were P2. |
| Outcome | Repaired, except for the points under Known. The first two repairs of the forms only added checks. The third gives the form its own send, and closing the form takes back a key that was not written. |
| Second check | Codex read the last round of each part later: `d78e73c7` to `5c638c79`, `4f199ec1`, and `fedd2574` to `9dd5fe9a`. Five points were repaired in `358d8715` to `bcbe61b6`, which Codex read too. |
| Run on Linux | Clippy and the unit tests of the desktop and the service. Of 49 groups of window tests, 38 passed at first. Six looked for an old place or were too fast and pass after their repair, three needed a longer wait or a new place to click, and two need programs that this computer lacks. |
| Known | If a program draws a question again every 20 to 40 ms while its session file is slow to read, Chat gives up without writing a key and says so. A message that a hook refuses after **F6** is not kept. Reopen puts a pane beside another neighbor if the former one is gone. A tab of Sessions that opens again beside a list of another host shows a button for its own. A question whose tab name was cut and that is then replaced by one with the same start, text and choices keeps the selection. |
| Not checked | A real touchscreen, and the forms and Reopen by hand on macOS and Windows |

### 2026-12-31 · Repairs after a second reading

| | |
|---|---|
| Code read | The repairs of the beta in Chat, terminals, files, the shell, packages, Windows, the website, the guides and the interface texts, up to `3fddade2` and `7da31811` |
| Models | Claude Opus 5.6 wrote them and Claude Sonnet 5.6 the translations. Codex (`gpt-6.3-astra`) read the areas, and then the repairs of most of them. |
| Outcome | The findings were repaired or are listed below. After two repairs without success in one place, the change was taken back or designed anew. |
| Found by reading | A Hebrew letter with many marks could end the desktop when its line wrapped (`3b5f81fa`). This came from the repair of wrapped right-to-left text. |
| Known | The caret, the selection and the order of rows in wrapped right-to-left text are not right yet. The Size column cuts the number of items in some languages. |
| Not read by another model | The translations of the last days, and small repairs of tests |

### 2026-12-31 · Five plugins and one from the guide

| | |
|---|---|
| Change | `4466b33a` shows the mark of an agent without a logo in a light Chat. `f35c5e7e` gives a long list of plugins the free room and a scroll bar. `4072bf18` completes the guide for authors. `c7640af0` and `0d92d473` repair a benchmark and a test. |
| Models | Claude Opus 5.6 wrote them. Another instance of Claude Opus 5.6 read them and found no problem. |
| Checked | Five plugins and one written from the guide went through installation, use, restart, update and removal in a real window, one at a time and all together. Both new checks fail with the build before. |
| Known | A press of a screen reader on a plugin switch that is scrolled out of view did nothing. The cause is not known. |

### 2026-12-31 · A click on the notification of a question

| | |
|---|---|
| Change | `16fb70f4`. A click on the notification of a permission question or of Restart service did nothing. It now shows the window that asks and answers nothing. An activation token counts only while its own click is handled. |
| Models | Claude Opus 5.6 wrote it. Codex (`gpt-6.3-astra`, medium) read it together with `b5c42718`. |
| Result | No fault in the program. The test would have passed if the click denied the question, so it now also checks that nothing is answered. |
| Checked | A virtual pointer clicked all three kinds of notifications in a headless GNOME Shell. The window that asks came forward, also from minimized and with two windows. |
| Not checked | A real click on KDE, macOS and Windows. |

### 2026-12-31 · A click on a desktop notification

| | |
|---|---|
| Change | `b5c42718`. On Wayland a click selected the right tab, but the window stayed behind other programs. GladTerm now uses the activation token that the desktop sends with the click. |
| Models | Claude Opus 5.6 wrote it. Another Claude Opus 5.6 read it with all paths from the click to the window and found no problem. |
| Checked | A virtual pointer clicked the notification in a headless GNOME Shell 50.1. The previous build stayed behind. The new one came to the front, also when it was minimized. Unit tests, clippy and `cli_notification` passed. |
| Not checked | KDE and other Wayland desktops. |

### 2026-12-31 · Do the new tests prove their repairs

| | |
|---|---|
| Method | 34 steps of new window and service tests ran with the released programs of 1.0.0-alpha.1 (`ba49acc2`) and with the current ones. A test of a repair has to fail with the old programs. |
| Models | Claude Opus 5.6. The agent had written none of these tests. Its own repairs were reviewed by another. |
| Result | 28 steps proved their repair, 3 failed with the old programs for another reason, 2 missed what they were about, and 1 had nothing to compare with. |
| Outcome | The six weak tests were corrected. That Settings stay usable while another program holds the lock is only shown for the current programs, because no older build has that lock. `chat_recovery` was unstable by a mistake of the test and passed five times since. |
| Known | `resume_agents` can fail if the stand-in for Claude Code outlives its service for a moment. GladTerm then rightly refuses to open the same conversation twice. |
| Not compared | `chat_sessions`, `screen_reader`, `orca_speech`, `plugin_packages`, `pair_draft`, `reset_all` and `work_day`, and the tests of macOS and Windows. |

### 2026-12-31 · Bubbles in Chat

| | |
|---|---|
| Code read | The changes after `4d744722` up to `b9cd3fc1`, without the translations |
| Models | Claude Opus 5.6 wrote them. Another agent of the same model reviewed them. Claude Sonnet 5.6 translated the two texts of the setting. |
| Not reviewed | The translations |
| Findings | Two, both from reading: a bubble with Chinese beside a link was measured too narrow, so its text wrapped, and a keyboard test of Settings missed the new switch. While these were repaired, a message with several lines turned out to be measured as one long line. |
| Outcome | All three were fixed. The same reviewer read the repairs up to `37ed8c5a`, among them the lock of a plugin update that could stay for a moment after its end. One test passed without the repair that it was for, and was corrected. |
| Run on Linux | Clippy, 1,440 unit tests and 80 groups of window and service tests around Chat and Settings. 71 passed at first. Four others looked for the old places in Chat or Settings and pass after their repair. Four passed when they ran again on a less busy computer. One needs a computer without a repository in `/tmp`. |
| Run on GitHub | Linux and Windows passed on the last commit of the program. On macOS the checks of the service and the desktop passed too. |

### 2026-12-31 · First build and window tests of the merged changes

| | |
|---|---|
| Code read | The changes after `f848319f` up to `7ca408b4`, with the callers of each |
| Models | Claude Opus 5.6 wrote them. Another agent of the same model reviewed them. |
| Not reviewed | The later test repair. `2f9ee723` follows a suggestion of that review and was read by another agent, without a finding. |
| Found by running | Five errors of the compiler, and three defects that reading had missed: a session file with a space in its path asked for a click before an agent continued, of two equal commands allowed at once the second was refused, and Alt+A right after the search opened unchecked the only known session. All were fixed. |
| Findings | None. The reviewer suggested to allow a space only in the path of `--session`, which `2f9ee723` does. |
| Run on Linux | Clippy and 1,440 unit tests of the desktop at `2f9ee723`. Of 204 groups of window and service tests, 171 passed at first. Most of the others were mistakes in tests that had never run, or a busy computer. After repairs they passed by themselves, but the whole list did not run again on the last commit. |
| Measured once each | 120 KB pasted over SSH at 60 KB/s arrived in 1.8 seconds with compression. Without it, they took 8 seconds and the host was lost. |
| Not run | Four groups need programs that this computer lacks. macOS and Windows follow on GitHub. `scroll_select` misses the last scroll on a busy computer, because the test stops the picture too early. |

### 2026-12-31 · Whole paths before the beta

| | |
|---|---|
| Code read | The merged changes after `ba49acc2` with the older code on each path, up to `92660fa5` |
| Models | Claude Opus 5.6 at medium effort. Each reader followed one question through all layers, such as lost work, a day of Git work, a remote session, the keyboard or an upgrade. Others wrote the fixes, and agents that had not written them reviewed each one. |
| Findings | 3 P0 and about 80 P1, most of them also in 1.0.0-alpha.1. All came from reading. The P0 could lose typed text: with AltGr on Windows, when Windows signs out, and when Settings closed with an edited agent or JSON file. Some P1 are wrong statements in the guides. |
| Outcome | Nearly all were fixed. Two fixes were dropped. One for network folders repeated a check in 32 files, and a growing pool of background threads replaced it. One for the edges of small pictures would have left seams between tiles in a terminal. |
| Merged whole | New readers looked for contradictions between about 30 branches, one each for windows, the service, files, Chat, the platforms and themes. They found three compile errors, one defect on a platform and five in theme imports. All were fixed. |
| Codex | Codex with `gpt-6.3-astra` then read the merged whole in four parts: permissions and hosts, files and Git, Chat, and lost work. It reported 54 findings. Those about lost work, a message in the wrong conversation, permissions and changes of this day were fixed in nine branches by Claude Opus 5.6, and agents that had not written them reviewed each branch. Codex left out ways around the permission rules, so no review by Codex covers them. |
| Known and left | Five of the 13 rarer findings of Codex stay, because a fix would cost more than they do: (1) After a very large result of one tool, Chat shows the tools beside it as finished, too, until their own results arrive. Keeping them open would show the tool with the large result as running until the end of the turn. (2) A change of settings from outside loads a newly chosen icon set on the window thread, and all themes and icon sets while Settings is open. Reading them earlier could bring back themes from before a save. (3) A closed pool of threads leaves its watcher behind. The window has one pool and closes it only when it quits. (4) Settings copies all preferences to draw a switch. That copy is small, and a second list of all switches could differ from the first. (5) A jump to a prompt that starts in the middle of a row can land one or more rows too high after the window got narrower. Prompts normally start a row, and a fix has to store and move a column for each mark. The edge of a small picture can fade or take the color of a picture beside it. |
| Fixed later | Eight of the 13: saving a file on Windows and saving a host no longer write over a change by another program, a press on a host counts only for the address that was shown, an expired pairing code goes away after sleep, a Markdown document does not wait for its pictures and notices every replaced one, signing out does not wait for the background pool, and Linux starts at most 64 background threads. |
| Not tried | At the time of this entry most of it was not built or run. |

### 2026-12-31 · Plugins that replace parts of the window

| | |
|---|---|
| Code read | The changes after `ba49acc2` up to `4c8f3edb`: replaced parts, saved state, time, folder and branch for plugins, and drafts by a press |
| Models | Claude Opus 5.6 wrote the code. Agents that had not written it reviewed it several times, at the end together with the plugin code from before. |
| Not reviewed | The command in tooltips with visible blanks and the last test of a long draft. The merge with the other changes of this day was reviewed after this entry. |
| Findings | The last full reading found three P1. A draft without a question could be longer than the message box shows. A plugin with a damaged copy could be neither updated nor removed. A plugin that was on had no switch once its folder was gone. All came from reading. |
| Outcome | All three were fixed. The reviewer read the fixes and asked for three corrections of the first one: the size of the pane and the font count, the room lost by wrapping counts, and an allowed draft may arrive while the keyboard is in the message box. |
| Not tried | At the time of this entry nothing was built or run. |

### 2026-12-31 · The whole code before 1.0.0

| | |
|---|---|
| Code read | `ba49acc2`, then the changes after it up to the commit before this entry |
| Models | Claude Opus 5.6 at medium effort: ten readers, one for each area and one for the Ghostty engine. Other agents of the same model wrote the changes. Every change was reviewed by one that had not written it. |
| Read in full | Service, command line, adapters, tabs, views, Editor, Files, Git, Chat, platform code, the user guide, and the source of the Android and iPhone apps |
| Not reviewed | Upstream GPUI and Ghostty code, lock files, generated bindings, icons and launcher images |
| Findings of the first reading | No P0. Nine small P1 on the desktop and nine in the phone apps, all from reading. Among them: Up and Down in Editor forgot the column after a short line, the window kept pictures of a terminal after it reconnected, and the Android keyboard closed at every Send. Wrong statements in the guide were corrected too. |
| Trust boundaries | Two reviewers read them as attackers, first the program and then the fixes. The rules now in force are in the [guide for the outside review](security-review.md). A fix that could not hold was dropped instead of extended. |
| Fresh look | About 750 lines without a use were removed. Four first attempts, for following files, the Markdown preview, screen readers and Chat, had defects and were planned again as a whole instead of patched. |
| Translations | About 500 interface texts in the 41 catalogs were corrected. Three other readers compared them with the old ones. Five had become worse and were changed again. Nobody who speaks these languages has checked them. |
| Known and left | Compressed Codex conversations that cannot be unpacked are tried again by every search. A phone terminal that is not full can move while someone reads higher up. After going back to 1.0.0-alpha.1 while a newer window is open, **Restart service** in that window needs a second try. After a change of network, a remote tab that was closed instead of reconnected with F5 can only watch until the SSH server of the host drops the dead connection. A paste of 128 KiB still disconnects a remote tab if the upload is slower than about 0.3 Mbit/s. On Linux, calls to a network folder that does not answer can hold up to 64 background threads, and then terminals wait too. Threads added for that or for long work stay idle until the window is quit. A new width behind a full-screen program drops prompt marks and Kitty and iTerm2 pictures. Showing the primary screen briefly during such a resize could keep them, with mode 47 in Ghostty and a saved alternate grid in Alacritty. A search of AI conversations does not follow links inside network folders. It uses a path with `..` there only as typed, so it can show no matches until you enter the real path. |
| Not tried | Assistive technology with a person, real phones, a shared Windows computer |

### 2026-12-31 · Clicks in the frame before a change

| | |
|---|---|
| Code read | `5b549f50`, `dffbe35c` and an attempt between them that was dropped |
| Models | Claude Opus 5.6 wrote the changes. Codex `gpt-6.3-astra` reviewed the first and the dropped attempt. It also read the final fixes and found one minor point: after a click just beside **Don’t save**, a second one on it within 0.4 seconds is ignored. That was left. |
| Reproduced | A click just after a terminal opened could hit the invisible panel that had waited for it. The keyboard was then lost until the next click, 11 times in 160 tries. After the fix it was 0 in 160. A double click on **Don’t save** also discarded the next document. |
| Known and left | GPUI sends a click to the last drawn frame. For a few milliseconds a click can still hit a tab, pane or menu that is gone or has moved. The reviews listed ten such places from reading. Fixing each would spread checks everywhere. A later look at GPUI found no small general repair: only GPUI can see whether a window has changed and what lies under the pointer, and drawing first would send the click to whatever has just moved there. Only cases that leave a wrong state are repaired. |

### 2026-12-30 · All areas before the beta

| | |
|---|---|
| Code read | The changes after `8673d0f7` |
| Models | Claude Opus 5.6 and Codex `gpt-6.3-astra` wrote the changes. A model that had not written a part reviewed it. Four Codex reviewers then read the merged whole, split into Chat, windows, files and service. |
| Findings in the merged whole | 54: 10 in Chat, 13 in windows, 13 in files and 18 in the service. |
| Outcome | Most were fixed. Rejected findings have a reason in the commits or below. |
| Sending and Chat | A message, its retries and its reply belong to one program and conversation. Otherwise the result is unknown. The writer or F6 claims a message once. Codex messages can wait during a turn. Chat offers a plan only when all of it shows. |
| Windows and sessions | Commands keep the pane, closed tab and host chosen before a permission question. Unsaved Settings stop a logout and the close of the last window. Slow file work of tabs no longer blocks the window. |
| Files and Editor | Late results no longer replace newer choices. A checksum counts only for the version of the file it was read from. Only opening or naming a file records it in the file history. |
| Service and commands | A signal goes to the program that was checked. A switch of engine keeps the output already read. A refused paste no longer stops typing, and keys typed before the refusal never reach the program. Settings, imports and checksum lists no longer overwrite what somebody else changed meanwhile. |
| Search and screen readers | One ordered writer keeps remembered searches. A line with 400,000 matches draws in 17 ms instead of 580 ms. Finished replies of Codex and ACP agents are announced. |
| Damaged input | Random output with resizes between any two bytes ran through both engines with 600 seeds. It found letters lost over pictures that cut wide characters. Damaged input for 14 desktop readers found two defects. All were fixed. |
| Other systems | ConPTY repaints fully on builds 20348 and 26200, which overwrote rows from history. This is fixed for both engines. A service started over SSH on macOS cannot read the login keychain. GladTerm now says so. |
| Package channels | WinGet, Scoop, AUR, Snap, apt and dnf install on GitHub's runners. The snap keeps sessions through an update. apt and dnf refuse changed metadata. |
| Last look | Three Codex reviewers read only the last fixes and reported 41 more findings. Two are the same. 18 were fixed with small changes, among them a crash after the target of a split was closed, a paste checked before pending output, and cleanup that could remove files of others. Another branch had already solved two. |
| Known and left | The other findings need a coincidence of milliseconds, a stalled disk or a service replaced at the same moment. Examples are Stop at the instant a queued turn starts, and an agent restarted while a permission question about its pane is open. They were left to keep the code simple. |
| Fresh look | Four agents compared the areas that had changed most often with `8673d0f7` and asked whether to keep, simplify or rewrite them. Sending, command targets and restoring kept their design and became simpler. The store of the search window was rewritten around one value with the user's changes. The Rust code became about 250 lines shorter, tests included. |
| Check of the fresh look | Two Codex reviewers looked only for changed behavior and reported nine points. Three were fixed: an older layout could replace a newer one, closing started a thread for every terminal, and plugin tooltips could cover a question that only Chat knew. The others are a shared queue for two small files, the order of two errors, a rare folder lookup and copies that take microseconds. |
| Last tasks | Eight agents then tried what was still open: real SSH hosts, release packages and upgrades, project navigation, comparison with real agents, long use, plugins at work, emoji, and Chat used by hand. Codex or a model that had not written the change reviewed each one. Real defects were found and fixed in five: Chat gave up an answer when the program drew its dialog again at that moment, locked Send in a hidden tab or brought back a delivered message, Files forgot its folder, `gladterm close` failed with a service of dev.8, removing a plugin could stop halfway on Windows, and keycap emoji covered the text beside them. Most review findings concerned tests that could pass although something was broken. Those tests are stricter now. |
| Left in the last tasks | A delivered message can return as a draft if its tab moves to another window within the same moment. A queued Codex message can carry the wrong author after an edit in Terminal. A keycap whose key and frame have different styles is drawn as two characters. A tab that a command closes while another command closes the window can come back. A dialog that replaces an equal one within a tenth of a second can get the answer to the first. |
| Rejected | Checking whole transcripts on every search and most speed changes were not worth their cost. |
| Not tried | All assistive technology with a person. |

### 2026-12-30 · Two crashes of the window

| | |
|---|---|
| Code read | `b0d53cb3` and the commit with this entry |
| Models | Claude Opus 5.6 wrote the code. Claude Sonnet 5.6 reviewed it. |
| Findings | None in the code. One check in the new test could pass without the window having saved. |
| Outcome | The test was fixed. It failed with the same message as the reported crash before the fix and passes after it. |

### 2026-12-30 · Plugins in folders

| | |
|---|---|
| Code read | The changes after `00b9f788` |
| Models | Claude Opus 5.6 wrote the code. Codex `gpt-6.3-astra` at medium effort reviewed behavior and performance. Another Claude Opus 5.6 read the packages, tree and worker files with a view to file access and approvals. |
| Not reviewed | Codex left out the sandbox, file access and imitation of approvals. Only Claude read those parts. The fixes were not read by a second reviewer. |
| Findings | 2 P1, 6 P2 and 2 P3. Among them: a scrolled-away picture went on moving, the dock could report the end of a turn for another agent, a reloaded plugin kept a place it had given up, closed windows kept their trees, and icons were unlimited work for the window. |
| Outcome | Eight were fixed. A click in another pane still selects that pane, which the guide now says. Plugins are not turned off after a crash, because a crash cannot be told from a logout. `--no-plugins` starts without them. A window test shows that a hostile plugin in every place leaves an approval visible and unanswered. Not tried on macOS or Windows. |

### 2026-12-30 · Own commands in Chat and request text in notifications

| | |
|---|---|
| Code read | The changes after `959e9a64` |
| Models | Codex `gpt-6.3-astra` at medium effort wrote the first version. Claude Opus 5.6 read it, rewrote the search for skills and the source of the request text, and Codex reviewed the result. |
| Findings | 1 P1, 3 P2 and 2 P3 in the last review. The mask missed passwords after `-u` and `-a`. Enter could replace a complete built-in command with a longer custom one. With several open requests the text could belong to an older one, and a request for several files named only the first. A quoted `user-invocable` with a comment was ignored. |
| Outcome | All were fixed with tests. The fixes were not read by a second reviewer. Tried with Claude Code 2.1.358 in a window before these last fixes. Codex skills and remote hosts have only unit tests. |

### 2026-12-28 · Waiting screens, read errors and keys in Chat

| | |
|---|---|
| Commits | `c814526e`, `7768ff97`, `95c9dc46` |
| Models | Codex wrote the code and Claude Opus 5.6 read it. Claude Sonnet 5.6 translated. |
| Read in full | Names of waiting screens, retries of Claude Code files, repeated alerts of a subagent and the keyboard access to changes. |
| Not reviewed | The two corrections by Claude and the translations, by a second model. |
| Findings | A retry notice for a pause too short to matter. Advice to answer in Terminal where Chat itself can answer. |
| Outcome | Fixed. Real Claude Code with a local model confirmed the retries and the keys in a window. Unit tests alone cover the names of screens and the alerts. |

### 2026-12-28 · Tasks, new messages and edits in Chat

| | |
|---|---|
| Commits | `1e27ec36`, `42d066e2`, `98ff6445`, `db8261cd`, `d5683bd4`, `b63e2310`, `10a88943`, `9da85e3d` |
| Models | Codex wrote the features and Claude Opus 5.6 read them. Another Claude Opus 5.6 wrote `42d066e2`. Claude Sonnet 5.6 translated. |
| Read in full | The task list, the line above new messages, the jumps between own messages, the changes of an edit, the search for a transcript and the long texts. |
| Not reviewed | The corrections by Claude, by a second model. The translations, by a second model. |
| Findings | A list with a wrong count when its start was not read. Old messages marked as new in a tab left before its first load. A warning in new and remote conversations that work. No text for a new file. A jump to the end after a long change was opened. |
| Outcome | Fixed. Real Claude Code with a local model confirmed the features in a window, except the search in other project folders and the notice of a second tab. |

### 2026-12-28 · Small fixes and file names in permission forms

| | |
|---|---|
| Commits | `01cc37cc`, `fa5f19b4`, `bc0f4cfd`, `f7724066`, `41ac0db6`, `a19805ed`, `22124138`, `f468906b`, `fa6ddf06` |
| Models | Codex wrote `fa5f19b4`, `bc0f4cfd` and `f468906b`, and later `fa6ddf06`. Claude Opus 5.6 read them. Codex read the parts by Claude in three rounds. Claude Sonnet 5.6 read `01cc37cc`. |
| Read in full | Hints of open fields after a language change, rule files of linked worktrees, one hover style per button, which file a permission form names, and moving left past a joined emoji. |
| Not reviewed | `41ac0db6`, a change in one test, and `22124138`, which closes the last finding, by a second model. |
| Findings | Five in the forms, all reported as high and all from reading the code: calls without a working folder (two), a path with `./`, and characters nobody can see (two). They need an edit whose middle is left out, or such a character. |
| Outcome | Fixed. In doubt the original prompt stays. Debug builds no longer stop in Settings and dialogs, which three window tests confirm. New random tests found the crash at the emoji. |

### 2026-12-28 · Two texts on the home page

| | |
|---|---|
| Commits | `78ba820f` |
| Models | Claude Opus 5.6 wrote the texts and translations. Claude Sonnet 5.6 read them. |
| Read in full | The checksum text and the download hint in English and five languages. |
| Not reviewed | Traditional Chinese, which OpenCC generates. |
| Findings | None. |
| Outcome | Published unchanged. |

### 2026-12-27 · Chat approvals, status line and checksums after alpha.1

| | |
|---|---|
| Commits | `6c8eb345`, `67e5ed41`, `98657958`, `745beff9`, `c34ff77d`, `9e0acab1`, `c946d905`, `9436fcb5`, `90d9aa10` |
| Models | Codex wrote the first five and Claude Opus 5.6 read them. Codex then read the parts that Claude had added or changed, in two rounds. |
| Read in full | Changes in several places as a form, selecting text in the status line, the removal of the draft history, limits for ignore rules, and Reset of the checksums. |
| Not reviewed | `90d9aa10` after the second round, by a second model. Selecting text while the status line changes was only covered by unit tests. |
| Findings | First round: 2 P1, a form could name a file of the same name in another folder, and an agent could replace a draft in use. Second round: 1 P1 and 1 P2 about paths with `..` and relative paths. All from reading the code. |
| Outcome | Fixed in `9436fcb5` and `90d9aa10`. Left as designed: an agent that may write drafts can fill an empty message box that has the cursor. |

### 2026-12-27 · Editor in the left dock

| | |
|---|---|
| Commits | `382b10d7`, `77e4971e` |
| Model | Claude Opus 5.6, independent of the author, in two rounds |
| Read in full | The placement and width rules of the docks, the saved layout, the changed tests, the guide and the command help. |
| Not reviewed | The app was not built or run. Its tests ran separately. |
| Findings | 2 P2 and 4 P3 from reading the code: the dock kept a wrong width after an Editor was dropped beside Files or came from an older layout, and closing one of two Editors squeezed the other. Second round: 4 P3. |
| Outcome | The first round fixed in `77e4971e`, 2 P3 of the second in the commit that adds this entry. 2 P3 left: after a drop in half, the next Editor opens as narrow as that one, and a lone Editor from an older layout leaves its width behind. |
| Later | Claude Sonnet 5.6 read `0c9172ce`, hints of Sessions that do not fit, and all catalogs. No findings |
| Later | Claude Opus 5.6 read `e2634017`, a left dock of 220 pixels also with Sessions, and `a531cff0`, a link in the footer of the website. 3 P3: weaker checks in two tests and a wide reset with Git in front. Fixed in the commit that adds this line |

### 2026-12-27 · Permission requests of subagents

| | |
|---|---|
| Commits | `1f14a688`, `20733cf1`, `f83e0ffb`, `e4a9cb00`, `06ff92de` |
| Models | Claude Opus 5.6 in three rounds and Codex in the first. Neither had written the code. |
| Read in full | How Chat matches a request on the screen with the records of Claude Code and Antigravity, and every check before a key is sent. |
| Not reviewed | Real screens of Claude Code between 51 and 69 columns, and its older versions. |
| Findings | First round: 2 P2 and 3 P3 by Claude, 9 by Codex. Second round: 2 P2 and 2 P3, mostly forms that gave way to the original prompt without need. Third round: 1 P3 in a comment. |
| Outcome | Fixed, except 3 points of Codex that captures of real runs did not support or where the original prompt is the safe answer. The author ran the first version with real programs, the later ones with recorded screens. |

### 2026-12-27 · Records of Claude Code in Chat

| | |
|---|---|
| Commits | `5ae6b0a3`, `51cb4850`, `ee2c01c0`, `92ba9b7e` |
| Model | Claude Opus 5.6, independent of the author, in two rounds |
| Read in full | Pasted text, queued messages, the session file, typing after a click in the messages, and their tests. |
| Not reviewed | Input methods in a real window, SSH sessions, macOS and Windows. |
| Findings | First round: 1 P1, a session file with unknown fields blocked sending for good, 2 P2 and 4 P3. Second round: 2 P2 and 2 P3. All from reading the code. |
| Outcome | The P1 and P2 fixed in `92ba9b7e` and `2e4da283`. 2 P3 left: a failed read can miss a plan or a withdrawn message, and a long batch of tools can cancel a click. Neither sends anything. |

### 2026-12-27 · Buttons of messages by keyboard, Quote and ignored files

| | |
|---|---|
| Commits | `bbc44493`, `12a4ddef`, `91d8283b` and their fixes up to `c1d2cae9` |
| Model | Claude Opus 5.6, two reviewers who had not written the code |
| Read in full | Keyboard use of the messages in Chat, the Quote button, the switch for ignored files in Files with its Git and rule file handling. |
| Not reviewed | The translations. |
| Findings | Chat: 3 P2 and 4 P3, then 1 P2 and 4 P3. Files: 2 P1, tracked files hidden when Git failed and rule files read without a limit, 3 P2 and 6 P3, then 1 P1, a reopened folder that stayed empty, 3 P2 and 5 P3, then 1 P2. |
| Outcome | All P1 and P2 fixed. In Files 2 P3 are left: one rare case shows a file too early, and names in decomposed Unicode on macOS. |

### 2026-12-26 · Commands for agent views, drafts and whole-tab splits

| | |
|---|---|
| Commits | `21398ae6..2f39d3a4` |
| Model | Opus 5.6, independent of the author |
| Read in full | `agent view`, `agent draft`, `pane split --whole-tab`, `editor insert`, the help and Reset in the checksum window, and the license texts in folders. |
| Not reviewed | The translations. The full window tests were not run. |
| Outcome | 1 P0 and 1 P2, both reproduced: a new draft could get the keyboard, so that the next Enter sent it, and a whole-tab split could squeeze the other panes. 2 P3 from reading the code. All fixed in the commit that adds this entry. |

### 2026-12-26 · Checksums of files

| | |
|---|---|
| Commits | `8cc2b37a`, `5f0ac9f1` |
| Model | Opus 5.6, independent of the author |
| Read in full | The checksum engine, lists, the window, menus, the dialog changes and the guide. |
| Not reviewed | The translations. |
| Outcome | 7 P2 and 5 P3 from reading the code. All fixed, except that rows of a list are no Tab stops. |
| Later | Claude Opus 5.6 read the fixes and the commands up to `b940b500`. 5 P2, such as lists that did not verify under every file name, and 3 P3. All fixed in the commit that adds this line |

### 2026-12-26 · Symbols in Chat and the demo on the home page

| | |
|---|---|
| Code read | In the app: `455f9444`, `6c10f370` and `93a8226b..999907df`. On the website: the documentation in several languages (`a7df0788`), and the demo and its cards from `4e8ed255` to `cf679aa7` |
| Models | Claude Opus 5.6, in three rounds, for all but `a7df0788`, which the coordinating model read. Neither had written what it read. The reviewer tried the demo in a browser and read the app without building it |
| Findings | App: 2 P2, window tests that still clicked the old places of Copy and Exit ACP. Website: 4 P2 and 8 P3 in the first round, such as a session squeezed to one pixel and a list of files that stopped working, then 1 P2 and 2 P3 |
| Outcome | The app's tests fixed in `dd3f7e15` and the commit that completes this entry. The website's fixed in `9175dab3` and `5a088285` |
| Later | Claude Sonnet 5.6 read the permission request and the status line of the demo (`cf679aa7..794fb313`) and tried all seven languages at three widths. 1 P3, a squeezed French title, fixed in `af74aa9e` together with a missing test of a translated request |
| Later | Claude Sonnet 5.6 also read `80fd3bb8`, `40352a64`, `40d99221` and `079d1baf`: checks on Windows and macOS and new click positions in window tests. 3 optional P3 about the Windows window test, left as they are |
| Later | Claude Sonnet 5.6 read `81f49657` and `eb25a1ea`: guides without the Daily profile, a smaller enum and the xz test. 2 P3, a redirect without its final slash and one Japanese sentence, fixed in the commit that adds this line |
| Later | Claude Opus 5.6 read `0ae070ae`, the video of a Live Photo. 2 P2, a photo that waited for its video and a first play that decoded twice, and 7 P3. All but one are fixed in the commit that adds this line: a video that arrives after its photo needs Refresh |
| Translations | `3103f662`: 32 guides and 170 website texts in five languages by GPT-6.2 Astra, each file read by a second worker. The coordinating model checked the structure with a script and looked at samples, mostly in Chinese |

### 2026-12-26 · Line of facts below the viewers

| | |
|---|---|
| Code read | The line with the **…** button in Editor: `576df405`, `04e396b8` and `cf2469be`. Also the last fixes of Properties (`b6382d05`, `757ea33f`), of HEIC photos (`2a08f859`) and of the Office preview (`0b486816`) |
| Models | Claude Opus 5.6, which had not written the code. It read the code without building it |
| Later | `f69b802b` was written by the coordinating model and was read by the reviewer afterwards: 1 more P3, a blank pane if a Markdown file turns into binary data, fixed in the commit that changes this entry |
| Findings | No P0 or P1, 1 P2 and 6 P3. After saving bytes in the hex view, a second Editor of the same file could stay blank. Nothing in the last fixes was wrong enough to hold them back |
| Outcome | The P2 and two P3 (hidden characters in an extension, a copy in a cropped photo) fixed in `f69b802b`, and the guide names the exception of Markdown. Left: in a very narrow pane the button pushes the language of a text out of view, a slow network drive hides the sample rate of a sound, and the crop by FFmpeg has no test of its own |

### 2026-12-26 · HEIC photos

| | |
|---|---|
| Code read | Reading HEIC and HEIF photos with the small FFmpeg: `9b13b479`, `20e13eda` and `eea5fb6e` |
| Models | Claude Opus 5.6, which had not written the code |
| Findings | 1 P1, 3 P2 and 3 P3. A photo with a visible part (`clap`) showed its hidden border, a file could repeat a tile to make the decoder work for long, and the color profile was lost |
| Outcome | The P1 and P2 fixed in `2a08f859`. Left: a temporary file stays if the process is killed, a read error counts as a broken photo, and a huge photo on a slow computer can exceed the limit of 5 seconds |

### 2026-12-26 · Office preview

| | |
|---|---|
| Code read | Converting documents with an installed LibreOffice: the first version, then the fixes now in `71225dbe` |
| Models | Claude Opus 5.6, which had not written the code, in two rounds |
| Findings | 1 P1, 3 P2 and 3 P3 in the first round. In the second, 1 P2 about folders that Windows still held, and 5 P3 |
| Outcome | Fixed in `71225dbe` and `0b486816`. Left: views that wait for a conversion each hold a worker thread, and process IDs can mislead the cleanup between containers |

### 2026-12-26 · Font preview

| | |
|---|---|
| Code read | Drawing the preview of a font without ImageMagick: `bb6fb4a5` and `12e5cf08` |
| Models | Claude Opus 5.6, which had not written the code |
| Findings | 3 P2 and 4 P3, about wrong sample letters, writing systems and color fonts |
| Outcome | Fixed in `e3788cdf` |

### 2026-12-26 · Properties

| | |
|---|---|
| Code read | Facts of files, copying values and the checksum: `87e96021..4308b769` |
| Models | Claude Opus 5.6, which had not written the code, in two rounds |
| Findings | 1 P1, 1 P2 and 8 P3, then 2 P2 and 7 P3 in the fixes and new parts |
| Outcome | Fixed in `f73ac7be`, `6058d795` and `b6382d05` |

### 2026-12-26 · Table and levels of archives, more sounds

| | |
|---|---|
| Code read | The table of an open archive and the levels of compression (`00784a44` to `8ccd8be5`), and sounds that FFmpeg decodes (`482555bb` to `4f1144eb`) |
| Models | Claude Opus 5.6, which had not written the code |
| Findings | 2 P2 and 2 P3 for archives, 2 P3 for sounds |
| Outcome | The P2 fixed before the commits were merged |

### 2026-12-26 · Shorter guides

| | |
|---|---|
| Code read | Shortening the READMEs and guides: `09ce53af..8ea5d971`, then the workspace guide `e1bdae50..c21fa742` |
| Models | Claude Opus 5.6 for the first part and the coordinating model for the second. Neither had written the text |
| Findings | The first version had lost facts, for example about limits and shortcuts |
| Outcome | Restored in `39319fb2`. The plan for the workspace guide was corrected before it was carried out |

### 2026-12-26 · Video player

| | |
|---|---|
| Code read | Playing videos in the Editor pane, and the small FFmpeg with its build and packages: `8b565e3c..c2f3b601`, read as `4ddaf187` before a rebase. The second reading covered everything up to `7162b4c7` |
| Models | Claude Opus, which had not written the code |
| Later | The commits up to `cc3cd5c7` that followed the second reading (the picture of a paused hidden video, memory for 4K videos, the zoom buttons and window tests) were read by the coordinating model, which had not written them. No findings |
| Findings | 5 in the first reading. A hidden video could not start again, and one whose sound was over went back to its start when its tab was hidden. A video with sound did not play at all without a working sound output. macOS and Windows checked the memory limit too rarely, and FFmpeg 8.0.1 was not the latest of its branch. The second reading found 1 display fault: a video paused while hidden kept an older picture than its slider showed |
| Outcome | All fixed, the first five in `d0946d52` and `7162b4c7` and the last one in the commit that adds this entry |

### 2026-12-26 · Extracting and compressing archives

| | |
|---|---|
| Code read | Extracting and compressing archives in Files, Editor and the CLI, with the bundled 7-Zip: the commits up to `a4c61116`, then the later ones up to `8b565e3c`. No release contains it yet |
| Models | Claude Opus 5.6, in five rounds, which had written none of it. Later rounds read the changes after them |
| Later | The fixes of the fifth round and the macOS path in `8b565e3c` were read by the coordinating model, which had not written them. No findings |
| Findings | 8 in the first round, 3 in the second, 6 in the third, 1 about speed in the fourth and 4 in the fifth, which read the use of 7-Zip for tar archives on Windows. Among them, harmless archives with links to other links were refused, and some absolute links led to a wrong place. On Windows, a damaged tar in an intact compressed file lost entries without a message. A later round read three fixes of the interface and had 1 finding. Others were about the separators in link targets on Windows and about the path of the private folder on macOS, where every extraction failed |
| Outcome | All fixed, those of the fifth round in the commit after `a4c61116`, the separators in `7ff65f92` and the macOS path in `8b565e3c`. A Mac proved the cause of the last one: `realpath` fails below `/.vol`. Known limits: a link in a subfolder can lead to an older entry if the extracted one had to be renamed. A link that 7-Zip made can stay without its target if that was left out. An absolute link that 7-Zip shortened stays if its shortened target exists |

### 2026-12-26 · Sound player

| | |
|---|---|
| Code read | Playing WAV, MP3, OGG, FLAC and AIFF files in the Editor pane on three systems, and the commands `editor play` and `editor pause`: `d9ad98b2..b2b61301` |
| Models | Claude Opus 5.6 for the first version and Claude Sonnet 5.6 for the fixes and commands. Neither had written the code |
| Findings | No P0, 2 P1, 5 P2 and 2 P3 found by reading. A small AIFF file with thousands of channels used 300 MB when it was selected, and output came in uneven pieces |
| Outcome | All fixed in `97d15990` and the commit that adds this entry |

### 2026-12-26 · Moving and zooming pictures

| | |
|---|---|
| Code read | Whole pictures as the default, a scroll bar for wide content, and a hand that moves pictures in the preview and the picture editor: `bb147740..5203c776` |
| Models | Claude Sonnet 5.6 twice, which had not written the code |
| Findings | No P0, 2 P1 and 3 P2 found by reading. Both bars met in the corner of unwrapped code, and 1:1 showed the wrong part of tall pictures. The vertical bar of unwrapped code moved with the text, the guide was not exact about Fit width, and a test had too tight a limit |
| Outcome | All fixed in `e2b55526`. The second reading, of the fixes and the hand, found nothing |

### 2026-12-26 · Tall pictures in Files

| | |
|---|---|
| Code read | Pictures that grew out of their place in the icon view, in Chat and in agent logos: `573557d6` |
| Models | Claude Sonnet 5.6, which had not written it |
| Not reviewed | The fix that followed, which adds the same call in two more places |
| Findings | No P0 or P1, 1 P2 found by reading. Tall drawings of file icon themes still had the same fault |
| Outcome | Fixed |

### 2026-12-26 · New logo

| | |
|---|---|
| Code read | The logo and the icons for each platform with everything that uses them: `9f159cb1`, then the later changes up to `08d82d37` |
| Models | Claude Sonnet 5.6, twice, which had not written it |
| Not reviewed | How the icons look on a real phone |
| Findings | No P0, 1 P1 found by reading. The GTK client did not find its logo when started from an extracted archive |
| Outcome | Fixed. The second reading found nothing |

### 2026-12-26 · Files follows the active terminal

| | |
|---|---|
| Code read | What a new Files pane follows, and which requests keep it in a folder: `43173494`, `171c13f4` and `97cfd08d` |
| Models | Claude Opus 5.6, three times, which had written none of it |
| Not reviewed | Layout during a slow first connection, macOS and Windows |
| Findings | No P0, 2 P1, 7 P2. A new pane left the project chosen in Git. It could also go to the folder of the terminal while a file or a dropped folder was still opening. A hidden or moved pane forgot its terminal |
| Outcome | P1 and P2 fixed and read again. Known limits: a lost connection to a followed session is not reported, and **New pane** without a terminal starts at `/` even after a choice in Git |

### 2026-12-26 · Dragging files out of Files

| | |
|---|---|
| Code read | Files offered to other programs on X11, Wayland and Windows, with the changes to the vendored GPUI crates: the commits from `41f955f1` to `68e18b95` |
| Models | Claude Opus 5.6, twice, which had written none of it |
| Not reviewed | `NOTICE.md`, the sources of compositors, GTK, Qt and Chromium, and the later one-line fix `1431b448` |
| Findings | Six in the first pass, about the order of Wayland events, blocking writes, the time of the X11 selection, links to remote folders and tests that could not fail. The second pass found one P3, a possible short pause with thousands of files |
| Outcome | All six fixed. `file_drag_out.py` passes on X11. Not yet tried by hand on Wayland, Windows and macOS |

### 2026-12-26 · Warnings for agent options, ACP mark and keyboard in moved Chat tabs

| | |
|---|---|
| Code read | The options that make an agent stop asking, a list for each agent: `f85b4061` and `c23deaf6`. The ACP mark in the New menu: `6cb0acc7`. Typing in Chat after its tab moves to another window: `221f383f` and `02eff331` |
| Models | Claude Sonnet 5.6 for the option lists, then Claude Opus 5.6 for all of it, twice. Neither had written the code |
| Not reviewed | `f17af0fa`, one line for a window with only a dock left, which the reviewer had proposed. The options of 16 agents come from their documentation and source, not from a trial |
| Findings | No P0 or P1. The first option lists were less careful than before when a conversation continues. The first keyboard fix could take the keyboard from another Chat and left the old window without one |
| Outcome | Fixed and read again. `chat_recovery.py` passed 40 of 40 runs. Before the fix about one in 15 failed. Known limits: options in a settings file are not seen, and a harmless match can make a later resume ask less |

### 2026-12-26 · Notifications as a list below the bell

| | |
|---|---|
| Code read | The list that replaces the Notifications window, its commands and when a message counts as read: the commits from `fe921edc` to `7d38e0be` |
| Models | Claude Opus 5.6, three times, which had written none of it |
| Not reviewed | The translations, and how each desktop delivers a late click on its notification |
| Findings | No P0, 2 P1, 3 P2. A command could open a notification while a menu had the keyboard. After the first fixes, an urgent message of a program could disappear before anybody had seen it. All were read from the code |
| Outcome | P1 and P2 fixed and read again. Known limit: a program may hear "closed" instead of "opened" if the desktop activates the window before it delivers the click |

### 2026-12-26 · Agents page and the new order of Settings

| | |
|---|---|
| Code read | The Agents page with its TUI and ACP tabs and the arguments of agents: `40140f1d` to `25990912`. The order and sections of the Settings pages: `25990912` to `8338d2ce` |
| Models | Claude Opus 5.6, three times, which had written none of it |
| Not reviewed | The translations, and how each agent behaves when it continues a real conversation |
| Findings | 2 P0, 1 P1, 6 P2 in the first round, before anybody could use it. A conversation could continue with arguments that it had not started with, such as one that skips permission questions, or send a prompt again. All were read from the code. The second round found the same P1 for ACP, which was older than the change |
| Outcome | All P0, P1 and P2 fixed and read again, except the last one, a question that asked for one of two confirmations, which was fixed afterwards. Known limit: warnings cover the options of Claude Code, Codex and OpenCode and a few common ones |

### 2026-12-26 · Size of the Seti file icons

| | |
|---|---|
| Code read | `cef9bbff`, which enlarges the Seti shapes, and `837b5a8d`, which changes a wait in `project_line.py` |
| Models | Claude Sonnet 5.6, which had not written the code |
| Not reviewed | The Rust loader was read but not run |
| Findings | No P0, P1 or P2. All 381 icons were drawn before and after: nothing is cut off, and the other three themes are generated byte for byte as before |
| Outcome | A note about noisy warnings of the script was taken up afterwards. The generated files stay the same |

### 2026-12-26 · Stop and Shift+Tab in Chat, and two tests

| | |
|---|---|
| Code read | Escape twice, the Stop button and Shift+Tab in Chat for terminals: `82e232cf` and `6d81f16c`. The daemon test for late input and the names of pictures taken in the same millisecond: the commits from `e91a2cd9` to `d2a3829e` |
| Models | Claude Opus 5.6 for Chat, twice, and Claude Sonnet 5.6 for the rest. Neither had written the code |
| Not reviewed | Other keys of the original programs, which Chat does not send |
| Findings | No P0, 1 P1 in a test, 1 P2 and some notes. Stop did nothing while a Shift+Tab was waiting. They were read from the code |
| Outcome | P1 and P2 fixed and read again. One note stays open: going to the terminal and back within two seconds after Stop allows a second Escape |

### 2026-12-26 · Status line of Chat and the first message to Antigravity

| | |
|---|---|
| Code read | The drawing of blocks and lines in the status line of Chat, and Chat for an Antigravity terminal without a conversation: the commits from `8c843bf9` to `43e9b225` |
| Models | Two Claude Opus 5.6 reviewers that had written none of it |
| Not reviewed | Antigravity with its shared server, which nobody has tried |
| Findings | No P0, 1 P1 in a test, 4 P2. A repeated attempt could reach a conversation that was resumed meanwhile, and an open picker could close Chat with a wrong error. They were read from the code. A picture of the window then showed letters under the shades, which the review had missed |
| Outcome | P1 and P2 fixed and read again. The letters are hidden since then, which was read again and checked with a picture |

### 2026-12-25 · Folder actions of the root in Files

| | |
|---|---|
| Code read | The menu of the root folder and its button `26d03aef`, then the fixes in `11d576ed`. The build and test commits after `9fb8f247` up to `6fa3e8b8` |
| Models | Claude Opus 5.6 for the menu and Claude Sonnet 5.6 for the build and test commits. Neither had written them |
| Not reviewed | The translations of two new texts |
| Findings | 2 P2 and 4 P3 in the menu, read from the code. Among them, Files could follow its terminal into the Trash after its root went there |
| Outcome | All six fixed and read again. A known limit remains: Files can still show the folder in the Trash if it looks at the terminal in the moment of the move |

### 2026-12-25 · Session rows, Notifications, sounds and the last steps for screen readers

| | |
|---|---|
| Code read | Screen reader work `6e79a413` to `16f67c36`, the rows of Sessions `7cfd4117` to `b7f8e5f1`, notifications, sounds and their settings up to `5908555f`, the way back to a minimized window up to `c2c93502`, then the fixes up to `ec421c08` |
| Models | Claude Opus 5.6 reviewers that had written none of it. The author of the last fixes had read the earlier review |
| Not reviewed | Translations apart from a sample, the decoder library Symphonia, and players of macOS and Windows beyond the calls to them |
| Findings | No P0, 2 P1, about 20 P2. On Linux without PipeWire, `aplay` could play a file that is not WAV as noise. Muting a session worked in one window only. Among the P2, trying a sound removed the copy of the saved one. They were read from the code. A separate trial in GNOME Shell found that a minimized main window did not come back from Search |
| Outcome | P1 and P2 fixed and read again. The trial in GNOME Shell passes with `c2c93502` |

### 2026-12-25 · Commits and window tests that no entry covered

| | |
|---|---|
| Code read | All commits from dev.8 to `51f9315e` were compared with this log by script. Read: `d6dbc747`, `51a3255c`, `9808c98e`, `036a91bf`, `a589c6f3`, `eb017d55`, the conflicts in the merges `b9e2c003`, `5ef3ce17` and `2e990e88`, the window tests in `f17ed23e`, `1b943828`, `537ad7a0`, `084b94ac`, `fa9c7253`, `cb885cad`, `e345da9d` and `77ef299c`, and the test changes from `6f88b6c1` to `f17ed23e` as one diff. Then the fixes `43b890bf` and `e0f9d969` |
| Models | One Claude Opus 5.6 reviewer that had written none of it |
| Not reviewed | Recorded conversations, the end of `cli_git.py`, and parts of the stand-in programs in `chat_forms.py`, `agy_chat.py` and `opencode_chat.py` |
| Findings | No P0 or P1, 6 P2, read from the code. Three checks in window tests could not fail, because the clipboard already held the expected text. Three window tests were in no list for GitHub. Three workflows call apt without the new time limit, and a Zig chosen with `ZIG` misses the correction for Windows ARM64 |
| Outcome | Fixed and checked again, and the changed tests passed on Linux. `bars.py` joins the list with the branch that repairs it |

### 2026-12-25 · libghostty as the default terminal engine

| | |
|---|---|
| Code read | `b4b6e9b6` to `94962661`, then the setting, the commands and the fixes up to `ee4954da`, in three passes |
| Models | One Claude Opus 5.6 reviewer that had written none of it |
| Not reviewed | libghostty itself, translations, and the behavior on Windows and macOS. No real window was opened for the review |
| Findings | First pass: 1 P0, 2 P1, 7 P2. Second pass: 1 P0 that a fix had brought in, 1 P1, 3 P2. The third pass found 3 P2. The faults were reproduced with test programs. About 9 million random steps in the library and 5 minutes of random control sequences against the service ended without a crash |
| Outcome | Every P0 and P1 is fixed and was checked again. The last three P2 lose no text. Two are in the table of differences in [the engine document](vt.md), and the third is the name `libghostty` for `--engine` |

### 2026-12-25 · Package jobs for two Macs, window tests and small commits

| | |
|---|---|
| Code read | The commits between the previous entry and `752f1d04` that no other entry names: the macOS package jobs and their way into a release, the name of a replaced program (`90916e5f`), the pointer on small tabs, the corrected window tests, the demo and two documentation commits |
| Models | One Claude Opus 5.6 reviewer that had written none of it |
| Not reviewed | Attestation, publishing, Homebrew and notarization were only read, since no tag has run them with this layout. About 25 of the 41 languages of the one new text |
| Findings | No P0 or P1, 7 P2: a short time limit for notarization, an upgrade test from dev.7 instead of dev.8, no test for the replaced program, one weaker window test, a Swedish text and a sentence of the guide |
| Outcome | Six fixed in `d6dbc747`. A window test of an older package run by its number stays impossible until those packages expire |

### 2026-12-25 · Lines, blocks and symbols that the grid draws itself

| | |
|---|---|
| Code read | `8fcef40c` to `51ae1265`, then the fixes in `3896d9b2` |
| Models | One Claude Opus 5.6 reviewer that had written none of it |
| Not reviewed | Shaders of macOS and Windows. The reviewer opened no window, the author's window test ran separately on Linux |
| Findings | No P0, 1 P1, 5 P2. Dots of Braille differed between neighbors at some font sizes with fractional scaling. Three thin blocks vanished in the smallest cells, and half-strength triangles were too dark. The shapes of all 1,090 symbols and their arithmetic were checked with a program |
| Outcome | All fixed in `3896d9b2`, and the second look confirmed each fix |

### 2026-12-25 · Window colors for programs, minimum contrast, one Custom theme

| | |
|---|---|
| Code read | The answers to color questions and the reports about dark and light (`1cc0bc92` to `4f251d9a`), Custom colors (`13ff007c`, `77ef299c`), the fixes after the last two reviews, the gray background of Graphite Gray and a transcript test. Then the fixes of this review. |
| Models | One Claude Opus 5.6 reviewer that had written none of it |
| Not reviewed | Translations, website CSS, ConPTY with mode 2031 and most window tests. Nothing ran on Windows or macOS for the review |
| Findings | 1 P0, no P1, 6 P2. The P0 was reproduced with Bash outside GladTerm: a report about dark or light could be typed into a shell after a short program had turned the mode on. A damaged Custom file was replaced without a word, octants and text over pictures got wrong colors, and a theme change during a connection was lost. |
| Outcome | All fixed in `1c77f65a` and `04198c80`. The second look found that an update of a running `ssh` hid its name. The next commit fixes that. An interactive program such as `python` can still get a report that its child asked for, and `docs/theme.md` says so. |

### 2026-12-25 · The Inbox as a window, Search as a normal window

| | |
|---|---|
| Code read | The source changes of the Inbox window from `5699b968` to `e345da9d` outside the catalogs, with `child_window.rs`, `inbox_window.rs` and `board.rs` read whole. Search and Settings were compared with their old code. |
| Models | One Claude Opus 5.6 reviewer that had written none of it |
| Not reviewed | Translations and most window tests. Nothing ran in a real window on any system for the review |
| Findings | No P0, 1 P1, 3 P2, read from the code. With an input method, opening an alert could stop before its terminal was shown and still mark the alert read. `layout restore` could open an empty window for an old Inbox, a window that failed to open said nothing, and a few guide lines were old. |
| Outcome | All fixed in `812df77a`, `f73a2e15` and `5a57466e`. |

### 2026-12-25 · Same rows in Files and Git, recent folders, icons in Sessions and small tabs

| | |
|---|---|
| Code read | The Rust, script, documentation and website changes from `5699b968` to `d83fef04`: the two rows of Files and of every Git view, recent folders, icons in Sessions, small tabs with only an icon and spoken refusals. Six files of the folder and Git code were read whole. |
| Models | One Claude Opus 5.6 reviewer that had written none of it |
| Not reviewed | Most window tests, most catalogs, the Chinese guide. Nothing ran on a real SSH host, with a screen reader or on Windows and macOS for the review |
| Findings | No P0 or P1, 6 P2, read from the code. Staging during a refresh did nothing without a word. Git remembered a folder that it had refused to open. A mounted folder was listed twice. Refresh of a commit dropped the split view. The guide described icons that some panes did not have, and the demo threw an error in an empty Inbox. |
| Outcome | All six fixed in `e2dd85bf`, `ed10e979`, `2bac32a6` and `5295c17f`. |

### 2026-12-25 · Fixes of the folder menu, for Windows and from trying the candidate

| | |
|---|---|
| Code read | All Rust, JavaScript, script and documentation changes from `b7f5db39` to `5699b968`: the folder menu, PowerShell commands of Codex as forms, the start and the pipe of OpenCode, the keyboard in Settings, the Inbox and the unsaved question, narrow windows and menu widths |
| Models | One Claude Opus 5.6 reviewer that had written none of it |
| Not reviewed | Translations and most window test code. The source of Codex was not opened. Nothing ran on Windows or macOS for the review |
| Findings | No P0 or P1, 2 P2, read from the code. A screen reader no longer heard why a command was refused, and a held Escape in a folder path reached the terminal. The second one was older. |
| Outcome | Both fixed in the next commit. |

### 2026-12-25 · One folder menu for Files, Git and Search

| | |
|---|---|
| Code read | All Rust, script and website code from `9cba7efd` to `b7f5db39`: the folder menu, the wait for OpenCode, `pane close --end` for remote terminals, the macOS package script and the website demo |
| Models | One Claude Opus 5.6 reviewer that had written none of it |
| Not reviewed | Translations, the window tests and documents beyond the guide text about the menu. Nothing was built or run for the review |
| Findings | No P0 or P1, 3 P2, read from the code. A held Enter in the menu reached the terminal, Enter without a chosen row acted behind the menu, and a slow folder could undo a newer choice. The review noted that Files asked for a branch it never shows, but not that this closed the window. The window tests found that crash. |
| Outcome | All fixed up to `53de4d30`, which also removes code that the review found unnecessary. A slow choice in Git followed by a newer one in Files is not covered. |

### 2026-12-25 · Lines that this log had missed

| | |
|---|---|
| Code read | 1,978 lines in 119 files at `f17ed23e` that no entry covers. Most come from 39 fixes of December 23 (`8936e55a` to `07594595` for the command line, `45da47c2` to `856cb2d8` for macOS). The entry about all code without a review had counted them as read. Also `9cba7efd`, `a265bde2`, `3fa82530`, `de01539e`, `3c336fd4`, `fd1ece85`, `61d6c11f`, `6143b2c4`, `89e7ebf6`, the code of `7a9eeb21` and eight small changes on the candidate |
| Models | One Claude Opus 5.6 reviewer that had written none of it. It read nine files completely and the other lines with their surroundings |
| Not reviewed | Tests, texts and translations of the website, and generated files. The Linux and wgpu changes in vendored GPUI had a review on December 24 that this log did not record. Nothing ran on a Mac |
| Findings | No P0 or P1, 1 P2, read from the code. `gladterm pane close --end` always refused a terminal on another host. |
| Outcome | Fixed in the next commit. |

### 2026-12-25 · Fixes after the review of keyboard access and Chat

| | |
|---|---|
| Code read | All Rust changes from `9e1b9826` to `fd2284de`: the ten fixes below, the order of the tools in **New pane**, the place in a diff that changes its layout, and labels in the border above the input of Claude Code |
| Models | One Claude Opus 5.6 reviewer that had written none of it |
| Not reviewed | How `opencode service start` behaves with another version, whether its registration always names a process on macOS, and windows on Wayland, macOS and Windows |
| Findings | No P0 or P1, 4 P2, read from the code. A held Escape in Inbox went on to the terminal, a held **Next tab** stopped after one step on the bars, Chat of OpenCode stayed off after one slow answer, and **New pane** could show the wrong tool. |
| Outcome | Three fixed in the next commit. The held Escape was reproduced with the old programs by a new step in `bars.py`. The longer wait for OpenCode was taken back, because a broken service then kept its terminal empty for 30 seconds. After `service start`, one request of 5 seconds decides again. |

### 2026-12-25 · Keyboard access to buttons, Git lists, read alerts and the last Chat fixes

| | |
|---|---|
| Code read | Everything from `89e7ebf6` to `9e1b9826`: **Ctrl+Alt+J** for the buttons, the Git lists by keyboard, read and unread alerts in Inbox, two rounds of accessibility fixes, `9aa8a84d`, stricter forms of Claude Code and Codex, `agent message`, and the first message and slow start of OpenCode in Chat |
| Models | Two Claude Opus 5.6 reviewers that had written none of it, one for Chat and one for the rest |
| Not reviewed | Translations, `chat_forms.py`, `opencode_chat.py`, Windows pipes, input methods on Windows and macOS, and the behavior of the real OpenCode under its dialogs. Large files such as `chat.rs`, `board.rs` and `preferences.rs` were read only around the changes. |
| Findings | No P0 or P1, 10 P2, all read from the code. Examples: a held Escape on a button went on to the terminal, a held Delete emptied Inbox, Tab in a draft could enter a form that had just appeared, and a stream of OpenCode that ends at once was opened again without a limit. |
| Outcome | All ten were right and are fixed in `e24c4846`, `dbba4be6`, `7a446385`, `a6f687a7` and `34449ae1`. For the held Escape, the old programs sent 42 of them to the terminal. The service of OpenCode was seen to inherit a setting of one session before the fix. |

### 2026-12-25 · Fixes after the reviews of forms, OpenCode and Sessions

| | |
|---|---|
| Code read | The fixes and new code from `17af609b` to `89e7ebf6`: forms and permission questions in Chat, Chat of OpenCode and Antigravity, the replay of recorded conversations, matches highlighted in Editor, text selection in saved conversations, and the Sessions list with its project line |
| Models | Two Claude Opus 5.6 reviewers that had written none of it |
| Not reviewed | Whether Antigravity runs commands in the folder that its process reports, the order of parallel results in recorded conversations, and Windows pipes |
| Findings | No P0, 1 P1 and 7 P2, read from the code. The P1: when a second open call of Claude Code differed only in arguments that its question does not show, the form could describe the wrong one. |
| Outcome | All fixed in `9aa8a84d`, `78e20fc6`, `19674845`, `1dd8392f`, `03df07d7` and `f1182552`. The input of `agent message` into an open dialog was reproduced first. |

### 2026-12-25 · Chat of OpenCode and Antigravity, project line and searches of saved conversations

| | |
|---|---|
| Code read | `f66aa2c9` to `17af609b` and the branches for OpenCode, Antigravity and Sessions (`4ec41325`, `fefc0741`) before they were merged |
| Models | Four Claude Opus 5.6 reviewers that had written none of the parts they read |
| Not reviewed | Translations and most of the changes in window tests |
| Findings | 1 P0, 4 P1 and 19 P2. The P0: finding text in Editor crashed the window when the last match ended the file. It was never in a release. A P1: a conversation title that was cut inside a character crashed the window. |
| Outcome | All fixed. A window test then found a second crash of the same kind, for a file that ends in a character of several bytes, fixed in `48fbf4d5`. Known limit: four folders on a dead network mount stop the lookup of project names. |

### 2026-12-24 · Forms in Chat, desktop notifications and the Chat switch

| | |
|---|---|
| Code read | The answers and forms of Claude Code in Chat from `3fa82530` to `53fd2dff`, then everything after it up to `80723819`: more layouts of the dialogs, plan files and the withdrawal of desktop notifications. `a265bde2` was read only for the rule about plan files. `72a578c1`, which shows the Chat switch only for one conversation, was read as a whole. |
| Models | Two Claude Opus 5.6 reviews by readers that had written none of it, and one by the Opus 5.6 session that coordinated the work for the last two commits |
| Not reviewed | Translations, the replay data and most of the changes in window tests |
| Findings | First review: no P0, 1 P1, 4 P2 and 4 P3. Second review: 1 P0, 1 P2 and 3 P3, read from the code. The P0 was never in a release: with a cut file name, Chat could show an older plan than the one that an approval was for. |
| Outcome | All fixed. A cut name now counts only if it shows the current session. The forms were then answered in a window with the real Claude Code 2.1.358 and a simulated model: one choice, several choices with typed text, several questions, and a plan that was sent back with feedback. |

### 2026-12-24 · Chat beside background commands

| | |
|---|---|
| Code read | `0050db3e`, the fixes after the second review below, and `a91360cf`, which lets Chat send while a background command of Claude Code runs |
| Models | One Claude Opus 5.6 reviewer that had written none of it |
| Not reviewed | The window test and the fix for the first finding |
| Findings | No P0 to P2, 2 P3 that are older than these commits. A status that a later Claude Code adds would block Chat while it lasts. After Claude was killed in the middle of a transcript row, Chat waits until the next row. |
| Outcome | The first is fixed in the next commit: only a dialog holds a message back. The second was only read, never seen, and is left as it is. A message typed in Terminal ends the wait. |

### 2026-12-24 · Scope of searches, active filters and line breaks in tables

| | |
|---|---|
| Code read | The fixes that the review below led to, and all changes from `f928e5ab` to `b93b4784`: the names of active filters with their button, the border of an opened conversation, and `br` tags in Chat tables |
| Models | One Claude Opus 5.6 reviewer that had written none of it |
| Not reviewed | `editor.rs`, `chat_view/layout.rs` and the layout code of GPUI. Of the translations, three texts were compared in ten languages. |
| Findings | No P0 or P1, 1 P2 and 8 P3, read from the code. The P2: `gladterm search window --conversation` could open a conversation and close it again if the search last showed the current one. Examples of the others: a folder chosen after a command-line search was not remembered, and a tab inside an HTML tag moved the columns of a table. |
| Outcome | All fixed in the next commit. A second reviewer read these fixes and three changes in Files up to `6ebde43c`: 1 P2 and 4 P3. The P2: a click on an archive in Chat could stop Files from following its terminal. All but one are fixed. Left as it was: after an agent starts a new conversation in the same tab, Ctrl+Shift+F keeps the visible query. |

### 2026-12-24 · Filters and memory of the search window

| | |
|---|---|
| Code read | The merge of `10486f92` and `e965e91e` against `fd1ece85`: the order and filters of AI conversations, the remembered inputs of all sections, the scope button, the clear button and the reset in Settings |
| Models | One Claude Opus 5.6 reviewer that had written none of it |
| Not reviewed | Translations and the test changes in `c9d5b459`. The rest of `find.rs`, `editor.rs`, `tabs/control/search.rs` and `project/conversation.rs` was read in parts. |
| Findings | No P0 or P1, 3 P2 and 4 lower, read from the code. Examples: a search from the command line could stay in the current conversation, and two GladTerm processes could overwrite each other's memory and undo a reset. |
| Outcome | All fixed in the same merge. |

### 2026-12-24 · All code without a review, and the fixes that followed

| | |
|---|---|
| Code read | At `36178313`: saving, encodings, search in files; agent adapters, launchers and helpers; pairing, phone apps and remote access; the release path; the Windows part of `17c30d5a` in vendored GPUI. At `6f88b6c1`: every line that `git blame` shows outside the ranges of this log, 174 source files with 10,760 lines, 16 build files and 57 test files. This includes `917ffd0b` and `17c30d5a`, the Windows service and desktop. |
| Read completely again | At `5ca9aef0`, because older entries contradicted later ranges: `speech.rs`, `palette.rs`, `views/git/source/{control,tools}.rs`; `views/{image,thumbnails,loader,media,inspection,archive}.rs`, `views/edit/picture.rs`, `grid/pictures.rs`, `svg.rs`, `shared/sixel.rs`; `platform/{preview,process,archive,input,shortcuts}.rs` with their system files, the macOS file watcher, `grid/keyboard.rs`; `localize.py`, `color_study.py`, `ios.yml`, `fonts.yml`; `ui/`, the plugin API, `plugins/`, `shell/` |
| Models | Eight Claude Opus 5.6 reviewers for separate parts |
| Not reviewed | `tests/agents/package-lock.json` and six lines of `demo.css`. The tests in `platform/files/windows.rs` and `control/src/client.rs` were sampled. Unchanged vendored code is upstream's. |
| Findings | No P0, 2 P1, 20 P2, read from the code. Examples: a message could go to a conversation that opened after Send, saving in an old encoding could change bytes that nobody edited, an unknown group in a replacement removed text, a range in Files took hidden folders, and some batch files on Windows lost their own lines. |
| Outcome | Fixed in the merged branches listed below. A few previews also got stricter limits. |

### 2026-12-24 · Independent review of these fixes

| | |
|---|---|
| Code read | The branches merged between `36178313` and `7ffe2218`: `fix/chat`, `fix/files`, `fix/after-alpha-ui`, `fix/settings` (three times), `fix/shortcuts` and `fix/platform` (twice), `fix/panes`, `fix/after-alpha-service` with `fix/phone` (three times), `fix/leftovers` (twice), `fix/cli`, `fix/idle` and `fix/chat-view` (twice) |
| Not reviewed independently | The text changes of `fix/site`. Another reviewer read the rounds before them, `a2f3605d`, `25fb592a`, `129d40eb`, `14f89bea`, `c245060f`, `262e71d4` and `6a52e1e1`, with the changed tests. A last one read everything from there to `dedb4b1c`: earlier messages in Chat, the lines of ACP tool calls, the X11 refresh timer, Mac symbols and links beside Chinese text. |
| Models | Nine Claude Opus 5.6 reviewers that had written none of it |
| Findings | No P0, 15 P1, 57 P2 or lower. Examples: a second Enter after an approval could send a kept draft, an open window from before the update could show an empty approval, a list counted as a valid settings file, broken settings opened no window and showed nothing, an icon still had the wrong glyph on Linux, and closing a tool could reach the terminal behind it if its filter had just vanished. |
| Outcome | Fixed and read again where the change was not trivial. Tests on GitHub then found what reading had missed: the desktop ended at the start if a command arrived before the first frame, and Windows PowerShell 5.1 could not read the shell marks. Known and left for later: a taskbar at the top on Windows was only checked by reading, and a message sent in the instant between a new empty prompt and its hook can reach the new conversation. |

### 2026-12-24 · Candidate used in real windows

| | |
|---|---|
| Programs | `c1de8cf1` on X11, with a short pass on Wayland. All pictures of the macOS and Windows tests of the same commit. |
| Covered | Files, Editor, Git, docks, layouts, languages, menus, Settings, Chat with test agents, Sessions, Inbox, permission questions, most commands, and the cost of a resting window |
| Models | Four Claude Opus 5.6 testers |
| Not covered | Real agents, remote hosts, input methods in Chat, a graphics card, scaling above 100% on Windows, right-to-left languages on macOS and Windows |
| Findings | No crash and no lost data. 3 P1: window shortcuts did nothing in a docked Editor, a long command of an ACP agent was cut in its approval card, and Chat dropped the beginning of a long conversation without a hint. 25 P2. At rest hidden tabs cost nothing measurable. An animated picture in Editor used about 22% of a core. |
| Outcome | Fixed for alpha.1. The refresh timer of X11, which woke a resting window about 60 times a second for about 0.4% of a core, now rests too. Measured again on `7ffe2218`: the animated picture takes about 12% of a core instead of 23% with the same script, and a resting window wakes 76 instead of 98 times a second. |

### 2026-12-24 · Translations and documentation

| | |
|---|---|
| Texts read | About 1,400 of 1,649 texts in each of 40 languages, all that the earlier review had not covered, the installer, the phone apps and 215 texts of the website in four languages. Two further readers compared all 2,246 changed texts with the English source. |
| Documentation | Every statement of the README files, the user guide and the guides for the command line, agents, startup, remote access, automation, themes and extensions was compared with the code. The release notes were compared with all commits since dev.8. |
| Models | Five Claude Opus 5.6 agents |
| Not checked | No native speaker read the texts. Arabic, Persian, Hebrew, Hindi and Bengali need one most. Texts were not seen in a window. |
| Findings | One form of address and one term for each thing per language. 57 of the changed texts needed a second correction. The comparison with WezTerm was the most outdated guide. |

### 2026-12-24 · Final candidate of alpha.1

| | |
|---|---|
| Code read | `19f08e73` and `c1de8cf1` with the surrounding code, and all changes from there to `35e0afd2`, which are one line for macOS, a workflow setting and tests |
| Models | One Claude Opus 5.6 reviewer that had not read this code before |
| Not reviewed | The change to `toolbar.py` in the commit that adds this entry. Nothing was built or run |
| Findings | No P0, P1 or P2, all from reading the code. The fixes of the earlier findings hold. Two notes on tests: a pause before each click in `toolbar.py` hid clicks at the moment of arrival, and the warm-up command of a PowerShell test avoids a known limit. |
| Outcome | The pause is gone. The test had clicked while the test desktop still faded in, which a delayed desktop reproduces. The command line guide now states the limit of shells without marks. |

### 2026-12-24 · Core of the terminal and the limits of its work

| | |
|---|---|
| Code read | At `5f45ccde`, completely: `src/screen/{protocol,reports,notices,graphics,output,fuzz,cells,animation}.rs`, the code of `src/screen.rs`, `native-ui/src/worker/rich/{mod,markdown,diff,syntax}.rs`, `views/markdown/flow.rs`, `pair/src/{lib,tunnel}.rs`. Mostly: `native-ui/src/agent.rs`. A second review read `6c4a361d` with all of `src/session.rs` and `src/ghostty.rs` |
| Models | Two Claude Opus 5.6 reviewers, one for each part |
| Not reviewed | The tests of `rich` and `graphics`, the worker's adapters, calls, replay, hooks, links and profile, and the Ghostty library. `resume.rs`, `share.rs`, `shared/sixel.rs`, `worker.rs` and the parsers of `vte` and Alacritty were only sampled. Nothing was built or run |
| Findings | First review: no P0, 1 P1, 1 P2 and a possible wrong index in the syntax colors. Output could keep one session busy and hold up the others. Second review, of the fix: 2 P0, 1 P1, 3 P2. While a session was catching up, input from the command line could reach a program that had started in the meantime, and the last output of a program that exited could be lost. Some commands read a screen that was not finished. |
| Outcome | Fixed in `6c4a361d` and `b29b6137`. Service tests for the two P0 and for unfinished screens fail before the second commit and pass after it. The two P0 never were in a release. The second reviewer checked `b29b6137` and confirmed all six. Its new time limit caused 2 P1 and 3 P2: a window or phone could treat a busy session as lost, a phone could miss updates, and two commands could report the wrong reason. The commit that adds this entry fixes them on the service and in the desktop. A last check of that commit found that the first request of a new pane still had the short limit, and two smaller faults. They are fixed in the commit after it. A phone still gives up after 5 seconds, as before, and a Chat prompt to a very busy terminal can hold the input of its pane for up to 25 seconds. |

### 2026-12-24 · Details of a commit

| | |
|---|---|
| Code read | `d707215d`, `699be620` and `f2597824` with parts of the surrounding code |
| Models | One Claude Opus 5.6 reviewer |
| Not reviewed | `views/git/source.rs` beyond its changes and translations. Nothing was built. A few read-only Git commands checked date formats |
| Findings | No P0, 2 P1, 3 P2, all from reading the code. Two scroll bars in one element shared their drag, so dragging the bar of the patch moved the details. The permission question had the same fault. A commit message with thousands of lines could slow down or hang the window. Times ignored the `TZ` variable, a message line that reads `Parents: ` disappeared, and copied lines could differ from the commit. |
| Outcome | Fixed in the commit that adds this entry. The details show up to 200 lines. `builtin_views.py` now copies the commit ID and drags the bar of the patch. Field names stay in English, like the output of Git. |

### 2026-12-24 · Last changes before alpha.1

| | |
|---|---|
| Code read | `4a4a246e` to `e0b911dc`: `e2aa70c0`, `b32ac012`, `4d51e6bf`, `3689b107`, `c81d510d`, `10c8877a`, `e1841121` and `e0b911dc` with parts of the surrounding code |
| Models | One Claude Opus 5.6 reviewer |
| Not reviewed | `theme/exchange.rs`, the generated color comparison in `f51e098b` and translations. Commits that only change tests were skimmed. Nothing was built or run |
| Findings | No P0 or P1, 3 P2, all from reading the code. Someone who never saved Settings gets the new default colors. On Windows, a save could be reported as failed although the file was written, and a layout file that stays unwritable holds the window for 200 ms every 15 seconds. |
| Outcome | The new default is intended, and the alpha notes now state this case. The false failure is fixed in the commit that adds this entry. The short pause remains and is planned for after alpha.1. The earlier findings that `e2aa70c0` and `b32ac012` fix are closed. |

### 2026-12-24 · Fixes for folding, Open with and the Windows restart

| | |
|---|---|
| Code read | `a872ffcd`, `4485140e`, `cbbf1f06`, `3671e114`, `dc6df42b`, `e708c67a`, the branch up to `0401d58d` and the merge `e700a490`, with parts of the surrounding code |
| Models | One Claude Opus 5.6 reviewer |
| Not reviewed | Permission code in the service, grammars, `gladterm-start` and installers beyond these changes |
| Findings | No P0, 1 P1, 2 P2. After an edit, colors far down in a large file could belong to older text. A range could then end inside a character and crash the desktop, which lost unsaved edits. One window that did not answer kept files from the others, and the refusal of a long command suggested hiding its text in a file. |
| Outcome | Fixed in `e2aa70c0` and `b32ac012`. The crash was reproduced with programs built before the fix, and `file_folds.py` covers it. |

### 2026-12-24 · Folding and the visible permission question

| | |
|---|---|
| Code read | `46443279`: `1fcea442` and `3a7a0961` with the Editor code around folds, undo, several carets, navigation and storage, the permission question, and parts of the list and keyboard code of GPUI |
| Models | One Claude Opus 5.6 reviewer |
| Not reviewed | Translations, the regex search, encodings and saving, most window tests and the keyboard code for macOS. Nothing was built or run |
| Findings | No P0, 1 P1, 5 P2, all from reading the code. A fold at the end of a file without a final line break ended in the middle of a line after an append. A selection could start in folded text without opening it, folding shortcuts set by the user were taken from terminal programs, and headers far down in a large file had no colors. The permission question left out the middle of very long commands, its note about lasting answers could be out of view, and a menu could cover it. |
| Outcome | Fixed in `4485140e` and `a872ffcd`. A separate review of these fixes follows. |

### 2026-12-24 · Open with and copying of search results

| | |
|---|---|
| Code read | `4886070b` to `46443279`: `219fbd16`, `86d7e595`, `2ccb8a13`, `e6e5447a` and `772d2e4b` with the surrounding code |
| Models | One Claude Opus 5.6 reviewer |
| Not reviewed | Translations and most of the Nix and packaging scripts. Nothing was built or run |
| Findings | No P0, 2 P1, 4 P2, all from reading the code. On GNOME, GladTerm could become the default program for several file types. On macOS, opening a file first kept the saved layout from coming back. Failures were invisible on Linux, Ctrl+C in the search window ignored which field had the keyboard in two cases, and `gladterm edit` did not bring the app forward on macOS. |
| Outcome | Fixed in `3671e114` and `cbbf1f06`. The Linux entry now names only plain text. A desktop without a preset text editor can still choose GladTerm, which the guide states. The changes for macOS were not tried on a Mac. A separate review of these fixes follows. |

### 2026-12-24 · Dropped files, interface fixes and Windows jobs

| | |
|---|---|
| Code read | `c568c754`: `451cd604`, `765b66d0`, `6be7569e`, `4f2b14b0`, the seven commits up to `01b8f9ee`, `2ac53b44` and the four merges, with the surrounding code |
| Models | One Claude Opus 5.6 reviewer |
| Not reviewed | How macOS reports dropped files, translations and the window tests except `file_drop.py`. The drop code for Windows, X11 and Wayland, the project row, Settings and the SVG changes were read in part. Nothing was built or run |
| Findings | No P0 or P1, 4 P2, all from reading the code. In a small window with large text, a permission could be allowed while its command was out of view. A drop over a notice did nothing although the place was highlighted, a link to a folder counted as a file, and a process ID that Windows gave to another program in the meantime could end that program. |
| Outcome | Fixed in `1fcea442`, `86d7e595` and `2ccb8a13`. Later reviews read these fixes and found gaps only in the first one. |

### 2026-12-24 · Limits for pictures and pairing, and fixes of two reviews

| | |
|---|---|
| Code read | `7f7bc9be`, `c5e0d20d`, `81297204`, `e82af7ee`, `c1b9881b` and `febac6e2` with the surrounding code, the layer, mask, clip and image code of resvg 0.49, and the links and facts in `238137a5` |
| Models | One Claude Opus 5.6 reviewer |
| Not reviewed | `pair/src/tunnel.rs`, the phone apps, the pairing panel of the desktop, the SVG parser, most filter code of resvg, how GPUI loads images, the rest of `gnome.py` and translations beyond their facts. Nothing was built or run |
| Findings | No P0 or P1, 4 P2, all from reading the code. The check of an icon can stall the interface for a crafted theme or the first icon with text. A Markdown picture with a large shadow can go over the memory limit on a screen with a scale of 200%. Live settings stay off after the folder of a linked file returns. On Windows, a connection that is reset early can end pairing. |
| Outcome | The commit after this review gives icons a much smaller limit and reads the fonts for them in the background, draws a refused picture at half the scale, looks for the linked folder every five seconds and ignores the reset connection. These fixes were not reviewed. Pairing accepts only the first device that proves the key, and the fixes in `e82af7ee` hold. |

### 2026-12-24 · Guide command, restored windows, Windows release and alpha.1 texts

| | |
|---|---|
| Code read | Candidate `52a02e1d`: `762a77ba`, `820891e1`, `dc98ca47`, `beaf4b84`, `a2d78d1a`, `f925926a`, `8fbc0016`, `81168c25`, `7eca79d9` and `ea75e922` with the surrounding code, and the macOS and Windows file watchers as used by `reload.rs` |
| Models | One Claude Opus 5.6 reviewer |
| Not reviewed | CI results, real releases, translation quality, most of `README.zh.md`, most texts about dev.8 and earlier, the macOS packaging scripts, most of `tests/windows_package.py` and the rest of the vendored GPUI code. Interface descriptions in the READMEs were only sampled. Nothing was built or run |
| Findings | No P0, 1 P1, 4 P2, all from reading the code. Saving replaced a linked `settings.json`, `keys.json` or `acp.json` with a regular file, although the guide allows links. Answering an agent could raise a stale message in Inbox, the schema of `keys.json` rejected several keys for one action, live settings stopped after the settings folder was deleted and created again, and the release notes named `gladterm restart` without `window` or `service`. |
| Outcome | Fixed in `e82af7ee`, also for `hosts.json` and **Reset all**. The fixes were not reviewed. Whether GNOME can show a minimized window again after a monitor was unplugged needs a test. |

### 2026-12-24 · Fixes after the reviews and the merges into integrate/beta

| | |
|---|---|
| Code read | `4556bfc2`, `2958971e`, `4472b6fd`, `ec57087d` and `8b0f0fa0` with the surrounding code, and the conflict resolutions of the merges `f7904b8e`, `8d9a575b`, `f201a88f` and `94b43280`, all as of `52a02e1d` |
| Models | One Claude Opus 5.6 reviewer |
| Not reviewed | Translations, CI results, the merged branches in full, `speech.rs`, the picture decoder, most of `palette.rs`, the service side of the restart, and the Windows package and test scripts beyond the diff. Nothing was built or run |
| Findings | No P0, 1 P1, 3 P2, all from reading the code. **Related conversations** misses a prompt that is in the index if its edit is in the newer text that is not. On macOS, the thread for the index lowers the priority of the whole application, and a service restarted from it inherits that. PowerShell stays "running" after something replaces its prompt function. A transcript that a full index left out never gets its old part indexed. |
| Outcome | The other fixes of the earlier findings hold, and the merges lost nothing in their conflicts. The four findings were fixed in `e82af7ee` with tests for the index and PowerShell. The fixes were not reviewed. |

### 2026-12-24 · Files that earlier reviews skipped

| | |
|---|---|
| Code read | Candidate `52a02e1d`. Completely: `background.rs`, `follow.rs`, `again.rs` and `terminal.rs` of the tabs, `mcp.rs`, `launch.rs`, `mobile.rs`, `share.rs` and `restart.rs` of the command, `src/main.rs`, `src/process/`, `src/bound_child/`, `src/pty/unix.rs`, the Markdown parser and its assets, the plugin API with the limits of Lua and workers, `pair/src/lib.rs`, `mobile/core/src/lib.rs` and `research/display/gnome.py`. In part: `src/session.rs`, `src/commands.rs`, `src/commands/terminal.rs`, `src/pty/windows.rs`, the Codex and ACP helpers, `worker/adapters.rs`, and `image.rs`, `markdown.rs` and `blocks.rs` of the views |
| Models | One Claude Opus 5.6 reviewer |
| Not reviewed | `worker/rich/`, `worker/agent.rs`, `markdown/flow.rs`, `pair/src/tunnel.rs`, `src/screen/`, the Claude helper, the phone apps, other experiments, the window tests, the vendored GPUI code, drawing libraries, translations, the packaging scripts for Windows and the file watcher for macOS. Nothing was built or run |
| Findings | 1 P0, 2 P1, 2 P2, all from reading the code. On Windows, the end of a Codex or ACP helper also ended programs with windows that the agent had opened. A cmd or Git Bash tab counted as idle while a built-in command ran. Drawing a picture had no limit for its memory, pairing handled one connection at a time, and a GNOME test script did not check for an empty home folder. |
| Outcome | Fixed in `6be7569e`, `4f2b14b0`, `7f7bc9be`, `c5e0d20d` and `81297204`, each read by a later review. New tests on Windows failed before the first fix, as intended. |

### 2026-12-24 · Translations new since dev.8

| | |
|---|---|
| Code read | New and changed texts from `v1.0.0-alpha.0.dev.8` to `52a02e1d`: 263 to 267 desktop strings in each of 41 languages, 25 website texts in five languages and the changed lines of `README.zh.md` |
| Models | One Claude Opus 5.6 reviewer, no native speakers |
| Not reviewed | Strings that did not change, the Android, iOS and Windows catalogs and the other documentation. Traditional Chinese was only looked through as generated output. No string was seen in a window, and neither the window tests nor the website tests ran |
| Findings | 244 desktop strings in 34 languages and one website text. In Hindi, an agent permission said that agents may remove tabs and panes instead of move them. "Resume" read as "Restart" in Korean, and "Downloaded from" as "Download location" in Hungarian. Catalan, Romanian, German and Estonian mixed formal and informal address. Many languages had two words for pane, tab, file, folder, host or plugin. |
| Outcome | All corrected in `7d911594`, and Traditional Chinese generated again. Scripts found no missing placeholder and no space between CJK and Latin text in the new desktop strings. The corrections were not reviewed again. Some older strings still use the less common form of address. |

### 2026-12-24 · Index of conversations, small alpha.1 changes and restart fixes

| | |
|---|---|
| Code read | `43353d7f` and `74b6dc65` for the index, `093cc303` to `fba5eb5d` for the small changes, `093cc303` for the restart fixes |
| Models | One Claude Opus 5.6 reviewer |
| Not reviewed | CI results, the Windows packaging scripts, the service side of the restart, the rest of the vendored GPUI code, Fcitx5 itself, the Kitty mark table and the benchmark numbers. Nothing was built or run |
| Findings | No P0, 2 P1, 4 P2, all from reading the code. A transcript with many broken lines could use unbounded memory while it was indexed. With Fcitx5 on Wayland, a program that asked for key releases never got the last one of a held key. A full index could stay unusable after an update, the first results waited for the whole transcript, a same-length edit could go unnoticed, and opening **Find in conversation** already wrote the index. |
| Outcome | The commit that adds this entry fixes the findings on the index. Broken lines no longer add up, and every record counts toward the limit. Files of other versions are removed, and the most recent transcripts keep their index when space runs out. A search reads new transcripts directly, and a thread indexes them afterwards without being stopped by typing. The indexed part is checked in full before new text is added. Until 256 KB of new text follow, a same-length edit can still go unnoticed, so the guide says to remove the index after redacting a transcript. An empty query leaves the index alone. New tests cover these cases and pass on Linux. The desktop, Windows and macOS runs were still open. The held key was fixed separately, as was `restart.rs`. Nobody has reviewed these fixes again. |

### 2026-12-24 · Live settings and restart

| | |
|---|---|
| Code read | `feature/live-reload` from `beaf4b84` to `ebf75dd1` |
| Models | One Claude Opus 5.6 reviewer |
| Not reviewed | Translations, the generated command list, `README.zh.md`, most of the macOS file watcher, real package updates and real older services |
| Findings | 1 P0, 3 P1, 11 P2, all from reading the code. A command could open the restart dialog with the keyboard in it, so keys meant for a shell could end every session. `--yes` confirmed sessions that nobody had seen, copies from Nix or an AppImage restarted the same version, and a double click started two programs. |
| Outcome | The author fixed all of them in the commit that adds this entry. A command now shows a card that never takes the focus, `--yes` needs the value of the list, fixed copies refuse with the right steps and only one restart runs at a time. New window tests cover the card, the list and the refusals. The same reviewer read the fixes and the Windows parts, confirmed the P0 fix and found 1 new P1, a canceled command that blocked later restarts, and 3 P2: programs that start during the handover, a deleted settings file and the `--yes` value in PowerShell. These were fixed afterwards without another review. |

### 2026-12-24 · Inbox, Chat selection, typed paths and the Homebrew job

| | |
|---|---|
| Code read | Changes from `90f90cef` to `780c4492` |
| Models | One Claude Opus 5.6 reviewer at medium effort |
| Read as a diff | All six commits, with the surrounding code in `board.rs`, `chat_view.rs`, `navigation.rs`, `control/git.rs`, `activity.rs` and the release workflows |
| Not reviewed | CI results, the desktop tests beyond the changed parts, real signing and tap updates. Nothing was built or run. |
| Findings | No P0, 1 P1, 3 P2, all from reading the code. A failed Homebrew update failed the release run, which skipped the website deployment and the installer checks. |
| Outcome | All fixed in the commit that adds this entry. A failed Homebrew update now shows as an error without stopping the website. A result that a request of a subagent covered appears after the answer. A plain message no longer replaces an unread result. A Git view stays in a folder that the command names. |

### 2026-12-24 · Merged branches and administrator rights on Windows

| | |
|---|---|
| Code read | `integrate/beta` from `3d913366` to `8aad3043`, each squashed commit compared with its source branch, and `59101452` in full |
| Models | One Claude Opus 5.6 reviewer at medium effort |
| Not reviewed | The branches themselves again, vendored GPUI code, translation quality and the merges before `3d913366`. Nothing was built or run |
| Findings | No P0, 2 P1, 4 P2, all from reading the code |
| Outcome | The author fixed all six in `feature/win-review`. PowerShell marks carry a key and need PSReadLine. The check for administrator rights also covers logins without a linked token, and new Windows tests change the settings of the runner to see it refuse. Setup says at once why it cannot end sessions. The guides describe `sudo`, SSH and hidden input on Windows. The fixes were not reviewed. |

### 2026-12-24 · Shell marks, notifications of programs and the pixel mouse

| | |
|---|---|
| Code read | `feature/shell-marks` from `066369d2`, before the fixes in `a61c2d37` and `e5e967a8` |
| Models | One Claude Opus 5.6 reviewer at high effort |
| Findings | 8 |
| Outcome | The author fixed all of them or corrected the guide. Marks now carry a key for each shell, and a report about a notification never goes to an interactive shell. The merge into `integrate/beta` was not reviewed. |

### 2026-12-24 · Keyboard shortcuts and permission questions by keyboard

| | |
|---|---|
| Code read | `feature/keys` at `094ec6fe` |
| Models | One Claude Opus 5.6 reviewer at high effort |
| Findings | 5, one of them serious. The rightmost button of the permission question had become **Always allow**. |
| Outcome | The author fixed all of them in `35c91a28`. The rightmost button is **Allow once** again. The merge into `integrate/beta` was not reviewed. |

### 2026-12-24 · Pictures in the terminal

| | |
|---|---|
| Code read | `feature/graphics` from `066369d2`, before the fixes in `89847832` |
| Models | One Claude Opus 5.6 reviewer at high effort |
| Findings | 3 |
| Outcome | The author fixed all three in `89847832`, which limits the work and memory for pictures and keeps pictures that a program sends ahead. The merge into `integrate/beta` was not reviewed. |

### 2026-12-24 · Screen readers

| | |
|---|---|
| Code read | `feature/assistive` from `066369d2`, before the fixes in `226383d4` |
| Models | One Claude Opus 5.6 reviewer at high effort |
| Findings | 7 |
| Outcome | The author fixed all of them in `226383d4`. The new Chat and echo tests fail with the older programs. Nobody has tried Orca on a real desktop yet. The merge into `integrate/beta` was not reviewed. |

### 2026-12-24 · Tab colors, copies and closed tabs

| | |
|---|---|
| Code read | `feature/tab-tools` from `066369d2`, before the fixes in `5ad68ff2` |
| Models | One Claude Opus 5.6 reviewer at high effort |
| Findings | 7, two of them serious. A closed tab kept its SSH connection, and an agent that the user had quit came back. |
| Outcome | The author fixed all of them in `5ad68ff2`. Two extended desktop tests failed as reported with the older programs. The branch was merged as one commit. Its link to agents that run as their original program was added during the merge and not reviewed. |

### 2026-12-24 · The last changes before alpha.1

| | |
|---|---|
| Code read | Changes from `47eb0c8e` to `90f90cef`: the token for agents, `gladterm open` during a stop, drags over text, the website demo, signing and Homebrew |
| Models | One Claude Opus 5.6 reviewer at high effort. Claude Opus 5.6 coordinated and read the release workflows and scripts. |
| Not reviewed | Translations, `tests/macos-icon.sh`, parts of the update tests, real notarization and Apple silicon |
| Findings | No P0 or P1, 6 P2, all from reading the code. |
| Outcome | A failed update of the Homebrew tap is now visible, and the macOS guide explains the change from a disk image to Homebrew. Open: the tap must exist before the release, the signing identity should arrive after the build, narrow demo tabs can overlap (fixed in `c08e46c3`), and Fedora with zypper gets the openSUSE command (fixed in `59e257c9`). |

The later fix `a2d78d1a` for selections in Chat was not part of this review.

### 2026-12-23 · Chat replay, stability and dropped files

| | |
|---|---|
| Code read | `feature/chat-replay` at `90478e34` and `feature/stability` at `f349a928`, both from `066369d2`, and `feature/drop-files` at `9ca713c8` |
| Models | Two Claude Opus 5.6 reviewers at medium effort, one for each of the first two branches. Claude Opus 5.6 coordinated and read the dropped files, the corrections of the Chat findings and most of the corrected session start. |
| Not reviewed | Translations, the full recordings of conversations and parts of the new tests |
| Findings | No P0, 3 P1, 15 P2, all from reading the code. Chat refused messages after **Esc** or a failed Codex turn, and during a first Claude turn that a notice started. A new program could run before the service knew its session and so skip a permission question. |
| Outcome | The authors checked and answered all findings in `51c76f6d` and `deb6480c`. The service again starts and registers a session in one step. |

### 2026-12-23 · Trust boundaries

| | |
|---|---|
| Code read | `066369d2`, then the fixes on `feature/security` |
| Models | One Claude Opus 5.6 reviewer at medium effort. Claude Opus 5.6 coordinated and read the changes to the terminal state. |
| Read in full or in large part | Session control and ownership, permission questions, clipboard, terminal replies, imports of themes and icons, previews, Git calls, SSH and pairing, update check, workflows, Lua adapters, `gladterm-codex`, file transfer, packaging scripts and the changes to vendored code |
| Not reviewed | Running on macOS, real pairing and SSH, Git 2.54 and upstream GPUI code |
| Findings | 2 P1 and 6 P2. Thousands of terminal queries ended a session. The large icon view drew a local file that an imported icon theme named. Output below fixed rows could drop the connection of a window that was scrolled back. Change reports from a remote host had no size limit. Invisible direction characters were not marked. Three P2 findings concerned a lost byte after a split character, picture positions on the alternate screen and workflow secrets. |
| Outcome | All fixed on the same branch. The two P1 findings and the lost connection were reproduced on dev.8. A test with random broken output and a fixed seed was added. [The guide for an outside reviewer](security-review.md) lists the boundaries and tests. Previews still run without a system sandbox. |

### 2026-12-23 · The last commits and the release workflow

| | |
|---|---|
| Code read | Changes from `2f08586d` to `5c1f26fe`. The release path: `preview.yml`, `macos-package.yml`, `macos.yml`, `installers.yml`, `site.yml`, `scripts/package-macos.sh` and `scripts/version.py`. |
| Models | Claude Opus 5.6 at medium effort, one reviewer. |
| Not reviewed | Release notes of dev.7 and earlier, `ci.yml` and `docs/linux-release.md` were only sampled. |
| Findings | No P0 or P1, 2 P2. The publishing scripts ran locally with a stand-in for `gh`. |
| Outcome | A rerun now accepts a release that GitHub created although the reply was lost (`9e246390`). |

- Two fixes from a check of the candidate on GNOME with Wayland came later (`9bdfe66d`, `659a4b78`). The coordinator read them. The new script `research/display/gnome.py` was not reviewed.
- A failed macOS package keeps the Linux files of the same tag from being published. This is intended.
- `CONTRIBUTING.md` told maintainers to rerun every failed release. It now says that this helps only with failures outside the code.

### 2026-12-23 · The macOS port and the command line together

| | |
|---|---|
| Code read | The merge `43553079`, the later merge `2f08586d` and the new commits up to it: fixes from the first real window tests and the action for a new window. |
| Models | Claude Opus 5.6 at medium effort, one reviewer. |
| Not reviewed | Code that merged without a conflict, apart from selected files. Most changed window tests. |
| Findings | No P0 or P1, 3 P2. All come from reading the code. |
| Outcome | Fixed: macOS keys in `gladterm shortcut` (`31a4592c`), resuming with `--socket` (`e6e8f62f`) and muting a pane that nobody named (`852baf5f`). Clippy passes on Linux. The changed unit and window tests had not run when this entry was written. |

An agent of another GladTerm service counts as the user, as the guide says. From a terminal that no window shows, it now reaches the only window without `--window`.

### 2026-12-23 · The macOS port

| | |
|---|---|
| Code read | Changes from `d4f33027` to `e04d7aca` on the macOS branch. |
| Models | Claude Opus 5.6 at medium effort: one reviewer for the interface, one for the platform code. Claude Opus 5.6 coordinated and merged. |
| Not reviewed | `src/process/linux.rs`, `src/bound_child/linux.rs`, the rest of `src/`, the tests of the file index and `Cargo.lock`. |
| Findings | No P0, 2 P1 and 11 P2. All come from reading the code. |
| Outcome | All were fixed in the commits below. When this entry was written, no Mac had run the fixed code. |

- **P1, output of short programs:** macOS dropped the last output of a program that ended while it was being started (`2e1f6e0c`).
- **P1, watching files:** a stream of file events could be freed while its callback ran (`0c15893f`).
- **P2, platform:** programs deleted by an update of Claude Code (`2eca0eb1`), downloads from iCloud during a search (`84aab701`) and saving a file that another app may open (`856cb2d8`).
- **P2, interface and packaging:** key names in texts, shortcuts of the views, the language of the menu bar, deleting words and incomplete signing secrets (`45da47c2`, `8095300c`, `8d27693c`, `4400a4fc`, `c8fa79b5`).

Open points:

- Activity in `~/Library` can wake the desktop up to 20 times per second.
- Shortcuts with Option on a German keyboard and Chinese input with Option were not tried on a Mac.

### 2026-12-23 · The command line, moves in Files and resuming

| | |
|---|---|
| Code read | Changes from `d4f33027` to `37fa3245`, that is the whole new command line. For Files, changes from `4e0ac5e5` to `d4f33027`. For resuming agent conversations, `aa93bfbd` and the commits after `35080d82` that no other entry names. |
| Models | Claude Opus 5.6 at medium effort: six reviewers, one for each area below. Claude Opus 5.6 coordinated and merged. |
| Read in full | See the list below. |
| Not reviewed | Translation quality. `close/background.rs`, `docks/follow.rs`, `mcp.rs`, `launch.rs`, `mobile.rs` and `share.rs`. Most changes of older desktop tests. |
| Findings | No P0, 23 P1 and more than 50 P2. All come from reading the code. |
| Outcome | All P1 and most P2 findings were fixed. Clippy passed for the desktop and the service, and so did 80 unit tests of the control package. The window tests of the command line had not run when this entry was written. |

Areas and what was read in full:

- **Core:** the catalog, parsing, help, dispatch in the program, service and window, and the groups window, tab, host, plugin, update, status and skill on all layers.
- **Permissions:** the rules, the questions, how a caller is recognized as an agent, and the level of every command. The handlers of agent, editor, git, theme and icons were read by the reviewers of those areas.
- **Terminal and events:** the terminal, events and notification groups, rows and marks of the screen, and the shared encoding of keys and pastes, which was compared case by case with the old one. Sessions and the service were read as a diff.
- **Panes, docks and layouts:** the three groups on all layers, placement, docks, workspace and saved layout files.
- **Files, Editor and Git:** the three groups, file operations, drops and Undo.
- **Settings, search and agents:** the groups agent, settings, shortcut, theme, icons, search and screenshot, and the guarded write to an agent. Preferences, history and the vendored renderer were read as a diff.

The most important P1 findings:

- An agent that ran behind a script or in a terminal it had started could count as the user.
- A failed permission check counted as a permission for older commands.
- `pane close --discard`, exports of settings and screenshots with `--replace` went around a question.
- `plugin install` read the file again after the answer.
- The question did not name the tab, pane or session.
- A reused session number, or a pane of another service, could send input to the wrong terminal.
- Two messages to one agent could be written before it had read the first one.
- A confirmation in Files waited forever if a command changed files in the same pane.
- Pane commands could move tabs while a tab menu was open, so that it closed the wrong one.
- After `gladterm events` ended, the window kept comparing its layout.
- `agent installed` printed keys from the arguments of agents.
- Two ways to resume a conversation that another program still had open.

Known and not fixed:

- The permission rules are no boundary against a hostile program of the same user. Programs of one GladTerm service count as the user in another. The [guide](cli.md) says so.
- `terminal run` cannot see text that someone typed at the prompt if the cursor stands at its start.
- `terminal new --wait --close` leaves the session if the caller stops waiting.
- A program that starts in the instant between the idle check and the end of a session is ended.
- A preview from Files can bring a hidden Editor of another window to the front.
- An ACP adapter with another name than its program is found only by the conversation ID in a command line.

### 2026-12-23 · Everything for alpha.1 before the new CLI

| | |
|---|---|
| Code read | Changes from `76b17cd` to `01102a4d`. For the Files icon, list and detail views, changes from `8346e056` to `f74e4bce`. |
| Models | Claude Opus 5.6 at medium effort: seven reviewers, one for each area below. Claude Opus 5.6 coordinated. |
| Read in full | See the list below. |
| Not reviewed | Translation quality, artwork, lock files, upstream crates and usvg. The new CLI and the macOS desktop, which were not finished. |
| Findings | No P0, 12 P1 and 52 P2. Reproduced: the crash by the keyboard sequence, the pile-up of combining marks and long titles, the crash by a theme file, three other theme faults and the failed installation from source. All others come from reading the code. |
| Outcome | All P1 and most P2 findings were fixed. Clippy passed for the desktop and the service. Unit tests of the terminal screen, agents, rules, resume and themes passed. The desktop tests had not run when this entry was written. |

Areas and what was read in full:

- **Service:** agent status and rules, activity, resume, sessions, startup, processes and the Codex launcher. The terminal screen was read as a diff.
- **Chat:** resume, saved layout, transcripts, history and agent events. `chat.rs`, `chat_view.rs` and the worker were read as a diff.
- **Search and Sessions:** the search window, Find and the project panel. The palette, the panel, Sessions and the launcher were read as a diff.
- **Pictures:** the picture editor and document handling.
- **Themes, settings and updates:** themes, all import and export formats, file icons, fonts and the update check. Preferences and Settings were read as a diff.
- **Windows, scripts and workflows:** window and dialog handling, installation and packaging scripts, workflows. The remaining desktop code was read as a diff.
- **Files views:** all new files of the icon, list and detail views, previews and file operations.

An eighth reviewer then read the remaining changed files, all changed desktop tests and the fixes from `01102a4d` to `35080d82`. It found one P2, a test that could write to the real home directory, and no fault in the fixes. Chinese documentation and translations remain unread.

The P1 findings:

- A short sequence for the keyboard mode, repeated 4,097 times, ended a terminal session. The fault is older than `76b17cd`.
- A combining mark with a large repeat count could exhaust the memory of the service. Also older than `76b17cd`.
- One damaged row in a transcript stopped Chat for a Claude Code started directly.
- A control character in a task summary stopped Chat.
- Changing the query during a jump could end the desktop process.
- Closing a pane after its title was clicked in Find could do the same.
- A theme file with deeply nested brackets ended the desktop process.
- A failed load of the picture editor dropped unsaved hex edits.
- Installation from a source checkout failed because two licenses had the same file name.
- With a filter in Files, **Select all** and **Delete** also took hidden files inside matching folders.
- Files on an unresponsive server blocked more background threads with every redraw. A second fault let a sort by file facts wait forever.

Known and not fixed:

- An import of a very large theme package runs on the UI thread and can pause the window.
- Printed combining marks have no limit per cell. Filling the memory takes gigabytes of output.
- Saved messages of several megabytes are laid out as one item.
- Two separate GladTerm processes that check at the same instant could both continue one conversation.
- A prompt with several lines is shown as one line in Chat for a Claude Code started directly.
- Picture text with characters that no installed font has can take seconds to lay out.

### 2026-12-22 · Tools menu, screenshots, pane menus and Markdown preview

| | |
|---|---|
| Code read | Changes from `3fba18d` to `76b17cd`, only the features named above |
| Models | Two Claude Opus 5.6 reviewers at medium effort, one for Markdown and one for the rest |
| Read in full | `views/markdown*`, `capture.rs`, `grid/capture.rs`, `views/{capture,dropdown,outline}.rs`, `platform/{portal,screencast,stitch,files}.rs`, `tabs/{tools,notice,scroll_shot}.rs`, `button.rs`, `context_menu.rs` |
| Read as a diff | The callers of this code in `tabs/` and `views/` |
| Not reviewed | The diagram and formula crates, the stitching unit tests and the new desktop tests |
| Findings | 6 P1 and about 13 P2, all from reading the code. A few words of Markdown, such as `www.` alone, ended the desktop process. A screen share could outlive the window that started it. |
| Outcome | Findings were fixed in the same commits, except that quitting during an export can leave a hidden partial file. The parser faults were reproduced before and after the fix. Early release of a screen share by its window, cancellation of parsing and cache pruning were only read. Not tested with real GNOME portals. |

### 2026-12-22 · Everything since the previous review

| | |
|---|---|
| Code read | Changes from `3fba18d` to `76b17cd`, compared with `02d5c68` |
| Models | Claude Opus 5.6 at medium effort: ten reviewers with separate file lists, then two who reviewed the fixes. Claude Opus 5.6 coordinated. |
| Read in full | The daemon, CLI, adapters, desktop, pairing, tests, benchmarks, website code, scripts, workflows and mobile app sources, including the older code around each change. Research experiments, examples and the plugin API, which the previous review had skipped. |
| Read as a diff | GladTerm's changes to the vendored GPUI crates. Mobile build files and translated strings. |
| Not reviewed | Upstream GPUI code, translation quality, lock files and artwork. Theme and website text tables were checked by script. |
| Findings | 4 P0, 16 P1, about 75 P2. The Bash and `settings.json` P0s were reproduced. Most others came from reading the code. The review of the fixes found 11 more minor problems, four of them introduced by the fixes. |
| Outcome | All P0 and P1 findings and most P2 findings were fixed in the same commits. Unit tests, daemon tests and the Linux X11 desktop tests passed afterwards, except `bash_resize.py`, which also fails on `3fba18d` because the system Bash 5.3.9 sends extra backspaces after a resize. SSH, Wayland input method, macOS and Windows tests were not run. |

The P0 findings:

- Changing the terminal folder from Files could run a Bash command still waiting at a continuation prompt.
- Confirming **Discard** could drop unsaved edits from a different document.
- Saving Settings could overwrite a `settings.json` that had changed or become unreadable.
- Automation could move the keyboard from an open dialog to the terminal.

### 2026-12-17 · First full review

| | |
|---|---|
| Code read | `02d5c68` |
| Models | Claude Opus 5.5, with a second pass by Claude Opus at high effort on concurrency, file safety and session state. Claude Fable checked two questions. |
| Read in full | Nearly all daemon, desktop, adapter, mobile and GTK client source. |
| Not reviewed | Most research experiments, `native-ui/examples`, the plugin API and upstream GPUI code. Benchmarks and the bodies of many desktop tests were only sampled. |
| Outcome | Three release blockers and most other findings were fixed the same day. |
