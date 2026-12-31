# Try GladTerm with a screen reader in 20 minutes

Automated tests read the names, roles and announcements of the window, and [orca_speech.py](../native-ui/tests/orca_speech.py) compares the sentences of Orca. Only a person can say whether they are clear, come at the right time and are enough to work. This page is for that person. Use one computer per screen reader and do not look at the screen where you can avoid it.

## Before you start

1. Use a test account or an empty folder. Close windows with private content, because a screen reader speaks aloud.
2. Start the screen reader **before** GladTerm, with its default settings:
   - Orca on Linux: **Super+Alt+S** in GNOME. Note `orca --version` and whether the session is Wayland or X11.
   - VoiceOver on macOS: **Command+F5**.
   - NVDA on Windows: **Ctrl+Alt+N**.
3. Turn off spoken typing in VoiceOver and NVDA until minute 4: **VoiceOver Utility → Verbosity → Text → When typing text, speak: Nothing**, and **Speak typed characters** and **Speak typed words** in the keyboard settings of NVDA. Both speak keys themselves, also those of a password.
4. Start GladTerm and keep your hands on the keyboard. The keys below are those of Linux and Windows. On macOS use Command instead of Ctrl and Option instead of Alt, except where a step names another key.

## What to do

Write down each step as **good**, **unclear** or **fails**, with the words you heard. Every step should name what has the keyboard, say it once and let you go on with **Esc** or **Tab**.

| Minute | Do this | You should hear |
|---|---|---|
| 0 | Type `echo hello` and press **Enter**. Review the line above with the keys of your screen reader. | The output once. The review reads the same rows. |
| 1 | Run `seq 1 100000`, then press **Ctrl+C** (also Ctrl on macOS) or wait. | A few lines, not a flood. Typing works at once afterwards. |
| 2 | Run `sleep 5; echo hidden`, press **Ctrl+Shift+T** and wait ten seconds. Go back with **Ctrl+Tab** (also Ctrl on macOS). | The names of the tabs. Never "hidden" while you are in the other tab. |
| 3 | Run `read -s word` in Bash or Zsh, or `Read-Host -AsSecureString` in PowerShell. Type `banana` and press **Enter**. | No letter of the word. On Linux and macOS also a password field and nothing from the rows above. |
| 4 | Press **Ctrl+Shift+P**, hold **Down** for two seconds and let go. Type `split right` and press **Enter**. | The row where you stopped, then the new terminal. |
| 5 | Press **Ctrl+Shift+J** (not on Windows, where the menu is short). Move with the arrow keys and leave with **Esc**. | Each row. The terminal again after **Esc**. |
| 6 | Press **Ctrl+Alt+J** and move with **Tab** through the buttons at the top. Press the keys again for those of the pane. | A name for every button. |
| 7 | Press **Ctrl+Shift+B** for Files. Move through the tree, open the menu of a file with **Shift+F10** (**Command+Option+O** on macOS) and choose **Checksums…**. Tab to a **Copy** button. | The name and position of each file, and the value of the checksum. |
| 9 | Open a text file with **Enter**, type a word and press **Ctrl+Shift+W**. Move between the answers and choose **Cancel**. | The question with the name of the file, then each answer. Your word is still there. |
| 10 | Press **Ctrl+Shift+G** for Git in a folder with commits. Move through the history. | The subject and position of each commit. |
| 11 | Press **Ctrl+Alt+P** and search for `hello`. Move through the results. | The number or the text of results, and each row that you select. |
| 12 | Press **Ctrl+,** and walk through **Appearance** and **Terminal** with **Tab** until you are back at the start. Change one option. | Name, kind and state of every control. No control holds the keyboard. |
| 14 | Press **Ctrl+Shift+A** for Claude Code, or **Ctrl+Shift+D** for Codex (**Command+Shift+I** on macOS). If Terminal opens, press **F6** for Chat. Ask for a long answer. | The answer once, when it is complete. No single words before. |
| 16 | Ask the agent to run a command that needs permission. Go to **Settings** before it asks and wait. Return, press **Ctrl+Alt+G** and choose **Reject**. | Nothing about the command while you are in Settings. The question when you return, then each answer. |
| 17 | Ask for another long answer, press **Ctrl+Alt+J** and move to the tab of the agent while it works. | The name of the tab and that its agent works. |
| 18 | Press **Ctrl+Shift+M** for the notifications. If a plugin has buttons, press one. | Title, state, time and folder of each entry. A name for each button of the plugin. |
| 19 | With someone who sees the screen, repeat steps 6 and 12 with a light and a dark theme, and with high contrast in the system settings. | A ring around the control that you hear, clearly visible in each. |

## What to report

- Version of GladTerm, the system and the screen reader, and the engine in **Settings → Terminal**.
- Everything that was read twice, too late, too long or not at all, with the step.
- Any place where **Tab** or **Esc** did not get you out.
- **At once:** anything spoken from a password, a hidden tab or a question of another window. Use the private way in the [security policy](../SECURITY.md) and leave out the content itself.

## Known limits

Read [Use a screen reader](guide/terminal.md#use-a-screen-reader) first. Password prompts on Windows, over SSH and in tmux cannot be recognized, so the rows above them stay readable. Links in the preview of a Markdown file need the mouse, and the drawing area of the image editor has no description. Copying one row of a checksum table needs the mouse, but **Copy list** copies all of them.
