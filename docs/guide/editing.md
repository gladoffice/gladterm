# Editing a draft

[Guide](README.md) · [Chat](terminal.md#chat)

In a Chat draft, press **Ctrl+Z** to undo and **Ctrl+Shift+Z** or **Ctrl+Y** to redo. These shortcuts edit the focused field. On the original terminal grid the running program still receives its usual keys.

- **Ctrl+Left** and **Ctrl+Right** move by word in every text field and in Editor. Hold Shift to select. **Ctrl+Backspace** and **Ctrl+Delete** delete a word, at every caret. Chinese and Japanese text moves by words from a dictionary.
- A burst of typing counts as one edit. Moving the caret or pausing for a second starts another. A paste, a cut, a template or a committed input method suggestion takes one step to undo.
- Undo restores the previous selection. Type over it to replace that text. Making a new edit discards the redo steps.
- **Ctrl+S** saves a draft in this tab. **Ctrl+R** opens the search field. Use **Esc** or **×** to return to the original draft. After choosing a result, press **Ctrl+Z** to recover the draft it replaced.

Each field keeps up to 128 edits and 1 MiB of changed text in memory. An edit larger than that clears the undo history. When Chat clears a sent message, its undo history goes with it. Use **Ctrl+R** to look for saved messages. Undo never recalls a message from the running program.

## Multiple selections in the file editor

- Press **Ctrl+D** to select the word at the caret. Press it again to add the next exact occurrence. You can also select a fragment first. **Ctrl+Shift+L** selects every occurrence of the current word or single-line selection, up to 10,000. Use **Replace all** for more.
- For a pattern, open **Find** with **Ctrl+F**, enter the query and press **Alt+Enter**. This selects all matches and returns focus to the editor. The search honors case, whole words, regular expressions and the current search scope.
- **Alt+click** adds or removes a caret. Type, paste, press Enter or delete at every caret. Copy and Cut join selected fragments in document order with a newline.
- **Esc** drops the extra selections. **Ctrl+Z** undoes a batch together.

## Fold code in the file editor

Move the pointer over the editor to see arrows beside line numbers. Click a down arrow to hide the lines that belong to that line. Click the right arrow or the three dots after the folded line to show them again. The tooltip of the dots tells how many lines are hidden. A nested block stays folded when you reopen its parent.

| Action | Linux and Windows | macOS |
| --- | --- | --- |
| Fold the block around the caret. Again folds the one around that. | Ctrl+Shift+[ | Cmd+Option+[ |
| Unfold the block at the caret | Ctrl+Shift+] | Cmd+Option+] |

**Fold all**, **Unfold all** and **Fold to level 1** to **3** have no keys at first. Find them in the command palette or under **Folding** in the context menu of the text, or [assign keys](configuration.md#keyboard-shortcuts) to them. The keys work only while the text has the focus. In a terminal they go to the program. If your keyboard layout has no bracket keys, choose others.

Folding works without a language server:

- **Markdown** folds each heading up to the next heading of the same or a higher level. Fenced code, front matter, comments and indented list items fold too. **Fold to level 2** shows the headings of the levels 1 and 2. This also applies when you choose Markdown as the language of another file.
- **Other files** fold by indentation. Blank lines inside a block fold with it. A closing brace aligned with the header stays visible. `#region` to `#endregion` and `/* */` comments over several lines fold as well. A line that ends with an open bracket folds up to its closing bracket, even if some lines between them have less indentation. **Fold to level 2** folds the blocks inside the outermost ones.

Up and Down skip hidden lines. Selecting across a folded block includes its contents when you copy, replace or delete the selection.

Find and Go to Line open a block when the caret moves inside it. Editing a header or a hidden line opens its block. Other folds stay when you type, undo, redo, save or edit in another view, and when the file changes on disk. **Discard** and loading the file again open all blocks. At a fold boundary, Delete or Backspace reveals the hidden line break before you can remove it. Several edits at once can open the blocks between them. Folding is local to this view, ends when you close the file and never changes the saved text.

From the command line, use `gladterm editor fold` and `gladterm editor unfold` with a line number or `--all`, or `gladterm editor fold --level 2`.
