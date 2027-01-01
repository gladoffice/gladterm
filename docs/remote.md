# Run sessions on the host and control them from your desktop

| Goal | Use | Requirements |
|---|---|---|
| Quickly watch or type in a terminal on the same network | [Wi-Fi / LAN](#pair-without-ssh) | Two reachable devices and a private invitation. No SSH, VPN or cloud account required. |
| Use the same short-lived viewer across networks | [Cloudflare Tunnel](#use-your-own-cloudflare-tunnel) | Your own tunnel, hostname and connector. |
| Use full remote tabs, structured Chat or repeat desktop access | [SSH](#full-desktop-tabs-over-ssh) | An accessible SSH server and the same GladTerm version on both computers. |

The Linux archive includes both desktop ends. The [phone app](../mobile/README.md) is a separate preview.

## Pair without SSH

Use this for a quick look at a running terminal or for a short handoff. You need a local GladTerm desktop on Linux and a matching phone or desktop build. Sharing is off by default. You do not need an account or Internet access on a LAN.

1. Open a shell on the host. For control, first select the target tab, press **Ctrl+Shift+O** and choose **Release**. You can keep a separate window open to manage sharing.
2. Press **Ctrl+Shift+H** in a local window. Choose **Share this computer**, select **Wi-Fi / LAN** and choose the Wi-Fi or Ethernet address on the same network as the other device. Ignore container and VPN interfaces unless you intend to use them.
3. Keep **Read only** for viewing. **Allow control** lets the connected device claim an available terminal and run commands as you. Both options reveal all session screens, including anything private on them.
4. Choose **Create pairing code**. On the phone, scan in GladTerm. On a second Linux desktop, copy the invitation privately, open **Ctrl+Shift+H → Join with code** and choose **Paste invitation and connect**. Treat the code like a password. Anyone who gets it first can connect immediately. Avoid shared clipboard histories and screenshots.
5. Choose a session to watch. To type, select **Take control**, check the screen and send one line. **Enter** is a separate action. Keep the sharing panel open. Choosing **Stop sharing**, closing Settings, switching to another settings page or searching settings ends the connection without ending the terminal.

Each invitation lasts two minutes, also while the computer sleeps, and accepts one device once. Reopen sharing to reconnect. The listener binds to the selected private IPv4 address on a temporary port. If you cannot connect, check that the devices can talk to each other on that Wi-Fi, that you selected the right network and that the host firewall allows the connection. Guest networks often isolate clients.

This is a restricted text viewer. It does not create sessions, manage files, reproduce the full terminal grid or provide structured Chat. Use SSH below for full remote tabs or unattended access. Closing or leaving the panel while sharing stops the helper. A disconnect can leave the last input outcome unknown. Check the original screen before typing again.

### Use your own Cloudflare Tunnel

For a temporary development test, [Cloudflare Quick Tunnels](https://developers.cloudflare.com/tunnel/get-started/quick-tunnels/) can issue a random public hostname without an account or domain. On the host, run the following command and keep it open.

```bash
cloudflared tunnel --url http://127.0.0.1:7676
```

Use the printed `*.trycloudflare.com` hostname in step 2 below. Try a disposable, read-only session first. Stop sharing and quit the connector when done. A [workers.dev](https://developers.cloudflare.com/workers/configuration/routing/workers-dev/) address routes to a deployed Worker. It cannot provide this tunnel by itself.

For a stable hostname, you need an existing Cloudflare account, a domain on Cloudflare and a running connector on the host. GladTerm does not provision a tunnel or ask for Cloudflare credentials. It has no hosted account service and does not switch between connection paths by itself.

1. Follow [Cloudflare's setup guide](https://developers.cloudflare.com/tunnel/get-started/) to create a tunnel. Use a dedicated hostname, such as `term.example.com`. Set the service to HTTP at `127.0.0.1:7676` on the same machine as the GladTerm desktop. The client needs WebSocket upgrades and a publicly trusted certificate. Browser sign-in pages and interactive Cloudflare Access challenges are unsupported.
2. In **Share this computer**, choose **Cloudflare Tunnel**. Enter just the public hostname, such as `term.example.com`, without a scheme or path. Keep **Read only** for the first test. Create a code and pair as above. The QR code alone does not verify the public route.
3. Stop sharing to close the local listener. The tunnel and its public DNS record remain under your control. Disable the route when finished to avoid forwarding to another program that later uses that port.

Unlike LAN mode, the helper binds only to IPv4 loopback on port 7676. Traffic on this route traverses Cloudflare. The native clients use WSS and additionally authenticate the two endpoints using the invitation secret with Noise NNpsk0. The relay can observe connection metadata. The secret never goes in the network URL. The public endpoint accepts handshake attempts, so an unavailable or busy route can still prevent a connection. Do not expose the daemon socket. The pairing protocol has not received an independent security review.

## Full desktop tabs over SSH

**For SSH, use two machines you control, both connecting to the same trusted account.** Use the same version on both machines. The [guide](guide/remote.md) says which systems can be the host and the desktop, and what is tested. Host A runs `gladtermd`, the PTYs, the terminal engine, the shell, and your applications. It needs no graphical desktop. Client B runs the GUI, input method, clipboard, and Chat adapters, and stores your drafts locally. When you close the window on B, sessions keep running as long as the daemon on A stays up.

## Connect from the desktop

1. On A, run `gladterm list` to check that your daemon is running. If you haven't started one yet, run `gladterm open --detach`. To print the default socket path, run this command on A. If you started the daemon with `--socket`, use the absolute path you specified.

   ```bash
   printf '%s/gladterm-%s/control\n' "${XDG_RUNTIME_DIR:-/tmp}" "$(id -u)"
   ```

   A [macOS host](macos.md#where-files-are) uses another directory.

   ```bash
   printf '%s/gladterm-%s/control\n' "${XDG_RUNTIME_DIR:-$(getconf DARWIN_USER_DIR)}" "$(id -u)"
   ```

2. On B, run `ssh user@host` to verify the host fingerprint. Set up key-based login that works without a prompt in the terminal. Your SSH agent or security key can still ask you. GladTerm waits up to a minute for your answer. A question for a jump host has much less time, because the connection timeout includes it. **Esc** cancels the wait. For a custom port, identity file, IPv6 address, or jump host, define an alias in `~/.ssh/config`. If the alias has its own `LocalForward` or `RemoteForward`, GladTerm sets them up too and connects even if they fail. While GladTerm holds such a port, your own `ssh` for this alias prints a warning about it. The SSH server on A must allow [StreamLocal forwarding](https://man.openbsd.org/sshd_config.5#AllowStreamLocalForwarding).
3. In GladTerm on B, press **Ctrl+Shift+H** or click the logo and select **Hosts** in Settings. This works from an empty window too. When Sessions already shows an SSH destination, you can also click **Hosts** beside it. Enter a trusted SSH alias or `user@host`. Enter A's socket path in the second field. Check the suggested path carefully because it uses B's user ID. Click **Save & connect**.
4. **Sessions** lists the sessions on the selected host. Select a row and press **Enter** to attach or **W** to watch in read-only mode. If someone already controls the session, it opens read-only by default. **New shell** starts a session on that host. On the first connection, GladTerm won't install software on the host or restart the daemon.
5. You can keep local and SSH tabs in the same window. Remote tabs and the window title show the SSH destination. Press **Ctrl+Alt+P** to search by destination while **All** is checked, **Ctrl+Shift+T** to open a tab on the current host, or **Ctrl+Shift+O** to list its sessions, in a dock or a tab. If you then switch to a tab on another computer, the list stays and offers **Show** with the name of that computer. To return to the local list, open **Hosts** and click **Sessions** next to **This computer**. If you launched GladTerm with `--socket`, this row points to the original socket and is labeled **Startup socket**.

**Reconnecting.** Tabs for the same SSH destination share a tunnel within each window. A Sessions pane browsing that host also keeps the tunnel open. Close the host’s tabs and dismiss its Sessions pane to disconnect. The sessions keep running on A. After a disconnect, press **F5** or click **Reconnect**. GladTerm waits for the old SSH process to exit, which can take a while after a network outage. It then rebuilds the tunnel, which you can cancel with **Esc**, and tries to reattach only to the tab's original daemon instance and session. Your tab takes its own control back even if the host still counts the lost connection, as after a change of network. If you closed the tab instead, open the session from Sessions with **Watch**, then click **Take control**. This works until you quit GladTerm. Check the screen and follow the instructions in the footer to resume typing. GladTerm never replays keystrokes. If the connection dropped during a Chat send or a reviewed paste, the footer shows **Delivery unknown. Check the terminal before continuing.**

When you close the window, GladTerm saves the tab layout only for the daemon it connected to at startup. Connect to SSH hosts again the next time you open the window.

**Saved hosts.** `$XDG_CONFIG_HOME/gladterm/hosts.json` (by default `~/.config/gladterm/hosts.json`) stores only SSH destinations and socket paths. Local OpenSSH settings manage ports, private keys, and host trust. **Forget** removes a saved host and leaves open tabs connected. Use **Edit** to change the selected host. GladTerm saves entries by SSH destination. Detach existing tabs for that destination before changing its socket. Hostnames must start with an ASCII letter or digit and may contain ASCII letters, digits, periods, underscores, and hyphens. Paths also allow slashes.

**Local and remote tools.** The shell runs on the host. **Files** and **Git** show projects on B, whether in a pane or a dock. [**Files on the host**](guide/remote.md#look-at-files-on-the-host) shows a project and its Git history on A, searches it there and saves edited text files. Git only reads there. **Ctrl+click** on a path with a line number in an SSH terminal opens it there. Chat launchers that depend on local events are available only in local tabs.

## Pick up a running Claude Code or Codex session

For structured Chat, use the built-in launcher **on A**. Pick one command from your project directory. Make sure the host daemon can find the original CLI.

```bash
gladterm claude --cd "$PWD" --detach
gladterm codex --cd "$PWD" --detach
```

1. On B, use **Ctrl+Shift+H** to connect to A and select the session number printed on A. The **SSH** badge identifies the remote conversation. Chat opens when the controller sees a recognized prompt. Use **F6** to switch views manually, complete login or review a permission dialog in the original terminal. A permission request that arrives while you control the session in Chat pauses typing and shows that terminal. After approving, you can reopen Chat and read while the tool runs.
2. If A still controls the program, select **Watch** and use **F6** to read and copy messages. To type on B, release control on A and choose **Take control** on B. Review the current prompt. Unsent drafts stay in the window where you typed them.
3. On a connection failure, inspect the original screen after reconnecting with **F5**. After **Delivery unknown…**, check whether the CLI accepted your last message before sending again. Your draft stays in Chat. GladTerm never retries a submission.

The desktop reads the host's structured records through its existing SSH tunnel. The first read restores retained turns. An active Chat subsequently requests complete new records at 350 ms intervals plus network latency. The desktop uses its own built-in adapter and [Chat hooks](agents.md). These can see message contents. Only connect trusted computers and enable hooks you trust. The daemon checks the session instance, controller, event revision, terminal frame and foreground process before writing. These checks reduce races. They cannot guarantee the CLI will accept a particular prompt.

The managed Claude Code and Codex launchers expose this feed. The host [reclaims older turns](agents.md#long-conversations-and-search). A reconnect restores the retained portion of the conversation. **F6** returns to the original screen if an adapter fails. A CLI started directly with `command claude` or `command codex`, a manually forwarded `--socket`, custom adapters and ACP do not enable this remote Chat path. You can still control the original TUI. GladTerm cannot attach to a process in an unrelated terminal by PID.

[Android and iPhone](../mobile/README.md) can also use a separate restricted SSH command. The [authorization line](../mobile/README.md#connect-over-ssh) from the phone finds GladTerm from a package, the installer, Homebrew, Nix or Snap. Start in read-only mode. The session list includes program and activity information when available. With control, send single-line text and use the explicit arrow, Tab, Enter, Esc and Ctrl+C buttons. If the host's view is scrolled up, first return to the bottom, which also works while a program keeps drawing. The phone displays the terminal's text snapshot. Structured Chat is a desktop feature.

## Forward the socket manually

On A, start the daemon in the directory you want to use as the working directory. Use a user service that survives logout or a local terminal so the system won't stop the daemon when your SSH session ends. These commands create a private temporary directory. Save the absolute path they print.

```bash
host_dir=$(mktemp -d)
printf '%s\n' "$host_dir/control"
./gladterm --socket "$host_dir/control" serve
```

On B, start [local Unix socket forwarding with OpenSSH](https://man.openbsd.org/ssh.1#L). Replace `user@host` with a destination you already trust and `/tmp/host-dir/control` with the path printed on A. Keep this command running. You'll need the path it prints on B in a second terminal.

```bash
local_dir=$(mktemp -d)
printf '%s\n' "$local_dir/host"
ssh -NTC -oClearAllForwardings=no -L "$local_dir/host:/tmp/host-dir/control" user@host
```

Open another terminal on B and set `sock` to the path printed on B. Run `list` first to check that the tunnel reaches the daemon. A local socket can exist even if the remote end is unreachable. The server must allow [StreamLocal forwarding](https://man.openbsd.org/sshd_config.5#AllowStreamLocalForwarding). If the server blocks it, contact the host administrator.

```bash
sock=/tmp/client-dir/host
./gladterm --socket "$sock" list
./gladterm --socket "$sock" open --ui gpui -- bash --noprofile --norc -i
# After closing the window, find the original session ID and use it in place of 1.
./gladterm --socket "$sock" list
./gladterm --socket "$sock" attach --ui gpui 1
```

**Restore the original tab.** First check that the daemon and your program are still running on A. Stop the old tunnel and set up forwarding again at the same local path on B. If SSH exited unexpectedly and left a socket behind, remove it only after confirming the old tunnel has stopped and the path belongs to the temporary forward you created on B. **Never delete the daemon socket on A.**

Return to the disconnected tab and press **F5** or click **Reconnect**. Input stays paused on the controlling tab. Check the screen, then follow the instructions in the footer to resume typing. Keystrokes and pastes you already sent may have taken effect. The client won't resend them.

If someone else has taken control, wait for them to release it and try again. If the daemon has restarted, GladTerm refuses to reattach even if the session ID matches. If you chose a new private directory on B, run `list` and `attach` with the new path. Once the tunnel stops, clean up only the temporary directories you created.

## Typing over slow connections

After a pause, GladTerm sends the first input event on its own. It can group ordinary keys already waiting when the service accepts that event. A separate Enter travels only after acceptance of the preceding text. This can add a round trip on a slow link. A paste or an IME commit can contain multiple characters in a single event. GladTerm always compresses the tunnel, even with `Compression no` in your SSH configuration, so that a long paste arrives within the time limit of four seconds. For 128 KiB, that needs an upload of about 0.1 Mbit/s for ordinary text and 0.3 Mbit/s for encoded data. On a slower line, paste in parts.

Detaching a tab closes its input queue immediately. If a timeout and a late reply arrive together, the timeout wins. Neither action can recall bytes already sent. After reconnecting, inspect the prompt and clear any partial command before continuing.

If the service stops responding and the input queue overflows, GladTerm pauses input and waits for you to resume it. Movement of the mouse never fills the queue: GladTerm drops it while much input is waiting. The start of the command may already have reached the service. Check the screen and clear any incomplete command.

## Hand off control between machines

Control a session in GPUI on A, then run this command on B. You can also click **Watch** in B's session list or select a session you haven't opened and press **W**. Press **F5** to refresh the list. A manual `attach ID` requires exclusive control and fails if it can't acquire it.

```bash
./gladterm --socket "$sock" attach 1 --watch
```

1. The read-only window on B shows **Watching**. You can select and copy text. The grid follows the controller's scroll position and dimensions. If the screen doesn't fit, reduce the local font size or enlarge the window. Pasting is disabled. The window sends no keystrokes, mouse reports, focus events, or resize events to the PTY.
2. On A, press **Ctrl+Shift+O** and choose **Release** for Session 1. A keeps watching. Only this tab gives up control. Input already submitted may still take effect.
3. On B, review the screen and click **Take control**. If someone still has control, press **Esc** to keep watching. GladTerm doesn't queue requests or force a takeover. When the new controller enters the grid, it may resize the PTY and trigger a TUI redraw. To hand control back to A, repeat the steps with the roles reversed.

`--watch` applies only to this tab. Opening a new shell creates a separate writable session. It is not suitable for giving an untrusted user restricted access to your account.

## What clients share

- **Control.** Only one connection at a time has control and can send `input`, resize a session, or change its scroll position. Both GUIs send `claim` before accepting keystrokes. Repeating `claim` on the same connection has no additional effect. A standalone script can also take control with its first successful `input`, `scroll`, or `resize`. Claim with the `instance` first if the number comes from an earlier list, because a new service uses the same numbers again. In `list`, `controlled` means the session is in use and `detached` means it's available. The commands `gladterm terminal send`, `key` and `run` need no control. They type beside a window on the host itself, and beside any other client only with `--shared`. There's no forced takeover. After a disconnect, wait for the daemon to process EOF before taking control. If the desktop's address changed or it lost power, the host's SSH server can keep the dead connection, and with it control, for hours. **F5** in the same tab replaces it at once: each desktop view sends a random `secret` with `claim`, and a later `claim` with the same `secret` takes over from the old connection. The secret stays in the memory of the desktop and the service, and no reply contains it. Another tab, window, computer or script cannot take control this way. Neither can the same tab after you closed it, so it opens as **Watch** until the host drops the connection. To limit that time, set [`ClientAliveInterval 15`](https://man.openbsd.org/sshd_config.5#ClientAliveInterval) in the SSH server configuration of the host. With the default `ClientAliveCountMax`, the server then ends dead connections after about 45 seconds. Phones and paired desktops need neither: their helper on the host gives up control after 30 seconds without a request. A service or desktop without this feature works as before.
- **Colors.** `spawn` and `claim` accept `colors`, 19 numbers for the 16 ANSI colors, text, background and cursor. `colors` with an `id` sends new ones. The service ignores it without control. It uses them only to [answer programs](theme.md#programs-follow-your-theme).
- **Connections.** Each native tab has a dedicated control connection and a separate display connection. `watch` makes the entire control connection read-only for `input`, `scroll` and `resize` and releases all sessions it controls. Search opens a short-lived connection to read the screen and history for the instance, so an observer's search leaves the shared viewport in place. If `claim` fails, the client stays read-only. Clients fetch frames independently but share a scroll position in the same PTY's history.
- **Daemon identity.** At startup the daemon generates a random instance ID. The `list`, `spawn`, `claim`, and `watch` responses include `instance`. When creating a session or taking control, the native client checks the instance against the one already associated with the window. The first frame on the display connection must match too. The daemon rejects `spawn`, `claim`, and `poll` requests with a stale `instance`. The ID detects daemon restarts. It provides no authentication.
- **Permissions.** Anyone with socket access can start arbitrary commands, close sessions, and read the screen. The administrative command `close` works even when another connection controls input. Keep the socket directories on both machines private to your user. SSH forwarding provides no per-user authorization. Avoid public listeners, shared paths, agent forwarding, and access by untrusted plugins.
- **Applications.** Frames carry the visible text. Applications run in A's environment. By default, `open` uses the daemon's working directory on A. Use `open --cd /absolute/path/on/host` to choose another directory on A. B's working directory has no effect. The desktop can read managed Claude Code and Codex records through the host picker. B's plugin files, drafts and local attachments stay on B.
- **Recovery.** When a program exits, its final screen remains available until `close`. Recovery isn't guaranteed if the daemon crashes, the system stops it at logout, the daemon restarts, or another service replaces it at the same address. Before general release, protocol versions, network backpressure, and user feedback at different latencies still need testing. Run `list` and explicitly take control of the session you want. Avoid reconnecting automatically by a remembered ID.

## Test coverage

### Pairing

Use a private test home with disposable sessions and a trusted LAN. Build the Linux desktop and [mobile Python bindings](../mobile/README.md) first. The desktop test needs a private IPv4 interface and `zbarimg` from Ubuntu's `zbar-tools` package. Only the test uses this QR decoder.

```bash
native-ui/tests/run.sh native-ui/tests/pair.py
PYTHONPATH="$PWD:$PWD/mobile/core/target/debug" python3 mobile/tests/pair.py
# Simulate a host, a phone and a laptop on a private LAN (Linux, Python 3.12+, util-linux and iproute2).
PYTHONPATH="$PWD:$PWD/mobile/core/target/debug" unshare -Urn /usr/bin/python3 mobile/tests/pair.py --lan
cargo test --locked --manifest-path pair/Cargo.toml
```

The desktop test decodes the rendered QR in memory, compares it with **Copy invitation**, connects a second desktop and checks that opening another settings page on the host ends viewing. The mobile test uses loopback to check canceled and used invitations, read-only access, control, Unicode input, rejection of a stale Enter and disconnection. The transport tests include a local TLS proxy.

### Check pairing on two devices

Use matching builds and a test account with only disposable sessions. Keep the host terminal visible in a separate window while the sharing panel is open. Do not record the QR code or invitation.

1. **View over Wi-Fi.** Run `echo first` on the host. Create a **Read only** invitation and scan it in the phone app, or join privately on another Linux desktop. Open the session and look for `first`. Run `echo second` on the host. The viewer should show the new output without letting you take control.
2. **Revoke access.** Choose **Stop sharing** on the host. The viewer should disconnect. Run `echo third` on the host and check that the viewer does not update. The original code should no longer connect.
3. **Check control and recovery.** On a trusted device, use a fresh **Allow control** invitation after releasing the host terminal with **Ctrl+Shift+O → Release**. Choose **Take control** on the viewer. Send `echo 你好`, verify the typed line, then press **Enter**. Check that the output appears once on both devices. Disconnect the viewer. Reclaim the original terminal on the host and verify that the shell still accepts input.
4. **Check a public tunnel separately.** With a [test tunnel](#use-your-own-cloudflare-tunnel) running, turn off Wi-Fi on the phone and repeat the read-only and revocation checks over cellular data. Stop sharing and disable the test route afterward.

Local simulations cannot verify camera scanning, Wi-Fi reachability or the public Cloudflare route.

### SSH

The [end-to-end test](../native-ui/tests/remote.py) uses an [isolated OpenSSH fixture](../tests/ssh_tunnel.py) over loopback on a single Linux machine. It uses temporary keys, a pinned test host key, a single-connection `sshd`, and a separate display and `HOME`. Only the test daemon's socket is mounted into the server-side SSH process. The machine must support bubblewrap. The tests ran on Ubuntu 26.04 with OpenSSH 10.2 and the [native UI dependencies](../native-ui/README.md).

```bash
mkdir -p target/ssh-test
(cd target/ssh-test && apt download openssh-server && dpkg-deb -x openssh-server_*.deb .)
native-ui/tests/run.sh native-ui/tests/remote.py
native-ui/tests/run.sh native-ui/tests/remote_slow.py
native-ui/tests/run.sh native-ui/tests/remote_handoff.py
native-ui/tests/run.sh native-ui/tests/sharing.py
native-ui/tests/run.sh native-ui/tests/remote_agents.py "$(command -v claude)" "$(command -v codex)"
native-ui/tests/run.sh native-ui/tests/hosts.py
native-ui/tests/run.sh native-ui/tests/hosts.py --unknown-host
native-ui/tests/run.sh native-ui/tests/mixed_hosts.py
native-ui/tests/run.sh native-ui/tests/mixed_hosts.py --protocols
native-ui/tests/run.sh native-ui/tests/workspace.py
```

They cover hosts, forwards of the user that fail, reconnection to the same shell without replayed keystrokes, a long paste over a slow upload, and handoff between two windows. The [test with mixed hosts](../native-ui/tests/mixed_hosts.py) uses two hosts and this computer at once from two windows and the command line, breaks and restores a connection, and checks that every write reaches only its own terminal. With `--protocols` it checks the pixel mouse in a split at three scales and OSC 99. The [agent handoff test](../native-ui/tests/remote_agents.py) stops before any choice is confirmed, so it covers no signed-in conversations. It does not cover mobile input either. The [structured Chat test](../native-ui/tests/remote_chat.py) runs the original CLI with a local model server. See the [desktop test commands](../native-ui/README.md) to run it with each CLI.
