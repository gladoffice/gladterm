# GladTerm for Linux · v1.0.0-alpha.0.dev.1 pre-alpha

[Download the Linux pre-alpha](https://github.com/gladoffice/gladterm/releases/tag/v1.0.0-alpha.0.dev.1) for x86-64 Linux. Download just one package. The GitHub source archives do not include binaries. An independent third-party security review is planned before beta. Keep another terminal installed for recovery.

## What to try

- Start a build, close the window and run `gladterm` to return to the same shell.
- Hover over **+** for programs or **New pane** for tools to [open a tab or split](guide/workspace.md#launch-a-tab-or-split). Search tabs and terminal history from the title bar.
- Press **F6** to switch between the original terminal and Chat. The original CLI still handles sign-in and approvals.
- Use [SSH](remote.md) to watch or control a session from a second Linux desktop.

## Choose a package

All three packages use the same executables built on Ubuntu 24.04.

- **tar.gz** installs into your home directory without administrator privileges. It also supports [Daily](daily.md).
- **deb** and **rpm** install `/usr/bin/gladterm` and a desktop entry for all users. Your package manager checks library versions. An existing `~/.local/bin/gladterm` can take precedence. Check `command -v gladterm` before switching methods. Both methods share the regular profile.

## Verify the download

The original **v1.0.0-alpha.0.dev.1** release predates build attestations. For this release, compare the SHA-256 digest under **Assets** on GitHub with the output of `sha256sum` in your download directory. For example, to check the Debian package, run

```bash
sha256sum gladterm-1.0.0-alpha.0.dev.1-linux-amd64.deb
```

Compare all 64 hexadecimal characters with the value after `sha256:` on GitHub. If they differ, stop and download the package again.

For later releases, verify the signed build provenance before installing. Use the command in the release notes with [GitHub CLI](https://cli.github.com/manual/gh_attestation_verify). You can also run the following for any of the three formats. Enter the tag from the release page, including its initial `v`.

```bash
read -rp 'Release tag: ' tag
read -rp 'Downloaded filename: ' file
gh attestation verify "$file" --repo gladoffice/gladterm \
  --signer-workflow gladoffice/gladterm/.github/workflows/preview.yml \
  --source-ref "refs/tags/$tag"
```

Check that the tag matches the release you chose. If verification fails, stop and check the filename and tag before downloading again. GitHub stores the signed provenance separately. Installing a local package with `apt` or `dnf` does not run this check.

## Install a system package

After checking the digest, run the commands for your distribution from the download directory. Keep another terminal available and save your work before changing versions.

### Ubuntu and Debian

```bash
sudo apt install ./gladterm-1.0.0-alpha.0.dev.1-linux-amd64.deb
```

### Fedora

```bash
sudo dnf install ./gladterm-1.0.0-alpha.0.dev.1-linux-x86_64.rpm
```

Start `/usr/bin/gladterm open` as your regular user. For upgrades or removal, [stop the daemon](#switch-the-daemon) first. Install a newer package with the same commands, or remove it with `sudo apt remove gladterm` or `sudo dnf remove gladterm`. User configuration stays in your home directory.

## Install a preview archive

Use a trusted build for x86-64 Linux. You need Bash, a graphical session, a working graphics driver, system fonts and the XCB and xkbcommon runtime libraries. The desktop runs under X11 or Wayland. The glibc requirement depends on the builder. For example, the Ubuntu 26.04.1 reference desktop uses glibc 2.43 symbols. Run `getconf GNU_LIBC_VERSION` to check your machine. If a binary reports a missing GLIBC version, build from source on that machine or use a compatible build. Do not replace your system libraries for this preview.

[Verify the download](#verify-the-download) before extracting the archive.

```bash
bundle=gladterm-1.0.0-alpha.0.dev.1-linux-x86_64
tar -xzf "$bundle.tar.gz" &&
    "./$bundle/scripts/install.sh" &&
    ~/.local/bin/gladterm open
```

After a successful install, type `pwd` in the new shell. Close its tab. In **Sessions**, select that shell and press **Enter** to return to the same process.

Install as your own user. Keep the extracted directory for uninstalling or rolling back. The archive includes [preview notes](alpha-notes.md), LICENSE, NOTICE.md, SECURITY.md, THIRD-PARTY-LICENSES.txt, [theme credits](../licenses/theme-licenses.txt) and font licenses in `assets/fonts/`. Source and development guide links in these documents refer to the full repository.

## Build a preview archive

From a clean source checkout with the desktop dependencies and Rust 1.100.1 active, run the following. The script stops if Git reports local changes, then records the commit that `gladterm --version` prints. For a source tree without Git, set `GLADTERM_BUILD_COMMIT` to the commit it came from. The test needs Xvfb, xauth, xdotool and a software graphics driver such as Mesa Lavapipe.

```bash
scripts/package-linux.sh
tests/linux-preview.sh target/dist/*.tar.gz
```

Pass a previous extracted build directory as the second test argument to verify a live upgrade and launch a shell after rollback. For example, run `tests/linux-preview.sh target/dist/*.tar.gz /path/to/previous-build`. The test runs a temporary installation with a private home and X server. Only use archives you trust. To build both system packages from this archive on Ubuntu, install `dpkg-dev rpm rpm2cpio cpio desktop-file-utils` and run the following.

```bash
scripts/package-formats.sh target/dist/*.tar.gz
tests/linux-packages.sh target/dist 1.0.0-alpha.0.dev.1
```

The [Linux preview packages workflow](../.github/workflows/preview.yml) builds and tests all three packages. A manual run keeps the files under Actions for seven days. Run it on `main` to test attestation and verification without publishing a release. For these builds, verify with `--source-ref refs/heads/main` and `--source-digest` followed by the full commit ID from the run.

To publish, wait for **GladTerm Linux** to pass on `main`, then push the matching `v` tag for an alpha, beta or release candidate. Publication requires a matching version, successful CI for the commit, valid package checksums and verified build provenance for all three files. The checksum files stay in Actions. Regular branch pushes do not publish downloads.

## Install from source

The target is Linux with X11 or Wayland and a working Vulkan or OpenGL driver. The reference build used Ubuntu 26.04.1 on x86-64. Install the [build dependencies](guide/README.md#build-and-install) and [Rust 1.100.1 for the desktop](../native-ui/README.md#build-and-run). From the repository root, run these as your own user.

```bash
cargo build --release --locked
./native-ui/build.sh
./scripts/install.sh
~/.local/bin/gladterm --version
~/.local/bin/gladterm open
```

You should see a shell. Run `pwd`, close the entire window, then run `~/.local/bin/gladterm` from your original terminal. The shell should reopen with the output of `pwd` still visible.

The regular install shares sessions and settings with the source checkout. To keep your working terminals separate, follow the [Daily instructions](daily.md) instead. Updating the regular install leaves Daily alone.

## Upgrade without interrupting work

Keep the previous extracted directory or working checkout and its built files. If you have no earlier build, uninstalling is your recovery option. Before updating, privately back up the `gladterm` directories under `${XDG_CONFIG_HOME:-$HOME/.config}` and `${XDG_STATE_HOME:-$HOME/.local/state}` if present. They can contain sensitive data. This backup cannot restore running processes.

Extract the new archive in a separate directory or build both components in a separate checkout. When switching between different preview builds, first run `./scripts/install.sh --uninstall` from the previous directory to remove retired helpers. This leaves running programs, settings and saved layouts in place. If it reports extra files, inspect them before continuing. Then run `./scripts/install.sh` from the new directory. You can reinstall the same build directly. Existing windows and the daemon keep their loaded code. The CLI version identifies the installed launcher only. If you still need an active session, keep the old window open and postpone switching the daemon.

### Switch the daemon

For a system package, use `/usr/bin/gladterm` in place of `~/.local/bin/gladterm` below.

1. From another terminal, run `~/.local/bin/gladterm list --details`. Check with anyone using these sessions remotely.
2. Save your work, exit programs normally and copy any output you need. Remove each finished session from **Sessions**. **Ending a session discards its history and can terminate running programs.**
3. Close GladTerm windows. Once the list is empty, run `~/.local/bin/gladterm stop`. If it reports remaining sessions, inspect them before continuing.
4. For an upgrade, launch GladTerm again. For removal or rollback, leave it stopped.

## Remove or roll back

For a system package, use the [package manager](#install-a-system-package). For a per-user install, use the extracted directory or checkout that installed the **current** build. With the daemon stopped, run the following there.

```bash
./scripts/install.sh --uninstall
```

This removes the installed application, menu entry and icon. Configuration, plugins and saved layouts remain. If the installer reports extra files in its install directory, inspect and move the files you want to keep before continuing.

For rollback, now run `./scripts/install.sh` from the saved **previous** directory. Installing old files directly over a newer build can leave helpers that the old uninstaller does not recognize. Restore your private configuration and state copies if the older build cannot read the new settings. Keep the newer files separately. Launch `~/.local/bin/gladterm open` and check a new shell.

## Known limits

- A session survives closing the window only while its daemon runs. Rebooting ends sessions, and signing out may stop them.
- Use matching desktop and host builds. After a network interruption, inspect the live terminal before sending anything again. A previous submission may have reached the program.
- Agent features depend on the program and launch method. Return to Terminal to review an unfamiliar prompt or approval.
- Screen reader coverage is incomplete, especially terminal text and Chat. See the [release checklist](../TODO.md) and [troubleshooting guide](guide/troubleshooting.md).
