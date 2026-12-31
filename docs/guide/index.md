# Index file names and contents

Open **Settings → Search** (**Ctrl+9** in Settings) to choose which folders to index. GladTerm lists mounted local filesystems. It scans only folders you choose.

1. Select a disk or partition, use **Add folder…** (**Alt+O**), or copy an absolute path and press **Ctrl+V**. Use **F5** to refresh the list after mounting a drive.
2. Select **File names** (**Alt+1**) or **File contents** (**Alt+2**). The indexes are independent. Choose **Build index** (**Alt+B**). For a content index, check the folder and privacy warning. Click **Build index**, or press **Tab** and **Enter**. **Esc** declines.
3. To cover the whole computer, repeat for each local filesystem you want to search. Indexing `/` does not cross into a separate mount such as `/home`. A full disk can take a long time to scan.
4. Press **Ctrl+Alt+F** to open **File**, then choose **All indexed folders** (**Alt+A**). A single query searches names across selected roots and text in folders with a content index. Choose **Search filenames only** (**Alt+1**) to skip text. A folder you added yourself is searched even if a parent folder’s ignore rules skip it. Select a result and press **Enter** to open it. **Ctrl+Shift+C** copies the path. To replace text, select a single folder and turn off **Search filenames only**.

To exclude a folder in Settings, choose **Exclude folder…** (**Alt+E**) or paste its absolute path with **Alt+V**. Changing an exclusion removes affected indexes and rebuilds any containing folders. If you cancel that rebuild or a folder cannot be rebuilt, build the missing indexes again. Removing an exclusion does not automatically add a deleted root back to the list.

Automatic updates are optional. Press **Alt+A** in **Settings → Search** to toggle them. While the app is running, the first low-priority check starts after 30 seconds. Subsequent checks start five minutes after the last pass. Only existing indexes are refreshed. You can also rebuild an index manually.

## Search one folder

Click the path in **File** or press **Ctrl+L** to type a folder or [choose one from the menu](workspace.md#search-a-project). Live search is the default. **Search index** (**Alt+X**) uses a saved index. **Build index** (**Alt+B**) and **Delete index** (**Alt+D**) apply to the name index when **Search filenames only** is checked and the content index otherwise. Building indexes the whole selected folder regardless of the current query or file pattern.

Use **Cancel** to stop a build. Closing the search window or changing folders cancels its pending build. Canceling a manual rebuild leaves the previous index intact. Indexes survive an app restart.

## File contents

Search for literal text such as `load_config` or `窗口`. **Indexed** means GladTerm used the content index to rule out unchanged files that cannot contain the text. It still walks the directory tree, checks metadata and searches possible matches in the current files. New and changed files and unsaved editor text are searched directly. For files open in segments, File search reads the saved file on disk. Save the current segment first to include its edits. Rebuild the index to speed up searches after many files change.

**Live** means GladTerm searched without the index. This happens for regular expressions, searches that include hidden or ignored files, and terms too short to filter on three adjacent UTF-8 bytes, such as `ab`. A single Chinese character can be enough. Files that cannot benefit from the filter, including UTF-16 files, are searched directly. A missing or unreadable index also falls back to live search. Searching never creates a missing index.

## File names

Enter a filename, a pattern such as `*.rs` or part of a relative path such as `src/editor`. Each indexed search checks the saved folder list for directory changes and updates to ignore rules. If you rename a file inside `src`, GladTerm rescans the changed branch and copies the other saved names into a replacement list. Editing only the text inside a file leaves the list unchanged. A change at the selected root, to an inherited ignore rule or to a list with skipped entries can require a full scan.

GladTerm tries to refresh once per query. When the list is missing, unreadable, busy or changing too quickly, the search window reports **Live** and searches directly. Including hidden or ignored files also runs a live search. Use **Build index** to force a fresh scan. Folders you cannot open are counted as skipped. If there are skipped entries, check folder permissions or choose a smaller folder.

## Privacy and removal

Both indexes save the selected folder and validation metadata in private, unencrypted files. The name index also stores relative paths and file or directory flags. The content index stores fingerprints of file metadata and short byte sequences. These can reveal clues about private text. Neither index stores file bodies, search terms or unsaved edits. Choose a narrow scope if your files are sensitive.

The indexers skip hidden and ignored entries, symbolic links, mounted subtrees, virtual filesystems and sensitive folders such as `.ssh`, `.gnupg`, `credentials` and `keyrings`. These exclusions apply to building an index. Live searches still follow the selected search options.

Use **Delete index** (**Alt+D**) with the original folder and scope to remove its index. This leaves your files and the other index untouched. The standard Linux profile keeps both directories under `$XDG_STATE_HOME/gladterm/` (by default `~/.local/state/gladterm/`).

| Scope | Directory | Limit per selected folder |
|---|---|---|
| File names | `name-index/` | 256 MiB |
| File contents | `content-index/` | 1 GiB or 4,194,304 fingerprints, whichever comes first |

Searches of saved AI conversations keep [their own index](../agents.md#the-local-index-of-conversations), which does contain text.

A rebuild temporarily needs room for a second copy. If the limit is reached, choose a smaller folder or search live. To clear all indexes of one type for a profile, close GladTerm and remove just that type's directory.
