# GladTerm for Linux · v1.0.0-alpha.0.dev.8 pre-alpha

These instructions target **v1.0.0-alpha.0.dev.8** on x64 and ARM64 Linux. Check [GitHub Releases](https://github.com/gladoffice/gladterm/releases) for available builds. Choose one package and follow the instructions linked from its release page. The GitHub source archives do not include binaries. An independent third-party security review is planned before beta. Keep another terminal installed for recovery.

## What to try

- Run `gladterm`, start a build and close the window. Choose **Keep running** and run `gladterm` again to return to the same shell.
- Hover over **+** for programs or **New pane** for tools to [open a tab or split](guide/workspace.md#launch-a-tab-or-split). Search tabs and terminal history from the title bar.
- Press **F6** to switch between the original terminal and Chat. The original CLI still handles sign-in and approvals.
- Use [SSH](remote.md) to watch or control a session from a second Linux desktop.

## Choose a package

The release workflow builds the executables once per architecture on native Ubuntu 24.04 runners. All five formats use the same binaries for a given CPU. Run `uname -m` before downloading.

| Output | Download label | DEB suffix | Other formats |
| --- | --- | --- | --- |
| `x86_64` | x64 | `amd64` | `x86_64` |
| `aarch64` | ARM64 | `arm64` | `aarch64` |

The commands below show x64 filenames. For ARM64, substitute the suffix from the second row. All formats require compatible system libraries, a graphics driver and an X11 or Wayland desktop. An AppImage still needs a compatible glibc and the XCB and xkbcommon runtime libraries.

- **tar.gz** installs into your home directory without administrator privileges. It also supports [Daily](daily.md).
- **AppImage** runs without sudo or a desktop entry. It shares the regular profile.
- **deb**, **rpm** and **pkg.tar.zst** install `/usr/bin/gladterm` and a desktop entry for all users. Your package manager checks library versions. An existing `~/.local/bin/gladterm` can take precedence. Check `command -v gladterm` before switching methods. All regular installations share settings and sessions.

[Flatpak and Snap packages](#flatpak-and-snap) exist for testing. They are not part of a release or in any store.

## Verify the download

Since **v1.0.0-alpha.0.dev.2**, the release workflow requires signed build provenance for every published binary package. In the download directory, run the following [GitHub CLI command](https://cli.github.com/manual/gh_attestation_verify). Replace the Debian filename with the exact name of your download.

```bash
gh attestation verify gladterm-1.0.0-alpha.0.dev.8-linux-amd64.deb \
  --repo gladoffice/gladterm \
  --signer-workflow gladoffice/gladterm/.github/workflows/preview.yml \
  --source-ref refs/tags/v1.0.0-alpha.0.dev.8
```

This checks that the downloaded file came from GladTerm's packaging workflow for this release tag. If verification fails, stop and check the filename and tag before downloading again. GitHub stores the signed provenance separately. Installing a local package with `apt`, `dnf` or `pacman` does not run this check.

You can also compare the output of `sha256sum` with the SHA-256 digest under **Assets** on the release page. The earlier **v1.0.0-alpha.0.dev.1** release only supports this digest check.

## Install with the website script

The installer detects x64 or ARM64, downloads the published Linux tarball, checks its SHA-256 digest and runs the installer in the archive. It needs Bash, curl, tar, gzip and GNU core utilities. Run it as your regular user.

```sh
curl -fsSL https://gladterm.com/install.sh | sh
```

The pipe executes code from the website. To read the exact script before running it, save it with `curl -fsSL https://gladterm.com/install.sh -o install.sh`, inspect it and run `sh install.sh`. For an independent check of the signed build provenance, [verify the archive yourself](#verify-the-download) and use the manual archive instructions.

Open **GladTerm** from the app menu or run `~/.local/bin/gladterm`. The installer leaves your shell configuration, running sessions and Daily installation alone. If `gladterm` starts a different build, check `command -v gladterm` and your `PATH`.

To update, [switch the daemon](#switch-the-daemon) and run the website command again. To uninstall, stop the daemon and run `sh install.sh --uninstall` with the saved script or use the following command. Removal downloads the verified archive to run its uninstaller. Your settings and layouts stay in place.

```sh
curl -fsSL https://gladterm.com/install.sh | sh -s -- --uninstall
```

## Run or install with Nix

With [Nix](https://nixos.org/download/) and the `nix-command` and `flakes` features enabled, run GladTerm without adding it to your profile.

```sh
nix run github:gladoffice/gladterm
```

To keep the launcher in your profile, use [nix profile add](https://nix.dev/manual/nix/stable/command-ref/new-cli/nix3-profile-add.html). You can then use `gladterm` directly.

```sh
nix profile add github:gladoffice/gladterm
gladterm --version
```

The flake uses the same published x64 or ARM64 archive as the website installer. Nix checks the archive and adjusts the executables to find libraries in the Nix store. First use may also download graphics libraries. A graphical desktop is required to open a window. On a headless machine, `nix run github:gladoffice/gladterm -- --version` checks the CLI.

Before upgrading or removing the profile entry, [stop the daemon](#switch-the-daemon) using `gladterm stop`. Check the entry name with `nix profile list`, then use `nix profile upgrade gladterm` or `nix profile remove gladterm`. Settings and session data use the regular GladTerm profile.

## Install a system package

**Upgrading from dev.3?** Its deb and rpm packages installed `/usr/lib/gladterm` with permissions `0700` and owner `root`, blocking ordinary users. Starting with dev.4, system packages use `/usr/libexec/gladterm` with permissions `0755`. The launcher stays at `/usr/bin/gladterm`. Use the usual package upgrade command below. Never run the desktop with sudo.

Verify the download and save your work. For a working installation, [stop the daemon](#switch-the-daemon) before upgrading. Run the command for your distribution from the download directory.

### Ubuntu and Debian

```bash
sudo apt install ./gladterm-1.0.0-alpha.0.dev.8-linux-amd64.deb
```

### Fedora

```bash
sudo dnf install ./gladterm-1.0.0-alpha.0.dev.8-linux-x86_64.rpm
```

### Arch Linux and Arch Linux ARM

```bash
sudo pacman -U ./gladterm-1.0.0alpha.0.dev.8-1-x86_64.pkg.tar.zst
```

The package version omits the dash before `alpha` because pacman reserves a dash for the package release number. The CLI still displays the original version. GitHub provides a build attestation instead of a pacman signature. If your local policy requires signed packages, use the verified tar.gz archive or AppImage.

Start `/usr/bin/gladterm` as your regular user. Find notices and licenses in `/usr/share/doc/gladterm/`.

## Run an AppImage

After [verifying the download](#verify-the-download), run these commands from its directory as a regular user.

```bash
image=./gladterm-1.0.0-alpha.0.dev.8-linux-x86_64.AppImage
chmod +x "$image"
"$image"
```

If FUSE is unavailable, run `"$image" --appimage-extract-and-run`. To list sessions, run `"$image" list`. Each build caches its programs under `${XDG_CACHE_HOME:-$HOME/.cache}/gladterm/appimage/` so the daemon can use them after the image unmounts.

To upgrade, download and verify the new file under its own name, make it executable and launch it. If you use a fixed filename, rename the new file over the old one in the same directory. Writing directly to a mounted image can fail with `Text file busy`. Keep the cache while any AppImage sessions are running.

Each build adds its own folder to the cache, and GladTerm never deletes old ones. To free space, [stop the daemon](#switch-the-daemon) and close every AppImage window, then delete the `appimage` cache directory. The next launch copies its programs again.

To remove the app, [stop the daemon](#switch-the-daemon) with the same AppImage, delete the downloaded file and remove the AppImage cache directory once no builds are running.

## Flatpak and Snap

These formats are for testing. The [Flatpak and Snap workflow](../.github/workflows/sandbox.yml) wraps the tested x64 and ARM64 programs and keeps the files under Actions for seven days. They are not attached to releases, signed or submitted to Flathub or the Snap Store. Both need the same [host libraries](#install-a-preview-archive) as the archive and share its settings and sessions.

**Neither format isolates GladTerm.** A terminal has to start your own shell with your own tools, which means it can do everything you can. Choose these formats for their installation and updates, not for a sandbox.

### Install or upgrade

The Flatpak needs the [Flathub remote](https://flathub.org/setup), from which Flatpak installs the Freedesktop runtime. The snap needs `sudo` and a system that supports classic snaps. `--dangerous` means that the file does not carry a signature from the store. The same command upgrades an existing installation.

```bash
flatpak install --user ./gladterm-1.0.0-alpha.0.dev.8-linux-x86_64.flatpak
flatpak run com.gladterm.GladTerm
```

```bash
sudo snap install --classic --dangerous ./gladterm-1.0.0-alpha.0.dev.8-linux-x86_64.snap
gladterm
```

Running shells and windows survive an upgrade and keep their old programs. A new window can use the old service, but some commands refuse to run until you [switch the daemon](#switch-the-daemon). Use `flatpak run com.gladterm.GladTerm stop` or `/snap/bin/gladterm stop`.

### Remove

[Stop the daemon](#switch-the-daemon) first. Then run `flatpak uninstall --user com.gladterm.GladTerm` or `sudo snap remove gladterm`. Settings and layouts stay in your home directory. So do the program copies below, which you can delete once no session or window uses them. Each build adds a folder, and GladTerm never deletes old ones.

- Flatpak: `~/.var/app/com.gladterm.GladTerm/data/programs/`. `flatpak uninstall --delete-data` deletes it as well, even below a running session.
- Snap: `${XDG_CACHE_HOME:-$HOME/.cache}/gladterm/snap/`

### How they work

A session outlives its window, and the daemon starts helpers later. An update or removal by Flatpak or snapd deletes the files of the old version. The [launcher](../scripts/run-copy.sh) therefore copies each build to a folder of your own and starts it there, as the AppImage does. Where systemd manages your session, the programs run in their own scope, so neither package manager counts them as a part of the app or ends them with it.

**Flatpak.** The daemon, the window and every shell run on the host. The sandbox holds only the launcher, which calls `flatpak-spawn --host`. This uses the `org.freedesktop.Flatpak` permission, the interface of the Development portal. The other possible designs were worse:

- With the daemon in the sandbox, only the shells would run on the host. They would use a terminal from another device namespace, and the daemon could not see their processes. It would lose the current folder, the program in the foreground and agent status.
- With only the window in the sandbox, Files and the Editor would show the `/usr` and `/etc` of the runtime instead of yours. Git, SSH, SSHFS and preview tools would each need a detour to the host.

The cost is that the runtime, a download of 260 MB, only runs the launcher, and that it cannot replace missing host libraries. Host programs get the environment of your desktop session. Variables set only in the terminal that runs `flatpak run` do not reach them. The home directory must allow running programs.

**Snap.** Strict confinement cannot start your shell with your tools, so the snap uses classic confinement. Its programs see the normal file system. The launcher removes the `SNAP` variables, so shells do not take themselves for a part of the snap. Shells keep the AppArmor label of the snap. Its profile only reports and blocks nothing.

SSH, agent discovery and the [service socket](architecture.md) work as in the archive, because the same programs run on the host.

### Before a store submission

- **Flathub** [requires](https://docs.flathub.org/docs/for-app-authors/requirements) a build from source, does not take development snapshots and usually refuses apps that rely on host components. Its [linter](https://docs.flathub.org/docs/for-app-authors/linter) reports access to `org.freedesktop.Flatpak`. A submission needs an exception for the whole design, proof that we control `gladterm.com` and a manifest written by a person. Flathub does not accept manifests written with AI.
- **Snap Store** [accepts terminal emulators](https://snapcraft.io/docs/reference/administration/reviewing-classic-confinement-snaps/) as a category for classic confinement. A person reviews the request in the Snapcraft forum and also vets the publisher. The name `gladterm` must be registered first. An automatic refresh does not end sessions, but it adds a program copy every time.

### Build and test

Take a DEB from a packaging run or a release. The script needs `flatpak`, `appstreamcli compose` and `snap`.

```bash
scripts/package-sandbox.sh ./gladterm-1.0.0-alpha.0.dev.8-linux-amd64.deb target/dist
```

[The test](../tests/sandbox-packages.sh) installs the previous release, starts a host shell, upgrades, reconnects, edits a file in the Editor, looks for an agent and removes the package. It changes the account that runs it, so it only runs on a hosted runner.

## Install a preview archive

Choose the archive for your CPU. You need Bash, a graphical session, a working graphics driver, system fonts and the XCB and xkbcommon runtime libraries. The desktop runs under X11 or Wayland. The release packages are built on Ubuntu 24.04 with glibc 2.39, so expect to need glibc 2.39 or later. A local build can require the newer version on its build machine. Run `getconf GNU_LIBC_VERSION` to check your machine. If a binary reports a missing GLIBC version, build from source on that machine or use a compatible build. Do not replace your system libraries for this preview.

[Verify the download](#verify-the-download) before extracting the archive.

```bash
bundle=gladterm-1.0.0-alpha.0.dev.8-linux-x86_64
tar -xzf "$bundle.tar.gz" &&
    "./$bundle/scripts/install.sh" &&
    ~/.local/bin/gladterm
```

After installation, open a shell with **Ctrl+Shift+T** and type `pwd`. Close its tab and choose **Keep running**. Press **Ctrl+Shift+O** to open Sessions, select that shell and press **Enter** to return to the same process.

Install as your own user. Keep the extracted directory for uninstalling or rolling back. The archive includes [preview notes](alpha-notes.md), LICENSE, NOTICE.md, SECURITY.md, THIRD-PARTY-LICENSES.txt, [theme credits](../licenses/theme-licenses.txt) and font licenses in `assets/fonts/`. The installer also puts the license and third-party notices in `~/.local/lib/gladterm/` or the [folder of Daily](daily.md#what-stays-separate). Source and development guide links in these documents refer to the full repository.

## Build a preview archive

From a clean source checkout with the desktop dependencies and Rust 1.100.1 active, run the following. The script stops if Git reports local changes, then records the commit that `gladterm --version` prints. For a source tree without Git, set `GLADTERM_BUILD_COMMIT` to the commit it came from. The packaging tests need Xvfb, xauth, xdotool and a software graphics driver such as Mesa Lavapipe. To build the other four formats, install the tools from the [release workflow](../.github/workflows/preview.yml), including makepkg, pacman, fakeroot, libarchive-tools, zstd and squashfs-tools. The AppImage step fetches a pinned Type 2 runtime and checks its SHA-256 digest.

```bash
scripts/package-linux.sh
archive=target/dist/gladterm-1.0.0-alpha.0.dev.8-linux-$(uname -m).tar.gz
tests/linux-preview.sh "$archive"
```

Pass a previous extracted build directory as the second test argument to verify a live upgrade and launch a shell after rollback. For example, run `tests/linux-preview.sh "$archive" /path/to/previous-build`. The test runs a temporary installation with a private home and X server. Only use archives you trust. To build and test the remaining four formats, run the following commands.

```bash
scripts/package-formats.sh "$archive"
tests/linux-packages.sh target/dist 1.0.0-alpha.0.dev.8
```

To test an upgrade, pass the directory containing the verified older packages for this architecture as the third argument to `tests/linux-packages.sh`. Keep just one previous version in that directory. The tests install each system package into a private root, start a terminal, check the Bash result on screen and remove the package. They check that the original shell survives an upgrade and that removal preserves user files. AppImage tests replace a private copy and reconnect to the running shell. The AppImage also includes the runtime source and instructions for rebuilding it.

Run the tests as an ordinary user. Local package transactions require unprivileged user namespaces. The [Linux preview packages workflow](../.github/workflows/preview.yml) tests all five formats on each native architecture. Its Ubuntu runners provide the runtime libraries and check Debian dependencies. The isolated RPM and pacman databases skip dependency resolution, so check dependency installation on Fedora and Arch separately.

A manual run keeps the files under Actions for seven days. Run it on `main` to test attestation and verification without publishing a release. For these builds, verify with `--source-ref refs/heads/main` and `--source-digest` followed by the full commit ID from the run.

Before publishing, confirm the minimum glibc version on the binaries from the workflow, not on a local build. Extract the archive for each architecture and run the following command inside it. Update the [glibc requirement](#install-a-preview-archive) if the highest version is not 2.39.

```bash
objdump -T target/release/* native-ui/target/release/gladterm-ui |
    grep -o 'GLIBC_[0-9.]*' | sort -Vu | tail -n1
```

To publish, wait for **GladTerm Linux** to pass on `main`, then push the matching `v` tag for an alpha, beta or release candidate. Publication requires a matching version, successful CI for the commit, valid package checksums and verified build provenance for the ten Linux packages and both macOS images. If a macOS build fails or its runner never starts, nothing is published, for Linux either. Choose **Re-run failed jobs**, which builds the tagged commit again. The release includes checksum files only for the macOS images. The others stay in Actions. Regular branch pushes do not publish downloads. If the release exists but the final **installers** job fails, choose **Re-run failed jobs** within seven days, while the workflow files are available. It updates `packaging/linux.json` without publishing again.

## Install from source

The target is Linux with X11 or Wayland and a working Vulkan or OpenGL driver. The reference build used Ubuntu 26.04.1 on x86-64. Install the [build dependencies](guide/README.md#build-and-install) and [Rust 1.100.1 for the desktop](../native-ui/README.md#build-and-run). From the repository root, run these as your own user.

```bash
cargo build --release --locked
./native-ui/build.sh
./scripts/install.sh
~/.local/bin/gladterm --version
~/.local/bin/gladterm
```

With the default startup settings, the first launch opens a shell. Run `pwd`, close the entire window and choose **Keep running**. Run `~/.local/bin/gladterm` from your original terminal. The shell should reopen with the output of `pwd` still visible. For a fresh window that leaves the saved layout untouched, run `~/.local/bin/gladterm open`.

The regular install shares sessions and settings with the source checkout. To keep your working terminals separate, follow the [Daily instructions](daily.md) instead. Updating the regular install leaves Daily alone.

## Upgrade without interrupting work

Keep the previous extracted directory or working checkout and its built files. If you have no earlier build, uninstalling is your recovery option. Before updating, privately back up the `gladterm` directories under `${XDG_CONFIG_HOME:-$HOME/.config}` and `${XDG_STATE_HOME:-$HOME/.local/state}` if present. They can contain sensitive data. This backup cannot restore running processes.

Extract the new archive in a separate directory or build both components in a separate checkout. When switching between different preview builds, first run `./scripts/install.sh --uninstall` from the previous directory to remove retired helpers. This leaves running programs, settings and saved layouts in place. If it reports extra files, inspect them before continuing. Then run `./scripts/install.sh` from the new directory. You can reinstall the same build directly. Existing windows and the daemon keep their loaded code. The CLI version identifies the installed launcher only. If you still need an active session, keep the old window open and postpone switching the daemon.

### Switch the daemon

Substitute `/usr/bin/gladterm` for system packages or the path to your AppImage for `~/.local/bin/gladterm` below.

1. From another terminal, run `~/.local/bin/gladterm list --details`. Check with anyone using these sessions remotely.
2. Save your work, exit programs normally and copy any output you need. Remove each finished session from **Sessions**. **Ending a session discards its history and can terminate running programs.**
3. Close GladTerm windows. Once the list is empty, run `~/.local/bin/gladterm stop`. If it reports remaining sessions, inspect them before continuing.
4. After installing the new version, launch GladTerm again. For removal or rollback, leave the daemon stopped.

## Remove or roll back

[Stop the daemon](#switch-the-daemon) before removing a working installation. For a system package, run `sudo apt remove gladterm`, `sudo dnf remove gladterm` or `sudo pacman -R gladterm`. User configuration stays in your home directory.

For a per-user install, run the uninstaller from the extracted directory or checkout that installed the **current** build.

```bash
./scripts/install.sh --uninstall
```

This removes the installed application, menu entry and icon. Configuration, plugins and saved layouts remain. If the installer reports extra files in its install directory, inspect and move the files you want to keep before continuing.

For rollback, run `./scripts/install.sh` from the saved **previous** directory. Installing old files directly over a newer build can leave helpers that the old uninstaller does not recognize. Restore your private configuration and state copies if the older build cannot read the new settings. Keep the newer files separately. Launch `~/.local/bin/gladterm open` and check a new shell.

**Returning to dev.3?** Its deb and rpm packages have a [directory permissions issue](#install-a-system-package). Use the [dev.3 tar.gz archive](https://github.com/gladoffice/gladterm/releases/tag/v1.0.0-alpha.0.dev.3) instead. If you need a fresh copy, verify and extract it in a separate directory before removing the newer version.

```bash
bundle=gladterm-1.0.0-alpha.0.dev.3-linux-x86_64
gh attestation verify "$bundle.tar.gz" \
  --repo gladoffice/gladterm \
  --signer-workflow gladoffice/gladterm/.github/workflows/preview.yml \
  --source-ref refs/tags/v1.0.0-alpha.0.dev.3 &&
    tar -xzf "$bundle.tar.gz"
```

Once you have removed the newer version, run `"./$bundle/scripts/install.sh"` as your regular user.

## Known limits

- A session survives closing the window only while its daemon runs. Rebooting ends sessions, and signing out may stop them. Supported agents can [continue their conversations](agents.md#continuing-after-a-restart).
- Use matching desktop and host builds. After a network interruption, inspect the live terminal before sending anything again. A previous submission may have reached the program.
- Agent features depend on the program and launch method. Return to Terminal to review an unfamiliar prompt or approval.
- Screen reader coverage is incomplete, especially terminal text and Chat. See the [release checklist](../TODO.md) and [troubleshooting guide](guide/troubleshooting.md).
