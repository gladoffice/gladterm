# Replace text across files

Press **Ctrl+Alt+F** to open **File**. Click the path or press **Ctrl+L** to type a folder or [choose one from the menu](workspace.md#search-a-project). Enter the text to find and optionally narrow **File pattern** to a path such as `src/**/*.rs`.

**Replace** is available for a single folder with **Search filenames only** off. If needed, turn off **All indexed folders** with **Alt+A** and **Search filenames only** with **Alt+1**. Replacement changes matching text inside files. File and folder names stay the same.

1. Choose **Replace** (**Alt+E**). Enter the replacement text or leave the field empty to delete matches.
2. Choose **Preview changes** (**Ctrl+Enter**). Review each filename and line number. The old text appears in red with the new text below. Long lines show an excerpt. Each listed line includes all its matching occurrences. Press **Ctrl+Shift+C** to copy the review or **Esc** to go back without writing.
3. Choose **Replace all** (**Ctrl+Shift+Enter**) to save. Keep the report open until the operation finishes. Each file is saved separately. If one file fails, other files can still be saved.
4. Check the saved and skipped files. To revert successful saves, choose **Undo** (**Ctrl+Z**) before leaving the report. Leaving the report releases the original text. Undo skips files edited since the save.

For example, turn on **Regex** (**Alt+R**), find `item_(\d+)` and replace it with `row_$1`. The preview changes `item_17` to `row_17`. Use `$0` for the whole match, `${name}` for a named group and `$$` for a literal dollar sign. If a letter, digit or underscore follows a group, put the number in braces: `${1}_item`, because `$1_item` names a group called `1_item`. GladTerm refuses a reference to a group that the pattern does not have. With Regex off, replacement text is literal.

## Which files can change?

Only the reviewed local files can change. If the search hits its 2,000-result limit, narrow the folder, pattern or query first. The review uses up to 64 MiB for source snapshots and changed lines. Narrow the search if a file does not fit.

Save or discard unsaved editor changes first. GladTerm skips dirty documents, binary data, files outside the search folder, symbolic links, hard links and text that is not UTF-8. UTF-8 byte order marks and line endings are preserved. Line breaks in the replacement text use the line endings of each file. Files you do not own or cannot safely replace keep their original contents.

GladTerm rechecks unsaved edits and compares each disk file with the snapshot taken for the preview before saving or undoing. A conflict leaves the file alone. Review the error, refresh the search with **F5** and preview the remaining changes.
