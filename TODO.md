# Release checklist

GladTerm follows [Semantic Versioning](https://semver.org/). The first planned Linux preview is `0.1.0-alpha.1`. Its version is in the source tree. A release needs a reviewed tag and a published artifact. Development builds are not releases.

Use this list for release decisions and issues for individual bugs. Check an item only after a maintainer verifies the outcome on the release candidate. Keep one item per outcome. Windows and macOS desktop releases have separate schedules.

## Before the first public alpha

- [x] Give the CLI a version that matches the Rust packages. Run `./gladterm --version` without a service.
- [x] Add [contributing instructions](CONTRIBUTING.md), issue forms, a pull request template, a [security policy](SECURITY.md) and [third-party notices](NOTICE.md).
- [ ] Run [Linux CI](.github/workflows/ci.yml) from a clean GitHub checkout.
- [x] Test Linux installation in an isolated account, launch a shell, upgrade with a live session, remove the installation without losing data and reinstall the previous build.
- [ ] Complete an independent review of control ownership, remote and mobile consent, automation, clipboard, plugins, logs and permissions. Enable and test a private reporting channel before opening the repository.
- [ ] Verify rights for source assets, product marks and screenshots or replace them. Resolve remaining attribution questions in [NOTICE.md](NOTICE.md) and review the public archive for private material.
- [x] Include dependency license texts, source information and credits in the local preview. Check for local builder paths.
- [x] Verify normal shell behavior with custom startup, aliases and flags. Test Claude Code and Codex with the original programs. Switching back to Terminal must preserve input, approvals and the running process.
- [x] On X11 and Wayland, type and edit with a CJK input method, paste multiline text, navigate tabs and close panels without a mouse. Check visible focus, contrast and large fonts. Verify the title bar with AT-SPI and Orca.
- [x] Exercise reconnect, detach, restore and daemon restart with reused session IDs. Check SSH handoff with drafts and scrolled history, including competing controllers.
- [x] Verify one-time LAN pairing, disconnect and revocation across isolated Linux network namespaces.
- [ ] Verify LAN pairing, revocation and a user-provided Cloudflare Tunnel on separate physical devices.
- [x] Prepare [Linux installation and rollback instructions](docs/linux-release.md), supported environments, [preview notes and limitations](docs/alpha-notes.md) and a local archive with a checksum.
- [ ] Publish the reviewed Linux build, corresponding instructions, release notes and checksums.

## Before beta

- [ ] Replay sanitized Claude Code and Codex recordings in CI against reviewed expectations. Track missing or duplicate turns, text and tool accuracy, and status transitions by CLI version. Fail on any false permission to send or approve.
- [ ] Evaluate [OSC 7501 program status](https://contour-terminal.org/vt-extensions/program-status/) as an optional input to session activity. Test conflicting reports, clearing, program exit and replay. Keep Sessions and Chat consistent, preserve completion notices in Inbox and never authorize input from a status report.
- [ ] Align Reader rows across redraws and reparse only changed turns. Compare with full parsing after resize, resume and scrollback replacement. Preserve intentional repeats and CJK wrapping, verify the original grid stays intact and measure latency and memory on long histories.
- [ ] Cover the full keyboard path through launcher, menus, paste review, session picker and dialogs. Keep terminal Tab and Shift+Tab available to the running program. Verify focus restoration after closing overlays.
- [ ] Expose terminal text, selection, Chat messages, composer and status to assistive technology. Check real announcements during updates without reading hidden or sensitive content.
- [ ] Make session management and project navigation distinct and discoverable. Verify local and remote file scope, nested projects and Git views.
- [ ] Measure input latency, CPU, RSS and GPU use with 50–100 active, hidden and idle terminals. Test slow mounts, heavy redraws, long histories and interrupted journal rotation without stalls in unrelated sessions.
- [ ] Test remote reconnection, observer promotion, custom sockets, workspace restoration and mixed hosts under concurrent use. Verify explicit ownership before every automated write.
- [ ] Exercise plugin failures, upgrade and removal during active work. Verify long Chat sessions, partial events and approvals with supported harness versions.
- [ ] For any included mobile preview, test rotation, keyboard resizing, CJK composition, changed prompts during touch, cancellation and reconnection on real devices.

## Before the first stable release

- [ ] Resolve outstanding data loss, unintended input, accessibility and stability blockers. Revisit the independent review after changes to trust boundaries.
- [ ] Document supported platforms, upgrade policy, public API scope and compatibility guarantees for CLI, automation, configuration, plugins and the daemon protocol. Reserve `1.0.0` for a stable public contract.
- [ ] Verify backup, upgrade and rollback across supported versions, including older clients and retained sessions. Exercise clean installs and long daily-use sessions on the supported hardware matrix.
- [ ] Rebuild and verify release artifacts in CI. Check signatures, provenance, dependencies, third-party notices, published checksums, user documentation and the process for reporting regressions.
