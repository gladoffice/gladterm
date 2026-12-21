# Search a saved list of filenames

Use this option when you search a large, mostly stable folder often. Project search starts in live mode. GladTerm creates an index only on request. There is no background indexing service.

1. Press **Ctrl+Alt+F**, then **Alt+1** for **File names**.
2. Press **Ctrl+L**, enter a local folder and press **Enter**. Choose `/` to cover the root filesystem. To include a separate mount such as `/home`, select that folder and build a separate index.
3. Choose **Build index** (**Alt+B**). It saves the names under the selected folder and turns on **Search index** for this panel. Close the panel with **Esc** to cancel a build in progress.
4. Type a filename, a pattern such as `*.rs` or part of a relative path such as `src/editor`. Select a result and press **Enter** to open it or **Ctrl+Shift+C** to copy its path.

The saved list survives an app restart. When you reopen search, select the same folder and turn on **Search index** (**Alt+X**) to use it again. Turn it off to read the filesystem directly.

## Keeping results current

Before showing indexed matches, GladTerm checks directory identities, change times and local ignore files. The panel reports **Live** if the list is missing, unreadable or has detected changes. Including hidden or ignored files also runs a live search. File contents and AI conversations always use their own searches.

A snapshot can miss changes during a search or changes to external ignore rules. Use **Build index** again to replace it. A canceled or failed rebuild leaves the previous list in place. If there are skipped entries, check folder permissions or choose a smaller folder.

## Privacy and removal

The index contains the selected folder, relative paths, file or directory flags and validation metadata. Paths can contain private information. It stores no file bodies or search terms. The indexer skips hidden and ignored entries, symbolic links, mounted subtrees, virtual filesystems and sensitive folders such as `.ssh`, `.gnupg`, `credentials` and `keyrings`. Choose a narrow scope if other names are sensitive.

Use **Delete index** (**Alt+D**) with the original folder path to remove that folder's saved list. This leaves your files untouched. Each list is limited to 256 MiB. A rebuild temporarily needs room for a second copy. If the limit is reached, choose a smaller folder or search live.

The standard Linux profile keeps private, unencrypted index files under `$XDG_STATE_HOME/gladterm/name-index/` (by default `~/.local/state/gladterm/name-index/`). To clear all saved lists for a profile, close GladTerm and remove just its `name-index` directory.
