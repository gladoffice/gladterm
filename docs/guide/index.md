# Index file names and contents

Use a local index when you often search the same large folder. Search starts in live mode. GladTerm creates an index only on request, and there is no background indexing service.

1. Press **Ctrl+Alt+F**. Choose **File names** (**Alt+1**) for paths or **File contents** (**Alt+2**) for text. Each has a separate index.
2. Press **Ctrl+L**, enter a local folder and press **Enter**. Choose `/` to cover the root filesystem. To include a separate mount such as `/home`, select that folder and build a separate index. A whole filesystem can take a long time to scan.
3. Choose **Build index** (**Alt+B**). For file contents, check the folder and privacy warning, then click **Build index** or press **Y**. Press **Esc** to decline. The build covers the whole selected folder regardless of the current search text and file pattern.
4. After the build, **Search index** turns on. Enter a query, select a result and press **Enter** to open it. **Ctrl+Shift+C** copies the file path.

Use **Cancel** to stop a build. Closing the panel, switching search scopes or changing folders also cancels it. A canceled or failed rebuild leaves the previous index intact. Indexes survive an app restart. When you return to the same folder and scope, turn on **Search index** (**Alt+X**) to use an existing index. Turn it off to search live.

## File contents

Search for literal text such as `load_config` or `窗口`. **Indexed** means GladTerm used the content index to rule out unchanged files that cannot contain the text. It still walks the directory tree, checks metadata and searches possible matches in the current files. New and changed files and unsaved editor text are searched directly. For files open in segments, project search reads the saved file on disk. Save the current segment first to include its edits. Rebuild the index to speed up searches after many files change.

**Live** means GladTerm searched without the index. This happens for regular expressions, searches that include hidden or ignored files, and terms too short to filter on three adjacent UTF-8 bytes, such as `ab`. A single Chinese character can be enough. Files that cannot benefit from the filter, including UTF-16 files, are searched directly. A missing or unreadable index also falls back to live search. Searching never creates a missing index.

## File names

Enter a filename, a pattern such as `*.rs` or part of a relative path such as `src/editor`. Each indexed search checks the saved folder list for directory changes and updates to ignore rules. If you rename a file inside `src`, GladTerm rescans the changed branch and copies the other saved names into a replacement list. Editing only the text inside a file leaves the list unchanged. A change at the selected root, to an inherited ignore rule or to a list with skipped entries can require a full scan.

GladTerm tries to refresh once per query. When the list is missing, unreadable, busy or changing too quickly, the panel reports **Live** and searches directly. Including hidden or ignored files also runs a live search. Use **Build index** to force a fresh scan. If there are skipped entries, check folder permissions or choose a smaller folder.

## Privacy and removal

Both indexes save the selected folder and validation metadata in private, unencrypted files. The name index also stores relative paths and file or directory flags. The content index stores fingerprints of file metadata and short byte sequences. These can reveal clues about private text. Neither index stores file bodies, search terms or unsaved edits. Choose a narrow scope if your files are sensitive.

The indexers skip hidden and ignored entries, symbolic links, mounted subtrees, virtual filesystems and sensitive folders such as `.ssh`, `.gnupg`, `credentials` and `keyrings`. These exclusions apply to building an index. Live searches still follow the selected search options.

Use **Delete index** (**Alt+D**) with the original folder and scope to remove its index. This leaves your files and the other index untouched. The standard Linux profile keeps both directories under `$XDG_STATE_HOME/gladterm/` (by default `~/.local/state/gladterm/`).

| Scope | Directory | Limit per selected folder |
|---|---|---|
| File names | `name-index/` | 256 MiB |
| File contents | `content-index/` | 1 GiB or 4,194,304 fingerprints, whichever comes first |

A rebuild temporarily needs room for a second copy. If the limit is reached, choose a smaller folder or search live. To clear all indexes of one type for a profile, close GladTerm and remove just that type's directory.
