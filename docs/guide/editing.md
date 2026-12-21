# Editing a draft

[Guide](README.md) · [Chat](terminal.md#chat)

In a Chat draft, press **Ctrl+Z** to undo and **Ctrl+Shift+Z** or **Ctrl+Y** to redo. These shortcuts edit the focused field. On the original terminal grid the running program still receives its usual keys.

- A burst of typing counts as one edit. Moving the caret or pausing for a second starts another. A paste, a cut, a template or a committed input method suggestion takes one step to undo.
- Undo restores the previous selection. Type over it to replace that text. Making a new edit discards the redo steps.
- **Ctrl+S** saves a draft in this tab. **Ctrl+R** opens the search field. Use **Esc** or **×** to return to the original draft. After choosing a result, press **Ctrl+Z** to recover the draft it replaced.

Each field keeps up to 128 edits and 1 MiB of changed text in memory. An edit larger than that clears the undo history. When Chat clears a sent message, its undo history goes with it. Use **Ctrl+R** to look for saved messages. Undo never recalls a message from the running program.

## Multiple selections in the file editor

- Press **Ctrl+D** to select the word at the caret. Press it again to add the next exact occurrence. You can also select a fragment first. **Ctrl+Shift+L** selects every occurrence of the current word or single-line selection.
- For a pattern, open **Find** with **Ctrl+F**, enter the query and press **Alt+Enter**. This selects all matches and returns focus to the editor. The search honors case, whole words, regular expressions and the current search scope.
- **Alt+click** adds or removes a caret. Type, paste, press Enter or delete at every caret. Copy and Cut join selected fragments in document order with a newline.
- **Esc** drops the extra selections. **Ctrl+Z** undoes a batch together.
