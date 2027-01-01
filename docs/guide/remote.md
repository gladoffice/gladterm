# Desktop and mobile access

[Guide](README.md) · [Session handoff](workspace.md#reattach-and-restore) · [Troubleshooting](troubleshooting.md)

The **host** runs the service, terminal engine, shell and programs. The **desktop** draws the window and handles the clipboard, input methods, Chat adapters and local drafts. Both can run on the same computer. For remote desktop use, run matching GladTerm versions on two computers you trust. The host can run headless.

The host needs Linux or macOS. The desktop can run on Linux, macOS or Windows. Our automated tests connect a Linux desktop to a Linux host. On macOS they start the service over SSH, but the window runs on the same Mac. They do not cover an SSH connection from a macOS or Windows desktop, or from another computer to a macOS host. Before you connect from Windows, read about [shared computers](../windows.md#desktop). On a Mac host, a service that you start over SSH [cannot use the login keychain](../macos.md#limitations).

**Treat the control socket like access to your shell.** Its holder can read screens, start programs and remove sessions, even sessions someone else controls. Keep the socket and any forwarding endpoint in private directories. Use your own trusted account over SSH.

## Connect from a desktop

1. On the host, run `gladterm list`. If there is no service, `gladterm open --detach` starts a shell without opening a window. Make sure the host keeps the service running after you log out.
2. In the host environment that started the service, print the default socket path. If you started a custom service, use its actual absolute path.

   ```bash
   printf '%s/gladterm-%s/control\n' "${XDG_RUNTIME_DIR:-/tmp}" "$(id -u)"
   ```

   A [macOS host](../macos.md#where-files-are) uses another directory.

   ```bash
   printf '%s/gladterm-%s/control\n' "${XDG_RUNTIME_DIR:-$(getconf DARWIN_USER_DIR)}" "$(id -u)"
   ```

3. On the desktop, check the host's identity with a trusted fingerprint and set up key-based, noninteractive OpenSSH login. Use a `~/.ssh/config` alias for custom ports, identities or jump hosts. The server must allow Unix socket forwarding (StreamLocal).
4. Press **Ctrl+Shift+H** in GladTerm. Enter the SSH alias or `user@host` and paste the host socket path. The default guess uses your desktop user ID, which can differ. Choose **Save & connect**.
5. In Sessions, select a row and press **Enter** to connect or **W** to watch. **New shell** starts a program on that host. Already controlled sessions open read-only.

Local and remote tabs can share a window. Check the SSH destination in the tab title before typing. **Ctrl+Shift+T** opens a shell on the active host. **Ctrl+Shift+O** lists that host's sessions. To go back, open Hosts and choose **Sessions** next to **This computer** or **Startup socket**.

- In Watch, the controller sets the grid size and scroll position. You can copy text. Ask the controller to **Release**, then choose **Take control**. A change of controller can resize and redraw a TUI. A watch tab leaves other sessions and new shells independent.
- Shells use host paths. Files, Editor, Git and unsent Chat drafts stay on the desktop. To read a file of the host, [look at it there](#look-at-files-on-the-host). To work with remote files, [mount a project on the desktop](#open-a-mounted-remote-folder). For [structured Chat](../remote.md#pick-up-a-running-claude-code-or-codex-session), start a managed Claude Code or Codex session on the host and use the desktop host picker.
- A window shares its SSH connection across tabs for that destination. Detaching the last tab releases the tunnel, unless **Sessions** still shows that host. Close Sessions or switch it to another host. After a drop, use **F5** or **Reconnect** in the disconnected pane. Inspect the screen before resuming. Queued input is never replayed.
- `hosts.json` in the [desktop configuration directory](configuration.md) stores destinations and socket paths. OpenSSH handles keys and trust. **Forget** removes the profile and leaves active connections running. Disconnect that host in every window before changing its socket.

## Look at files on the host

**Files on the host** shows the project of an SSH terminal without a mount and can edit its text files. Choose it in the menu of the terminal's tab or in the command palette (**Ctrl+Shift+P**). Its title names the host.

- Select a folder to open it, or a file to read it. In the list, **Ctrl+C** copies the path on the host.
- A text up to 4 MiB is shown in full. Its start appears first, and the bar at the bottom says how much of the rest is here. Of a longer text you see the first 256 KiB, marked as a partial preview.
- Pictures up to 8 MiB open with the same zoom controls as in Editor. For an SVG drawing, the buttons **Text** and **Image** switch between its source and the picture. Files on this computer that a drawing names are not loaded. Other files have no preview.
- The text has colors, line numbers and folding like in Editor. **Tab** moves the keyboard into the text, and **Esc** leads back. **Ctrl+C** copies what you selected. **Ctrl+F** finds text and **F3** goes to the next match. If the characters are wrong, choose another encoding above the text. **F5** goes back to the detected one.
- You can edit a text that is shown in full. **Ctrl+S** or **Save** writes it back with its line endings and encoding, and **Discard** reads the file again. The bar at the bottom says **Read only** for everything else: a partial preview, a picture, a text whose encoding cannot give the same bytes again, and a file that is not yours, is write-protected or has hard links.
- The magnifying glass or the key for **Search files** (**Ctrl+Alt+F**, while this view has the keyboard) looks for a text in the files of the open folder. The host does the search and sends only the lines that match. The arrow keys choose a line and **Enter** or a click opens its file there. If that file is already open, this finds the line in the text on screen, with your edits. The buttons below the field are the same as in the local search: only the names of files and folders, case, whole words, regular expressions, hidden files and ignored files. Links and other file systems are left out. The rules in `.gitignore`, `.ignore` and `.git/info/exclude` count if they are in the open folder. Rule files above it, links to rule files and the global rules of Git do not. If a rule file cannot be read, the search goes on without it and counts it as skipped.
- A search shows at most 2,000 matches and ends after 60 seconds. The view says if matches can be missing. **F5** and coming back to the view search again. Typing something else, **Esc** and hiding the view end it on the host too. It reads the files as they are on the disk, without an index, and cannot replace text.
- **Ctrl+click** a place such as `src/main.rs:12:4` or `/srv/shop/main.rs:12` in the SSH terminal to open that file of the host at the line. A relative path starts in the current folder of the shell, not of a program that runs in it. For a file outside the project, the view moves to the folder of the file. Links are not followed, and paths with `~` are not recognized. Neither is the end of a path that has brackets or quotes in it, such as `src/[id]/page.tsx:3`. GladTerm asks the host only when you click.
- **Esc** first stops what still loads, then closes the Find bar, leaves the text and closes it.
- A file that arrives over a slow line can delay typed characters a little. **Esc** or closing the view stops it.
- **Changes** and **History** above the list show Git of the open folder on the host. Choose a file for what changed in it since the last commit, staged or not, or a commit for its patch. A new file opens as text. A patch longer than 256 KiB is marked as a partial preview. The history shows up to 10,000 commits. Times are in the time zone of the host.
- Git only reads here, while text files can be edited. It needs version 2.26 or later and runs on the host without the programs, hooks and filters that a repository can name, and without a network. To stage, commit or switch branches, use Git in the terminal. A repository with its own filters shows only its history.
- **Parent folder** or **Backspace** leaves the project. Links are shown but never followed, so that nothing leads out of the open folder unnoticed.
- The list does not follow changes. Press **F5** to read it again. A hidden view loads nothing and reads again when you return to it. After a drop, what you have read stays, and **F5** also connects again.
- If another folder takes the place of the open one, the view says that the folder no longer exists. **F5** opens the new one.
- A folder shows at most 10,000 names, and the view says if some are missing. If the disk of the host does not answer within ten seconds, the view says so. Terminals keep working.
- The host needs a GladTerm that has this feature, and its service must have started with it. Otherwise the view asks you to update. Windows hosts are not supported yet.
- A window has one such view for each host and does not restore it. Closing the last terminal of the host leaves the view, and the view keeps the SSH connection. Phones and [paired devices](../remote.md#pair-without-ssh) cannot read files.

**Unsaved text stays until you decide.** Another file, **Parent folder**, closing the view or the window and a restart ask first. Hiding the view keeps the text, and so does a drop. Nothing that arrives from the host takes its place.

**If the file changed on the host,** saving writes nothing. The same goes if another file or folder took its place, even with the same text. Your text stays. **Copy** puts all of it in the clipboard, and **Reload** shows the file of the host instead. As with Editor, another program can still write or move a folder in the moment between the last check and the replacement.

**If the connection ends while saving,** the file has either the old text or all of the new one. If the view cannot tell which, it says so. Press **F5** to connect again and check. While the host could still save the text, the view asks you to try again in a moment. GladTerm never saves a second time by itself.

## Open a mounted remote folder

Files can open an existing **SSHFS** mount or a **GVfs SFTP** folder exposed as a Linux path. Your desktop manages authentication and access. The mount is separate from [Files on the host](#look-at-files-on-the-host), which needs none. The remote computer needs an SFTP server and can run without GladTerm.

1. In GNOME Files, connect to `sftp://myhost/` and open your project. Alternatively, with SSHFS installed, mount a trusted project in an empty local folder. Replace the alias and remote path. This example starts read-only.

   ```bash
   mkdir "$HOME/work-project"
   sshfs -o ro myhost:/srv/project "$HOME/work-project"
   ```

2. In GladTerm, open **Files** with **Ctrl+Shift+B**. Click the path and choose a location under **Mounted remote folders**. GladTerm lists current mounts when you open the menu. If the folder is missing, type its local mount path instead. The folder stays fixed when you switch terminals.
3. Press **Ctrl+Alt+F** for [project search](workspace.md#search-a-project). Check the folder, especially if you have multiple Files panes. Press **Alt+1** to search only names. Press **Enter** on a result to open it. Start inside the mount because a search of its parent skips other filesystems.
4. Select a file to open it in Editor. To save edits, mount with write access (omit `-o ro` when mounting). The account and filesystem must allow safe replacement, including creating a temporary file and renaming it. If saving fails, keep the draft open and copy your changes before disconnecting.
5. Save your changes, move Files to a local folder and close documents from the mount. Eject the location in GNOME Files, or unmount the SSHFS example on the desktop.

   ```bash
   fusermount3 -u "$HOME/work-project"
   ```

While the server does not answer, everything that needs the folder waits, and continues when the server answers again. Terminals and local files keep working. On Linux, each waiting action can hold a background thread, and GladTerm adds more as needed. After 64 waiting actions, each further one can hold up terminals for a few seconds. A terminal that gets no answer for four seconds disconnects. Its program keeps running, and **F5** connects again. Threads that GladTerm adds during such a wait or long work stay idle until you quit it.

Content search reads files over the mount. Narrow the folder and use a file pattern to reduce transfers. Many small files can be especially slow on high-latency connections. A [filename index](index.md) can speed up repeated name searches but does not cache file contents.

If another program adds a file on the server, the mount may still show the previous listing. Allow the cache to refresh and press **F5** in project search.

## Use an existing SSH setup from the shell

On the desktop substitute the actual host socket and SSH alias. Keep this command running.

```bash
local_dir=$(mktemp -d)
printf '%s\n' "$local_dir/host"
remote=/run/user/1000/gladterm-1000/control
ssh -NTC -oClearAllForwardings=no -L "$local_dir/host:$remote" myhost
```

In a second desktop terminal, set `sock` to the printed **local** path. Verify the connection with `list`. The final command reopens the last window for that service or starts a shell on the host. Use `attach ID` to connect to a specific session. If you use `open --cd`, supply an absolute host directory.

```bash
sock=/tmp/REPLACE_WITH_PRINTED_DIRECTORY/host
gladterm --socket "$sock" list
gladterm --socket "$sock"
```

An explicit `--socket` never starts a replacement service. When finished, close the forwarding process. For more detail see the [SSH guide](../remote.md).

## Check a session from a phone

The [Android](../../mobile/README.md) and [iOS](../../mobile/ios/README.md) companion apps follow the device language. The steps below use the English controls. Use a host reachable over your LAN or VPN with OpenSSH public-key login, an Ed25519 host key and an installed GladTerm. The authorization line [finds the usual installations](../../mobile/README.md#connect-over-ssh). Check that `gladterm --help` lists `mobile`.

1. On the phone, open **Device public key**. Choose **Read only** or **Allow control**, then **Copy authorization line**.
2. Append that **complete line**, including its restrictions and forced command, to the host user's `~/.ssh/authorized_keys`. Preserve other keys. A bare key may grant normal SSH login. To change permission, replace the previous line for that key. Keep the private key on the phone.
3. Choose **Add host**, enter the address, user and port and tap **Check fingerprint**. On a trusted host terminal, run `ssh-keygen -lf /etc/ssh/ssh_host_ed25519_key.pub`. Compare the full SHA256 fingerprint. Only if it matches, tap **Confirm and connect**.
4. Select a session to watch its current plain-text viewport. Drag to pan and long-press to copy. For a control-enabled key, release the desktop first, then tap **Take control**. Use the arrow keys or **Tab** to move through a menu. Send text, check the screen and use the separate **Enter** button when needed. Some programs act on individual keystrokes. Tap **Release** to return control.

Read-only access covers every GladTerm session of this account, including sensitive visible text. Control can run commands through an existing shell. The phone cannot create or remove sessions, resize the terminal, open Chat or receive notifications in the background. Backgrounding disconnects and discards unsent text. If the connection ends while the app is open, a line you sent without an answer stays as **Delivery unknown**, or as **Not sent** if the terminal did not accept it. After reconnecting, inspect the screen before sending anything again. For a lost phone, revoke its key on each host and end its active SSH connections.
