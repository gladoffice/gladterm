# Editing a draft

[Guide](README.md) · [Reader and Chat](terminal.md#reader-and-chat)

In a Reader or Chat draft, press **Ctrl+Z** to undo and **Ctrl+Shift+Z** or **Ctrl+Y** to redo. These shortcuts edit the focused field. On the original terminal grid the running program still receives its usual keys.

- A burst of typing counts as one edit. Moving the caret or pausing for a second starts another. A paste, a cut, a template or a committed input method suggestion takes one step to undo.
- Undo restores the previous selection. Type over it to replace that text. Making a new edit discards the redo steps.
- **Ctrl+S** saves a draft in this tab. **Ctrl+R** opens the search field. Use **Esc** or **×** to return to the original draft. After choosing a result, press **Ctrl+Z** to recover the draft it replaced.

Each field keeps up to 128 edits and 1 MiB of changed text in memory. An edit larger than that clears the undo history. When Chat clears a sent message, its undo history goes with it. Use **Ctrl+R** to look for saved messages. Undo never recalls a message from the running program.
