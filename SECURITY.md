# Security policy

GladTerm is in pre-release development. There is no supported stable release branch yet. Include the output of `gladterm --version`, the affected platform and whether the session was local, remote or read-only in a report. Packages and builds from a Git checkout print their commit after the version. If an earlier version was not affected, name it.

## Reporting privately

Sign in to GitHub and [report a vulnerability privately](https://github.com/gladoffice/gladterm/security/advisories/new). You can also choose **Security → Report a vulnerability** in the GladTerm repository. If the form is unavailable, ask the maintainers for a private channel without disclosing details publicly. Do not post sensitive reports in a public issue or pull request.

Describe the affected component, expected behavior, observed impact and a minimal example using disposable data. Omit credentials, session logs, private prompts, socket paths, machine names and pairing codes. Use only systems and test accounts you control.

The [guide for an outside security review](docs/security-review.md) lists entry points, tests and a private test setup.

## Trust boundaries

### Who can see and control a session?

Closing a tab normally detaches it. End the session explicitly to stop the program. Multiple viewers can see the screen, but only one of them at a time has control and can type. Commands such as `gladterm terminal send` also type beside a window on this computer. If a client on another device has control, they need `--shared`. Check the original terminal before retrying an interrupted action. Sign in and review permission requests in the original CLI. A Chat status or notification cannot authorize a reply.

- **Pairing.** Even **Read only** exposes the screens of all sessions on the shared service. **Allow control** can give the other device a shell with your account's permissions. Each invitation is valid for one connection within two minutes, also if the computer sleeps in between. Keep it out of screenshots and shared clipboard histories. Choose **Stop sharing** to disconnect the device.
- **SSH.** A forwarded daemon socket provides full access to the service. That includes reading, searching and replacing files of your account, as a shell there can. Output of a remote program can show any path: **Ctrl+click** on it reads that file on the host and never on this computer. Pairing and phones have no request for files. Keep both ends in private directories. The Windows preview uses a local port instead, which other users who are signed in to the same computer can reach while the connection is open. [Do not use remote hosts](docs/windows.md#desktop) on such a computer. For [mobile SSH](mobile/README.md), preserve the entire restricted authorization line. Remove it from `authorized_keys` to revoke future access and end active connections separately. Stopping [pairing](docs/remote.md#pair-without-ssh) does not revoke SSH access.

### What can local code do?

- Treat processes running as your user as trusted. The [command line](docs/cli.md) and [window automation](docs/automation.md) can read terminals and send input. Even a single printable character can confirm an action. The [permissions of agents](docs/cli.md#permissions-of-agents) prevent mistakes of recognized agents and simple prompt injection. They do not stop a hostile program that runs as your user, or an agent that was told to go around them, for example through the socket of the service. Use a sandbox for that. MCP restrictions apply only to calls through MCP.
- Files and Git run Git in the folder that you open. Open only folders that you trust. **Files on the host** runs Git on the host the same way, as your account there, and only to read.
- Review startup scripts, [plugins](docs/worker.md) and custom ACP commands before enabling them. Restricted Lua hooks and external executables have different permissions. Checking a custom adapter runs it as your user. Keep secrets out of its arguments and tooltips.
- After a restart, the desktop runs the resume command of [saved agent conversations](docs/agents.md#continuing-after-a-restart) when you show their tabs. A local program can [report such a command](docs/agents.md#programs-that-report-how-to-resume-them) if it signs the report with the token of its terminal. GladTerm runs it only for known agents and never through a shell. The folder comes from the report and is not compared with that of the session. If the command asks for more than its terminal started with, GladTerm shows it and waits for your click. To turn this off, clear **Settings → Terminal → Startup → Continue agent conversations**.
- No command pastes your clipboard. Commands with `--copy` and `gladterm terminal copy` can replace it. A program in the focused pane can replace the clipboard with OSC 52, also over SSH. To turn this off, clear **Settings → Terminal → Let programs copy to the clipboard**. GladTerm never answers OSC 52 queries, so programs cannot read the clipboard. Check the destination and the text before pasting, especially at an interactive prompt.

### What stays on the host?

The desktop asks GitHub once a day for the latest release. The [request](docs/guide/README.md#update-notices) says nothing about you or your version, and you can turn it off. GladTerm shows the release notes as plain text and never installs an update.

Managed Chat events can contain plaintext prompts, responses and tool output. For Codex and ACP agents they include shortened commands and file paths of tool calls. On Linux the daemon creates the event directory with mode `0700` and its journal with mode `0600`. These permissions do not isolate programs running under the same account. Original CLIs may keep their own history. Review logs, screenshots and recordings before sharing them.
