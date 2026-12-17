# Desktop and mobile access

[Guide](README.md) · [Session handoff](workspace.md#reattach-and-restore) · [Troubleshooting](troubleshooting.md)

The **host** runs the service, terminal engine, shell and programs. The **desktop** draws the window and handles the clipboard, input methods, Reader plugins and local drafts. Both can run on the same computer. For remote desktop use, run matching GladTerm versions on two Linux computers you trust. The host can run headless.

**Treat the control socket like access to your shell.** Its holder can read screens, start programs and remove sessions, even sessions someone else controls. Keep the socket and any forwarding endpoint in private directories. Use your own trusted account over SSH.

## Connect from a desktop

1. On the host, run `gladterm list`. If there is no service, `gladterm open --detach` starts a shell without opening a window. Make sure the host keeps the service running after you log out.
2. In the host environment that started the service, print the default socket path. If you started a custom service, use its actual absolute path.

   ```bash
   printf '%s/gladterm-%s/control\n' "${XDG_RUNTIME_DIR:-/tmp}" "$(id -u)"
   ```

3. On the desktop, check the host's identity with a trusted fingerprint and set up key-based, noninteractive OpenSSH login. Use a `~/.ssh/config` alias for custom ports, identities or jump hosts. The server must allow Unix socket forwarding (StreamLocal).
4. Press **Ctrl+Shift+H** in GladTerm. Enter the SSH alias or `user@host` and paste the host socket path. The default guess uses your desktop user ID, which can differ. Choose **Save & connect**.
5. In Sessions, select a row and press **Enter** to connect or **W** to watch. **New shell** starts a program on that host. Already controlled sessions open read-only.

Local and remote tabs can share a window. Check the SSH destination in the tab title before typing. **Ctrl+Shift+T** opens a shell on the active host. **Ctrl+Shift+O** lists that host's sessions. To go back, open Hosts and choose **Sessions** next to **This computer** or **Startup socket**.

- In [Watch](../images/native-watch.png), the controller sets the grid size and scroll position. You can copy text and open Reader. Ask the controller to **Release**, then choose **Take control**. A change of controller can resize and redraw a TUI. A watch tab leaves other sessions and new shells independent.
- Shells use host paths. Files, Editor, Git and local draft history stay on the desktop. For [structured Chat](../remote.md#pick-up-a-running-claude-code-or-codex-session), start a managed Claude Code or Codex session on the host and use the desktop host picker.
- A window shares its SSH connection across tabs for that destination. Detaching the last tab releases the tunnel. After a drop, use **F5** or **Reconnect** in the disconnected pane. Inspect the screen before resuming. Queued input is never replayed.
- `hosts.json` in the [desktop configuration directory](configuration.md) stores destinations and socket paths. OpenSSH handles keys and trust. **Forget** removes the profile and leaves active connections running. Detach that host's tabs before changing its socket.

## Use an existing SSH setup from the shell

On the desktop substitute the actual host socket and SSH alias. Keep this command running.

```bash
local_dir=$(mktemp -d)
printf '%s\n' "$local_dir/host"
remote=/run/user/1000/gladterm-1000/control
ssh -NT -o ExitOnForwardFailure=yes -L "$local_dir/host:$remote" myhost
```

In a second desktop terminal, set `sock` to the printed **local** path. Verify the connection with `list`. The final command reopens the last window for that service or starts a shell on the host. Use `attach ID` to connect to a specific session. If you use `open --cd`, supply an absolute host directory.

```bash
sock=/tmp/REPLACE_WITH_PRINTED_DIRECTORY/host
gladterm --socket "$sock" list
gladterm --socket "$sock"
```

An explicit `--socket` never starts a replacement service. When finished, close the forwarding process. For more detail see the [SSH guide](../remote.md).

## Check a session from a phone

The [Android](../../mobile/README.md) and [iOS](../../mobile/ios/README.md) companion apps follow the device language. The steps below use the English controls. Use a host reachable over your LAN or VPN with OpenSSH public-key login, an Ed25519 host key and the installed `~/.local/bin/gladterm` launcher. Check that `gladterm --help` lists `mobile`.

1. On the phone, open **Device public key**. Choose **Read only** or **Allow control**, then **Copy authorization line**.
2. Append that **complete line**, including its restrictions and forced command, to the host user's `~/.ssh/authorized_keys`. Preserve other keys. A bare key may grant normal SSH login. To change permission, replace the previous line for that key. Keep the private key on the phone.
3. Choose **Add host**, enter the address, user and port and tap **Check fingerprint**. On a trusted host terminal, run `ssh-keygen -lf /etc/ssh/ssh_host_ed25519_key.pub`. Compare the full SHA256 fingerprint. Only if it matches, tap **Confirm and connect**.
4. Select a session to watch its current plain-text viewport. Drag to pan and long-press to copy. For a control-enabled key, release the desktop first, then tap **Take control**. Use the arrow keys or **Tab** to move through a menu. Send text, check the screen and use the separate **Enter** button when needed. Some programs act on individual keystrokes. Tap **Release** to return control.

Read-only access covers every GladTerm session of this account, including sensitive visible text. Control can run commands through an existing shell. The phone cannot create or remove sessions, resize the terminal, open Chat or receive background alerts. Backgrounding disconnects and discards unsent text. After reconnecting, inspect the screen before sending anything again. For a lost phone, revoke its key on each host and end its active SSH connections.
