# Stage and commit local changes

[Guide](README.md) · [Inspect history and compare patches](workspace.md#inspect-git-changes)

Open **Git** with **Ctrl+Shift+G** and choose **Source Control**. Check the branch and repository path in the toolbar. Even if you opened a subfolder, this list covers the whole working tree, including files staged by another Git client.

| Section | Select a file to compare | Action |
|---|---|---|
| Staged changes | The last commit and the index | **Unstage file** keeps your working copy. |
| Changes | The index and the saved file on disk | **Stage file** stages the entire saved file, including a deletion. |
| Untracked files | An empty file and the new file | **Stage file** adds just this file to the index. |

A file can appear in both **Staged changes** and **Changes**. Select each entry to see which lines will be committed and which will stay on disk. Switch between unified and side-by-side views in the patch footer. Choose **Back** to return to the list.

1. Save any open edits you want to include. Click the plus next to each file to stage it. Click the minus to unstage a file.
2. Review **Staged changes**. Enter a commit message and choose **Commit staged**. Check the repository and message again before confirming. The commit includes the entire index. GladTerm leaves unstaged edits and untracked files alone and never pushes the commit.
3. Select **History** to inspect the new commit. After working in a terminal or a different client, use **Refresh** to reload the list.

If a file or the index changed since you reviewed it, refresh and check the new diff. A failed operation leaves the message available to edit. Use Git in the terminal for merge conflicts, ongoing rebases, signed commits, custom hooks or clean filters. The panel refuses writes when Git cannot return a complete, unambiguous change list.
