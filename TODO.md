# Release checklist

GladTerm follows [Semantic Versioning](https://semver.org/). The first public source snapshot is `v1.0.0-alpha.0` (pre-alpha). Subsequent development builds use `v1.0.0-alpha.0.dev.1`, `v1.0.0-alpha.0.dev.2` and so on. The first public alpha is `v1.0.0-alpha.1` for Linux, with first previews for macOS and Windows. The first beta is `v1.0.0-beta.1`. Omit the `v` in package versions. A release needs a reviewed tag and a published artifact.

Use this list for release decisions and issues for individual bugs. Check an item only after a maintainer verifies the outcome on the release candidate. Keep one item per outcome. All planned desktop formats cover both x64 and ARM64. On macOS these correspond to Intel and Apple silicon.

## Before the first public alpha

- [x] Give the CLI a version that matches the Rust packages. Run `./gladterm --version` without a service.
- [x] Add [contributing instructions](CONTRIBUTING.md), issue forms, a pull request template, a [security policy](SECURITY.md) and [third-party notices](NOTICE.md).
- [x] Run [Linux CI](.github/workflows/ci.yml) from a clean GitHub checkout.
- [x] Test Linux installation in an isolated account, launch a shell, upgrade with a live session, remove the installation without losing data and reinstall the previous build.
- [x] Review the [security boundaries](SECURITY.md#trust-boundaries) internally against Linux tests for control ownership, sharing, mobile input, automation, clipboard access, plugins and private files. The [guide for the outside review](docs/security-review.md#promises-to-test) lists each promise with its code and test.
- [x] Enable [private vulnerability reporting](https://github.com/gladoffice/gladterm/security/advisories/new) and verify the public entry point and sign-in requirement.
- [x] Review the final alpha artifacts for private material. The [archive check](scripts/check_archive.py) verifies the package inventory, executable architecture, local build paths and embedded launcher and file artwork.
- [x] Include dependency license texts, source information and credits in the local preview. Check for local builder paths.
- [x] Verify normal shell behavior with custom startup, aliases and flags. Test Claude Code and Codex with the original programs. Switching back to Terminal must preserve input, approvals and the running process.
- [x] On X11 and Wayland, type and edit with a CJK input method, paste multiline text, navigate tabs and close panels without a mouse. Check visible focus, contrast and large fonts. Verify the title bar with AT-SPI and Orca.
- [x] Exercise reconnect, detach, restore and daemon restart with reused session IDs. Check SSH handoff with drafts and scrolled history, including competing controllers.
- [x] Verify one-time LAN pairing, disconnect and revocation across isolated Linux network namespaces.
- [x] Prepare [Linux installation and rollback instructions](docs/linux-release.md), supported environments, [preview notes and limitations](docs/alpha-notes.md) and a local archive with a checksum.
- [x] Verify installation, live upgrades and removal for all five [Linux formats](docs/linux-release.md#choose-a-package) on x64 and ARM64, including AppImage reconnection and pacman removal.
- [x] Run `python3 scripts/update_fonts.py --check` and update the bundled icon and emoji fonts. Repeat this before every release.
- [x] Let new Bash and Zsh tabs [mark prompts and commands](docs/startup.md#marks-of-prompts-and-commands) with OSC 133, so that `gladterm terminal run` and `gladterm events` know exit codes. The shell files of the user stay unchanged.
- [x] Allow [several custom keys](docs/guide/configuration.md) for one action.
- [x] Add [tab colors, duplicate tab and reopen closed tab](docs/guide/workspace.md#arrange-tabs-and-panes), each with a command.
- [x] Answer the [permission question](docs/cli.md#permissions-of-agents) of an agent with the keyboard. A shortcut that never reaches the terminal moves the focus into the card, with **Deny** selected first.
- [x] Show [SIXEL, Kitty animations and Unicode placeholders](docs/guide/terminal.md#show-pictures) in the terminal.
- [x] Add [OSC 99 notifications and the SGR pixel mouse](docs/vt.md#mode-1016-and-osc-99).
- [x] Expose terminal text, selection, Chat messages, composer and status to [assistive technology](docs/guide/terminal.md#use-a-screen-reader).
- [x] Speed up the search of saved conversations with a [private local index](docs/agents.md#the-local-index-of-conversations). On Linux it was tried with 7.9 GB of real transcripts and with changed, deleted and damaged files.
- [x] Cover the full keyboard path through launcher, menus, paste review, session picker and dialogs. Keep terminal Tab and Shift+Tab available to the running program. Verify focus restoration after closing overlays.
- [x] Name the computer, project and branch in Files and Git and [change the project of both](docs/guide/workspace.md#change-the-project-of-files-and-git) in one place.
- [x] Port the service, the command line and the desktop to [Windows](docs/windows.md). Package an unsigned installer and a portable ZIP for x64 and ARM64 and build them in the release workflow.
- [ ] Check the changes since dev.8 on the alpha.1 candidate in a real window on X11 and Wayland. Include commands and permission questions of an agent, moving files by drag with Undo, pasting while a program redraws, the empty Editor document, saved conversations, continuing agents after a restart, the status of agents in a plain shell, theme and icon imports, tool activity and Find in conversation in Chat, the search window, update notices, picture zoom and editing, pictures in the terminal, colors, copies and reopening of tabs, several keys for one action, OpenCode and Antigravity in Chat, the forms for questions and permission requests, the buttons and Git lists by keyboard, the list of notifications under the bell, the icon tabs of tool panes, Search staying open when the main window is minimized, and the project row of Files and Git.
- [x] Document the [command line](docs/cli.md), the [permissions of agents](docs/cli.md#permissions-of-agents) and the [views of Files](docs/guide/workspace.md#icons-list-and-details) in the guides, the [release notes](docs/alpha-notes.md#what-changed-in-alpha1) and both READMEs.
- [x] Add the [macOS](docs/macos.md#keyboard) shortcuts to the release notes and both READMEs. Compare the [action](docs/actions.md) and [command](docs/commands.md) references with the output of a CI build.
- [x] Publish the disk images for Intel and Apple silicon in the same release.
- [ ] Download the Intel image on a real Mac and open a window from the installed application.
- [x] Publish the Windows installer and ZIP for x64 and ARM64 in the same release.
- [ ] Install the Windows package on a real computer with Windows 11 on x64. Pass the SmartScreen warning, open a shell and Chat, update with a running session and uninstall. Start it once as administrator and check that it refuses.
- [x] Publish the reviewed Linux build, installation instructions and release notes. Verify the SHA-256 digests on GitHub.

## After alpha

- [ ] Try the index of conversations with real transcripts on macOS and Windows, and with more than 100 GB on Linux. With 105 GiB of made-up transcripts on Linux, a [benchmark](bench/conversations.md) passed, but the index reached its limit and most searches took minutes.
- [ ] Verify LAN pairing, revocation and a user-provided Cloudflare Tunnel on separate physical devices. The [test with network namespaces](mobile/README.md#run-the-tests) covers separate hosts on one computer.
- [ ] Finish the macOS port on Intel and Apple silicon and test it on real Macs, including macOS 11 and Apple silicon. Sign and notarize the DMG. The [Homebrew Cask](docs/packaging.md#homebrew) already offers the unsigned one.
- [x] Verify that an installed alpha.1 reports the next published release and shows the right update steps for each package format. For the Windows ZIP it leaves out `gladterm stop` and closing the windows. The [guide](docs/guide/README.md#update-or-uninstall) behind its button names both.
- [x] Try the marks of prompts and commands with the development version of Zsh 5.10 and on macOS. The [tests of Zsh](tests/test_shell_marks.py) pass with both.
- [ ] Test Windows 10, a real SSH host and a screen reader such as NVDA on Windows.
- [x] Let `gladterm tab reopen` [open an older local tab](docs/guide/workspace.md#reopen-a-closed-tab) when the tab closed last belongs to another host. The shortcut still reopens the last tab of any host.
- [x] Run the [desktop test for hosts](native-ui/tests/hosts.py) in CI with [a private SSH server](tests/ssh_tunnel.py). It covers the SSH connection of a closed and reopened tab.
- [x] Check color emoji, flags and one-column symbols such as ⏺ and ✻ in the terminal and Chat on macOS. The font order names Apple Color Emoji. Still open: ⚡ in Chat code blocks and the Nerd Font branch icon.
- [x] Name the [launcher icon that has the keyboard](docs/guide/workspace.md#launch-a-tab-or-split).
- [ ] Hold Enter on a permission question on a real Mac. A repeat must never answer it. [Tests](native-ui/tests/ime_wayland.py) cover X11 and Wayland with Fcitx5, and GPUI passes on the repeat flag of macOS and Windows.
- [x] Let a [screen reader](docs/guide/terminal.md#use-a-screen-reader) follow the selected answer of a permission question and of a paste review.

## Before beta

- [x] Prepare [every package channel](docs/packaging.md#package-channels): WinGet, Scoop, AUR, Snap, apt and dnf. All of them install, update and remove 1.0.0-alpha.1 on GitHub's runners. Flatpak and Flathub are not planned.
- [ ] Submit GladTerm to WinGet, Scoop, AUR and the Snap Store and set up packages.gladterm.com. The Snap Store reviews classic confinement by hand and needs the account of a maintainer.
- [x] Extend [Claude Code and Codex replay](docs/chat-adapters.md#replay-claude-code-and-codex) beyond drafts, approval and rejection. Track missing or duplicate turns, text and tool accuracy, and status transitions by CLI version. Fail on any false permission to send or approve. The [comparison with the real program](docs/chat-adapters.md#compare-with-the-real-program) passes with Claude Code 2.1.357 and Codex 0.179.0 on Linux.
- [x] Start the 16 terminal agents that nobody had tried with their real program. All 16 started on GitHub's runners, and 11 took a turn with a test model.
- [ ] Test Amp, Cursor, Devin, Droid and Kiro after login. Check a turn, the status and the options that [Settings warns about](native-ui/src/agents/options.rs).
- [ ] Have a person use GladTerm with VoiceOver on a real Mac.
- [ ] Try GladTerm on a real Windows PC with two screens. Follow the [trial of 15 minutes](docs/windows-trial.md), which also covers signing out with unsaved work.
- [x] Open a known file from a folder without the right to list it on macOS. The [test on Unix](native-ui/src/views/navigation.rs) passed on macOS 15. Versions 11 and 12 were not tried.
- [x] Check a macOS logout [with a full disk](native-ui/tests/macos.sh). It keeps the last good layout.
- [ ] Check a macOS logout with a state folder that hangs. A frozen disk also stops the tool that sends keys on GitHub's runners. On Linux the window works on and closes.
- [ ] Sign in to Claude Code or gh on a real Mac whose service was started over SSH. Check folder links and SSHFS names there too.
- [x] Try the exchange of plugin folders on Windows. [A test](native-ui/src/packages/installer.rs) keeps a file open during an update and a removal. It passed there.
- [x] Try OSC 99 notifications and the pixel mouse [over a real SSH connection](native-ui/tests/mixed_hosts.py). The mouse was checked in a split of two hosts at the scales 1, 1.25 and 1.5 on X11, notifications at scale 1.
- [x] Try OSC 99 notifications and the pixel mouse on macOS in a [real window](native-ui/tests/macos.sh). Notifications were checked inside the window and in the list, not in the Notification Center.
- [x] Compare the speed of plain text output [before and after the picture protocols](bench/daemon.md#plain-output-before-and-after-the-picture-protocols). The service shows no clear change.
- [x] Name Kitty's `rowcolumn-diacritics.txt` in [NOTICE.md](NOTICE.md#dependency-inventory).
- [x] Support [Files multi-selection](native-ui/tests/file_moves.py) across folders with shared actions, mixed permissions, the total size of selected files and conflict checks before moving entries.
- [x] Support [indentation-based code folding](docs/guide/editing.md#fold-code-in-the-file-editor) without an LSP. Verify nested blocks, navigation, selection and editing in [the desktop test](native-ui/tests/file_folds.py).
- [x] Fold Markdown headings and fenced code, fold all blocks or to a level, and keep folds through undo and reloads. Verify it in [the desktop test](native-ui/tests/file_folds.py).
- [x] Load large UTF-8 files [one page at a time](docs/guide/large-files.md) and [save edits without changing other pages](native-ui/tests/file_segments.py).
- [ ] Have a person use GladTerm with Orca on a real desktop. Follow the [trial of 20 minutes](docs/screen-reader-trial.md), which also covers VoiceOver and NVDA. Check the announcements during updates and that no hidden or sensitive content is read.
- [x] Make session management and project navigation distinct and discoverable. Verify local and remote file scope, nested projects and Git views in [the scope test](native-ui/tests/navigation_scope.py) and [the project test](native-ui/tests/project_line.py).
- [ ] Repeat the [50- and 100-tab benchmarks](bench/desktop.md) on an idle host with a hardware GPU. Measure input latency, CPU, RSS and GPU use with active, hidden and idle terminals. On an idle host with software rendering, [beta.1 showed no clear change from alpha.1](bench/desktop.md).
- [x] Test [slow mounts, heavy redraws, long histories and an interrupted journal rotation](tests/test_stress.py) without stalls in unrelated sessions.
- [x] Test remote reconnection, observer promotion, custom sockets, workspace restoration and mixed hosts [under concurrent use](native-ui/tests/mixed_hosts.py). `terminal send` and `agent message` are refused while a client on another device controls the terminal, also when it takes over from a running script. A window does not pass `terminal send`, `agent message` or `agent draft` on to a terminal of another host.
- [x] Exercise plugin [failures, upgrade and removal during active work](native-ui/tests/plugin_packages.py), also in two windows and two processes. Verify [long Chat sessions, partial events and approvals](native-ui/tests/long_agents.py) with Claude Code 2.1.357 and Codex 0.179.0.
- [ ] For any included mobile preview, test rotation, keyboard resizing, CJK composition, changed prompts during touch, cancellation and reconnection on real devices. The [emulator and simulator tests](mobile/README.md#run-the-tests) cover these without real keyboards, networks and touch screens. Follow the [steps for a phone](mobile/README.md#check-on-a-phone).

- [x] Build and test the changes of 2026-12-31 on Linux, macOS and Windows. They were [read as whole paths](docs/reviews.md). GitHub's checks for all three systems pass on `f2aefd29`.
- [x] Try the real programs once with the beta candidate: Claude Code 2.1.357 with `/fork` and `/tui` followed by a message from Chat, and **Ctrl+Z** in Codex 0.179.0 and OpenCode 2.6.6. This was a trial by script on Linux. Dialogs of Claude Code without a hook have [a test](native-ui/tests/claude_dialog.py).
- [x] Update an installed 1.0.0-alpha.1 to the beta once with each package format. A [workflow](.github/workflows/published-updates.yml) did this with the published files on GitHub's runners, x64 and ARM64. Nobody has tried it on a real desktop.
- [x] Before the tag: translate the release notes, build the preview packages by hand on `main` and see the website run pass. Follow the [release steps](docs/packaging.md).
- [x] Update the Homebrew tap by hand right after the release if the secret `HOMEBREW_TAP_KEY` is not set. It offers `v1.0.0-beta.1`.

## After beta

- [x] Let Files, Editor, Search and Git read the project of an SSH session on its host without a mount, and save texts there with a check for conflicts.
- [x] Measure what stays of a shell prompt when the window is resized. After ten changes of the width, only Bash 5.0 and 5.1 left copies, of a one-line prompt wider than the window. [The guide](docs/guide/troubleshooting.md#bash-leaves-text-behind-after-resizing) says so. Bash 5.2 and 5.3 and Zsh 5.8 to 5.9 left none, with both engines and with or without prompt marks.

## Before the first stable release

- [x] Accept or fix the five rarer findings that the [reviews](docs/reviews.md) list as known and left. All five are accepted for the reasons given there.
- [ ] Sign the Windows programs and publish the installers through [WinGet](docs/packaging.md#winget).
- [x] Check flags, color emoji and one-column symbols such as ⏺ and ✻ in the terminal and Chat on Windows. GladTerm names the bundled Noto Color Emoji there because Segoe UI Emoji has no flags.
- [x] Check keycaps such as 1️⃣, joined people and the flag of England. All systems draw each as one emoji. Without its emoji mark, macOS draws a keycap as text. The test `emoji_sequences_are_joined` runs on every system.
- [ ] Have an independent third party review session control, remote and mobile consent, automation, clipboard access, plugins, logs and permissions. Review the findings and verify fixes with the reviewer.
- [ ] Resolve outstanding data loss, unintended input, accessibility and stability blockers. Revisit the independent review after changes to trust boundaries.
- [x] Document [supported platforms, updates and the promises for 1.0.0](docs/compatibility.md): command line, automation, configuration, plugins and the daemon protocol. Reserve `1.0.0` for a stable public contract.
- [x] Verify backup, upgrade and rollback on Linux between dev.8, alpha.1 and the beta, including older clients and retained sessions. [upgrade.py](tests/upgrade.py) repeats it for alpha.1 and later.
- [ ] Exercise clean installs and long daily-use sessions on real computers. The [workflows](docs/packaging.md#which-systems-the-workflows-cover) cover containers and hosted runners. A [driver](bench/day.md) packs a day of use into about an hour.
- [ ] Rebuild and verify the artifacts of the stable release in CI. Check signatures, provenance, dependencies, third-party notices, published checksums, user documentation and the process for reporting regressions. All 16 packages of 1.0.0-alpha.1 passed, but the ones for macOS and Windows have no developer signature.
