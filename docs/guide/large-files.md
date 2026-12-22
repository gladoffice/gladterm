# Edit a large text file

[Guide](README.md) · [Files and Editor](workspace.md) · [Editing](editing.md)

Open a UTF-8 text file larger than 64 MiB from **Files** or the **Editor** address bar. GladTerm loads one page of about 2 MiB at a time. The bar above the text shows the byte range on disk and the file size. A very long line can continue on another page.

- Use the single arrows or **Alt+Page Up** and **Alt+Page Down** to step one page at a time. The double arrows or **Alt+Home** and **Alt+End** open the first or last page. Click the position bar to jump to a different part of the file.
- Line numbers start at 1 on each page. **Go to line**, **Find**, **Replace all**, selections and undo apply only to the current page. Page changes clear undo history. **Copy path & line #** is unavailable because local line numbers do not identify file lines.
- Multiple Editor panes share the active page and its edits. Save or discard changes before switching pages. Opening a File search result loads the page containing the match. Locating a line near the end can take time because GladTerm counts newlines from the start. Project search uses the saved file on disk.
- **Ctrl+S** stages a replacement in the same folder and copies unedited ranges from disk. Allow enough space for another copy of the file. The editor checks for changes on disk before replacing the original. If the file changed or the save fails, your edits remain in the editor. Without edits, a file that changes on disk reloads at the same page.

Page editing keeps the original UTF-8 encoding, including any leading byte order mark. Convert a copy of a large file to UTF-8 before editing if it uses another encoding.
