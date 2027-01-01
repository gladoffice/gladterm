# Stage and commit local changes

[Guide](README.md) · [Inspect history and compare patches](workspace.md#inspect-git-changes)

Open **Git** with **Ctrl+Shift+G** and choose **Source Control**. Check the folder and the branch above the list. Git normally shows the [same project as Files](workspace.md#change-the-project-of-files-and-git). To [stay in another repository](workspace.md#inspect-git-changes), press **Ctrl+L**, type its path and press **Enter**. Even if you opened a subfolder, this list covers the whole working tree, including files staged by another Git client.

| Section | Select a file to compare | Action |
|---|---|---|
| Staged changes | The last commit and the index | **Unstage file** keeps your working copy. |
| Changes | The index and the saved file on disk | **Stage file** stages the entire saved file, including a deletion. |
| Untracked files | An empty file and the new file | **Stage file** adds just this file to the index. |

A file can appear in both **Staged changes** and **Changes**. Select each entry to see which lines will be committed and which will stay on disk. **Stage file** then replaces the staged version with the saved file, and **Unstage file** discards it. If it has lines that are not in the saved file, copy them from the patch first. Switch between unified and side-by-side views in the patch footer. Choose **Back** to return to the list. If you save a file while a patch is open, the list reloads when you go back.

1. Save any open edits you want to include. Click the plus next to each file to stage it. Click the minus to unstage a file.
2. Review **Staged changes**. Enter a commit message and choose **Commit staged**. Check the repository and message again before confirming. The commit includes the entire index. Closing Git asks before it discards a message. GladTerm leaves unstaged edits and untracked files alone and never pushes the commit.
3. Select **History** to inspect the new commit. The list follows commits and branch switches in a terminal or a different client while its first rows show.

If a file or the index changed since you reviewed it, check the new diff first. A failed operation leaves the message available to edit. Use Git in the terminal for merge conflicts, ongoing rebases, signed commits, custom hooks or clean filters. GladTerm needs Git 2.26 or later here. The panel refuses repositories that define hooks in their own Git configuration, and it refuses writes when Git cannot return a complete, unambiguous change list. Nested repositories, linked worktrees inside the project and changed submodules appear dimmed. Stage them in the terminal.

## Use Git with the keyboard

**Ctrl+Shift+G** gives the keyboard to Git. In every list, **↑** and **↓** select a row, **Page Up**, **Page Down**, **Home** and **End** move further, and **Enter** does what a click on the row does.

| List | Keys |
|---|---|
| **History** | **Enter** opens the commit. Older commits load as you reach the end. |
| A commit or another patch | **Enter** copies the line. **←** and **→** go to the previous and next hunk. **F** shows **File changes** or returns to the patch. |
| **File changes** | **Enter** goes to the file in the patch. **Alt+H** opens its [related conversations](workspace.md#find-related-conversations). |
| **Source Control** | **Enter** shows the patch of the file. **Space** stages or unstages the file. **Tab** goes to the commit message and back. |
| A patch in **Source Control** | **Space** stages or unstages the hunk with the selected line. A line at the left edge marks the hunk. |
| **Branches** | **Enter** asks before it switches to the branch. |
| **Blame** | **Enter** opens the commit of the line. |

**Alt+Left** returns to the list. **Esc** goes to the terminal. A field with the keyboard keeps its keys.

The first row of every Git view holds its buttons and the branch. The folder and **Refresh** stand below it. A refresh loads what the view shows again and keeps the side-by-side view. Until it is done, the buttons that stage or unstage are disabled. An open patch stays open while its file has changes in that section. The selected commit, file or branch stays selected. If that item is gone, nothing is selected and **Enter** and **Space** do nothing until you press an arrow key.

Without **Refresh**, a visible Git pane follows what other programs stage, commit or switch, and saved files in the top folder of the project and in the folders that a visible Files pane shows. Your message and the selected file stay, and a scrolled list of changes keeps its place. An open patch, a list of branches and a **History** or **Worktree** that you scrolled stay as they are. **Back** loads the new list, and **Refresh** loads all of it. Choose **Refresh** after a program changed files in other folders, after `git push`, and to update **Blame**. A hidden pane reads nothing until it is shown again.

## Stage part of a file

Select a modified text file in **Changes**. Each block that starts with `@@` is a hunk. Click **Stage hunk** beside the block you want. The list reopens so you can review that part under **Staged changes** and the rest under **Changes**. Choose **Unstage hunk** in the staged patch to take just that block out of the index. Neither action edits the file on disk.

Hunk actions require a complete patch for a regular UTF-8 text file with unchanged permissions. For new, deleted or binary files, use the whole-file action. If the patch has changed since you opened it, refresh and review it again.

## Create or switch branches

In **Source Control**, choose **Branches** to list local branches and their latest commits. The current branch is highlighted.

- Choose **Create branch**, type a name and confirm **Create and switch**. The new branch starts at the current commit. Staged and unstaged changes stay with you.
- Select an existing branch and check its name and commit before confirming **Switch branch**. Save open edits and commit or move tracked changes first. Git stops the switch if it would overwrite an untracked or ignored file.
- In a partial clone, such as one made with `--filter=blob:none`, a switch starts only if the contents of the other branch are on this computer. Otherwise GladTerm says to use Git in the terminal and leaves your files as they are. This also counts files outside a sparse checkout.

These controls work locally. They never fetch, push, force a switch or automatically stash changes. Use a terminal for remote branches, hooks or filters.

## Find the commit behind a line

Open a tracked file in **Editor**. In the Git pane, choose **Blame** beside **Source Control**. Each row shows the commit ID, author, line number and text from `HEAD`. Hover for the subject and full commit ID. Click a line to inspect that commit's patch. The committed text can differ from your working copy. A partial preview stops at the last complete line that Git returned.
