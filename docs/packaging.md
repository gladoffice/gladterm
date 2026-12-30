# Build and publish packages

This page is for maintainers who build, test and publish the [Linux](linux-release.md), [macOS](macos.md) and [Windows](windows.md) packages.

## Linux

### Build a preview archive

From a clean source checkout with the desktop dependencies and Rust 1.100.1 active, run the following. The script stops if Git reports local changes, then records the commit that `gladterm --version` prints. For a source tree without Git, set `GLADTERM_BUILD_COMMIT` to the commit it came from. The packaging tests need Xvfb, xauth, xdotool and a software graphics driver such as Mesa Lavapipe. To build the other four formats, install the tools from the [release workflow](../.github/workflows/preview.yml), including makepkg, pacman, fakeroot, libarchive-tools, zstd and squashfs-tools. The AppImage step fetches a pinned Type 2 runtime and checks its SHA-256 digest.

```bash
scripts/package-linux.sh
archive=target/dist/gladterm-1.0.0-alpha.1-linux-$(uname -m).tar.gz
tests/linux-preview.sh "$archive"
```

Pass a previous extracted build directory as the second test argument to verify a live upgrade and launch a shell after rollback. For example, run `tests/linux-preview.sh "$archive" /path/to/previous-build`. The test runs a temporary installation with a private home and X server. Only use archives you trust. To build and test the remaining four formats, run the following commands.

```bash
scripts/package-formats.sh "$archive"
tests/linux-packages.sh target/dist 1.0.0-alpha.1
```

To test both client and service combinations, unpack two trusted Linux tarballs and run `tests/linux-update.sh rollback OLD_DIRECTORY NEW_DIRECTORY` as a regular user with Xvfb and xauth. Use the directory containing `scripts/install.sh` for each build. The test saves a private profile, upgrades and rolls back while two shells stay alive, then restores the backup. It also starts the newer service and drives it with the older client. The tarball job in the update workflow runs the same check with two builds of the checkout. Use the published alpha.1 package as the old directory to exercise its actual readers.

To test an upgrade, pass the directory containing the verified older packages for this architecture as the third argument to `tests/linux-packages.sh`. Keep just one previous version in that directory. The tests install each system package into a private root, start a terminal, check the Bash result on screen and remove the package. They check that the original shell survives an upgrade and that removal preserves user files. AppImage tests replace a private copy and reconnect to the running shell. The AppImage also includes the runtime source and instructions for rebuilding it.

Run the tests as an ordinary user. Local package transactions require unprivileged user namespaces. The [Linux preview packages workflow](../.github/workflows/preview.yml) tests all five formats on each native architecture. Its Ubuntu runners provide the runtime libraries and check Debian dependencies. The isolated RPM and pacman databases skip dependency resolution, so check dependency installation on Fedora and Arch separately.

A manual run keeps the files under Actions for seven days. Run it on `main` to test attestation and verification without publishing a release. For these builds, verify with `--source-ref refs/heads/main` and `--source-digest` followed by the full commit ID from the run.

Before publishing, confirm the minimum glibc version on the binaries from the workflow, not on a local build. Extract the archive for each architecture and run the following command inside it. Update the [glibc requirement](linux-release.md#install-a-preview-archive) if the highest version is not 2.39.

```bash
objdump -T target/release/* native-ui/target/release/gladterm-ui |
    grep -o 'GLIBC_[0-9.]*' | sort -Vu | tail -n1
```

To publish, wait for **GladTerm Linux** to pass on `main`, then push the matching `v` tag for an alpha, beta or release candidate. Publication requires a matching version, successful CI for the commit, valid package checksums and verified build provenance for the ten Linux packages, both macOS images and the four Windows packages. If a macOS or Windows build fails or its runner never starts, nothing is published, for Linux either. Choose **Re-run failed jobs**, which builds the tagged commit again. The release includes checksum files only for the macOS and Windows packages. The others stay in Actions. Regular branch pushes do not publish downloads. If the release exists but the final **installers** job fails, choose **Re-run failed jobs** within seven days, while the workflow files are available. It updates `packaging/linux.json` without publishing again.

### Check notices and repeat a build

`THIRD-PARTY-LICENSES.txt` comes from the packages in both `Cargo.lock` files for one system, and from the Rust standard library of the installed toolchain. The archive check compares it with the crates that the finished programs name and stops if a text is missing.

Two builds of one commit do not give identical files yet. The workflow built the commit of v1.0.0-alpha.1 twice. In the Linux x64 archive, only `gladtermd`, `gladterm-ui` and `ffmpeg` differed. The other programs and all texts were the same. The scripts now set `CONST_RANDOM_SEED` to the commit, because the const-random crate otherwise puts new random numbers into each build. The terminal engine still contains the path of its build cache. To check where a download comes from, use its [provenance](linux-release.md#verify-the-download) instead of your own build.

## macOS

### Build an image

Install Rust, Python 3.12 or later with pip, the Xcode command line tools and, for the x86_64 image, nasm.

```bash
scripts/package-macos.sh x86_64
tests/macos-app.sh target/dist/gladterm-*-macos-x86_64.dmg
```

Either CPU can build for both after `rustup target add`. To test the service and command line alone, pass `--without-desktop` before the CPU. The tests run only an image for the current CPU.

The package script signs with [macos-image.sh](../scripts/macos-image.sh). It signs every program in the application, then the application, and turns on the hardened runtime. Without the variables below it signs ad hoc and says so.

| Variable | Meaning |
| --- | --- |
| `GLADTERM_SIGN_IDENTITY` | Developer ID Application certificate in a keychain, by name or SHA-1 |
| `GLADTERM_NOTARY_KEY` | Path of the `.p8` file of an App Store Connect API key |
| `GLADTERM_NOTARY_KEY_ID`, `GLADTERM_NOTARY_ISSUER` | IDs of that key |

With an API key the script sends the application and then the image to Apple, waits for the answers, staples both tickets and asks Gatekeeper. A refusal prints Apple's log and stops the build. Tests cover this path with a certificate made on the runner and a stand-in for Apple's service. It has never run with a real account.

Three programs have [entitlements](../packaging/macos/entitlements.plist): the launcher, the service and the desktop. They let a program in a terminal ask to control other applications and to use the microphone and camera. macOS puts these questions to GladTerm, and the hardened runtime would refuse without asking. The other programs have none. No program may load foreign libraries, create executable memory or be debugged.

To test signing without another build, run the workflow **GladTerm macOS** with the part `window` and the number of an earlier run.

#### Sign and notarize releases

The release workflow signs and notarizes as soon as five repository secrets exist. With none of them it builds as before, and the summary of the run says that the images are not signed. With only some of them it stops and names the others.

1. Join the [Apple Developer Program](https://developer.apple.com/programs/enroll/) with an Apple Account that uses two-factor authentication. It costs 99 USD a year. The signature shows the name of the account. That is your legal name for an individual, or the name of an organization, which needs a D-U-N-S number.
2. On a Mac, open **Keychain Access → Certificate Assistant → Request a Certificate From a Certificate Authority**. Enter your email address, choose **Saved to disk** and save the request.
3. As the Account Holder, open [Certificates](https://developer.apple.com/account/resources/certificates/add), choose **Developer ID Application** with the **G2 Sub-CA** and upload the request. Do not choose Apple Development, Apple Distribution or Developer ID Installer. Download the certificate and open it, so that it joins its private key in the keychain **login**.
4. In Keychain Access under **My Certificates**, select the certificate with its private key and export both as `certificate.p12` with a new, long password. Keep a copy of the file and the password offline.
5. In [App Store Connect](https://appstoreconnect.apple.com/access/integrations/api), open **Users and Access → Integrations → App Store Connect API → Team Keys**. Request access if asked, then generate a key with the access **Developer**. Download the `.p8` file, which Apple offers only once. Note the **Key ID** in the list and the **Issuer ID** above it.
6. Add the secrets with [GitHub CLI](https://cli.github.com/), or under **Settings → Secrets and variables → Actions**. The last three commands ask for the value.

   ```bash
   base64 -i certificate.p12 | gh secret set MACOS_CERTIFICATE --repo gladoffice/gladterm
   gh secret set MACOS_NOTARY_KEY --repo gladoffice/gladterm < AuthKey_KEYID.p8
   gh secret set MACOS_CERTIFICATE_PASSWORD --repo gladoffice/gladterm
   gh secret set MACOS_NOTARY_KEY_ID --repo gladoffice/gladterm
   gh secret set MACOS_NOTARY_ISSUER --repo gladoffice/gladterm
   ```

   | Secret | Content |
   | --- | --- |
   | `MACOS_CERTIFICATE` | `certificate.p12` in Base64 |
   | `MACOS_CERTIFICATE_PASSWORD` | Its password |
   | `MACOS_NOTARY_KEY` | The whole text of the `.p8` file |
   | `MACOS_NOTARY_KEY_ID` | Key ID, 10 characters |
   | `MACOS_NOTARY_ISSUER` | Issuer ID, a UUID |

7. Try it without a release. Run **Linux preview packages** by hand on `main` and look for **signed and notarized** in the summary. Apple can take hours for the first submissions of a new account. Download an image from the run in a browser, open it and start GladTerm. macOS should ask only whether to open a file from the internet.
8. Then remove [the steps for an application that is not notarized](macos.md#open-an-application-that-is-not-notarized) from the macOS guide, and the word unsigned from the READMEs, the website and the release checklist. The release notes change by themselves.

Everybody who can push a branch can use repository secrets. Give write access only to people you trust with the certificate. Only the release workflow reads these secrets, on version tags and on `main`. The workflow for branches never gets them. If the key or certificate leaks, revoke it on the pages of steps 3 and 5. After a certificate is revoked, macOS can also refuse the images published with it. Developer ID certificates are valid for five years.

#### Homebrew

[gladterm.rb.in](../packaging/homebrew/gladterm.rb.in) is the template of the Homebrew Cask for macOS and Linux. It is offered in the organization's own tap, the repository `gladoffice/homebrew-tap`, where each program has one file in `Casks/`. This command prints the Cask of a published release with its checksums.

```bash
scripts/homebrew_cask.py 1.0.0-alpha.1
```

To set up the tap, create the repository with [this README](../packaging/homebrew/README.md) and let the release workflow write to it. The key is valid for that one repository and does not expire.

```bash
gh repo create gladoffice/homebrew-tap --public --description 'Homebrew tap of GladOffice'
ssh-keygen -q -t ed25519 -N '' -C gladterm-release -f tap-key
gh repo deploy-key add tap-key.pub --allow-write --title 'GladTerm releases' --repo gladoffice/homebrew-tap
gh secret set HOMEBREW_TAP_KEY --repo gladoffice/gladterm < tap-key
```

Delete both key files afterward. If the organization forbids deploy keys, allow them under **Settings → Repository → Deploy keys** of the organization. After each release the last job of the workflow writes `Casks/gladterm.rb` and nothing else. Without the secret it only warns, and with a wrong key it fails alone. The release stays published. In both cases, update the tap by hand.

```bash
scripts/update-tap.sh 1.0.0-alpha.1 git@github.com:gladoffice/homebrew-tap.git
```

The official repository has other rules.

| | Own tap | Official homebrew/cask |
| --- | --- | --- |
| Install | `brew install --cask gladoffice/tap/gladterm` | `brew install --cask gladterm` |
| Acceptance | Yours | Review by Homebrew. At least 75 stars, 30 forks or 30 watchers, three times as many if the author submits it, and usually a repository older than 30 days |
| Unsigned application | Installs, but macOS blocks the first launch, also after each update | Refused. Applications must pass Gatekeeper |
| New versions | Our workflow writes them | Homebrew's bot follows `livecheck`, or a pull request with `brew bump-cask-pr` |

Homebrew marks every download for Gatekeeper and has deprecated the option that avoided it, so a Cask does not make an unsigned application easier to open. Offer the Cask to the official repository only after notarization and a stable release. Homebrew asks users to trust an own tap, and the full name in the install command does that for GladTerm alone.

GladTerm recognizes an installation with Homebrew and shows `brew update && brew upgrade --cask gladterm` when a new release exists.

## Windows

### Build and test the service

Install Rust and the Visual Studio Build Tools with the C++ workload. For the [libghostty engine](vt.md#build-for-other-targets) also install Python 3.12 or later with pip. Without it, leave out the first command and `--features ghostty`. Every session then uses Alacritty. Then build and test from the root.

```powershell
python scripts/build_ghostty.py
cargo build --release --locked --features ghostty
cargo test --release --locked --features ghostty
python tests/windows/test_service.py
```

To run the desktop from a checkout, build it and put it next to the other programs. Then start `gladterm.exe`.

```powershell
cargo build --release --locked --manifest-path native-ui/Cargo.toml
copy native-ui\target\release\gladterm-ui.exe target\release\
python scripts\fetch_7zip.py target\release
```

Videos, HEIC photos and some sounds need `ffmpeg.exe` on `PATH` or the small one of GladTerm, `gladterm-ffmpeg.exe`. Its build needs a Unix shell and make. Run `python3 scripts/build_ffmpeg.py --target x86_64-pc-windows-msvc` in WSL, on Linux or on macOS, with [make and nasm](../native-ui/README.md#build-and-run) installed. Use `aarch64-pc-windows-msvc` for ARM64. Copy the folder `target/ffmpeg/x86_64-pc-windows-msvc` to the same place in the checkout on Windows, and then run `python scripts\build_ffmpeg.py target\release` there.

The test copies the programs to a temporary folder and keeps all its data there. To try a build beside an installation, set absolute folders of your own for `XDG_RUNTIME_DIR` and `XDG_CONFIG_HOME`.

### Build the packages

Install Rust, Git for Windows, Python 3.12 or later with pip, [7-Zip](https://www.7-zip.org/), [Inno Setup 6.7](https://jrsoftware.org/isdl.php), and the Visual Studio Build Tools with a Windows SDK and the C++ libraries for the target CPU. An x64 computer can build for both CPUs after `rustup target add`. First build FFmpeg on another system and copy it, as described above.

```powershell
python scripts\package_windows.py x86_64
python scripts\package_windows.py --placeholder all x86_64
```

The packages appear in `target\dist`. `tests\windows_package.py` installs, updates and removes them. It changes your account and PATH, so run it only on a disposable computer.

- [resources.rs](../packaging/windows/resources.rs) gives each program its icon, version and manifest during a normal `cargo build`. The manifest selects UTF-8, per-monitor scaling and long paths. GPUI links its own manifest into the desktop, without UTF-8 and long paths. The package script replaces it.
- [gladterm.ico](../packaging/windows/gladterm.ico) comes from `assets/gladterm.svg` with the dark center of the macOS icon, in nine sizes from 16 to 256 pixels. The smallest is drawn pixel by pixel in `assets/gladterm-16.svg`. `wizard.png` is the same picture for the installer window. Run `node scripts/app-icons.mjs` after changing the logo.
- [gladterm-start](../packaging/windows/programs/src/start.rs) opens GladTerm without a console window and shows errors in a dialog. Start menu, folder menu and installer use it.
- [gladterm.iss](../packaging/windows/gladterm.iss) is the installer. Its Start menu entry has the application ID `gladterm`. The desktop sets the same ID for notifications and taskbar pins.
- [fetch_7zip.py](../scripts/fetch_7zip.py) takes `7z.exe` and `7z.dll` out of the official installer of 7-Zip and checks its SHA-256.
- [build_ffmpeg.py](../scripts/build_ffmpeg.py) builds `gladterm-ffmpeg.exe`. In the workflow, [a job on Linux](../.github/workflows/ffmpeg-windows.yml) does this for both CPUs.
- The programs contain the C runtime. The script refuses a program that needs the Visual C++ runtime or targets the wrong CPU. If it finds a local build path in a program, it stops a release build and only warns for a test build.

#### How a package is made

The [workflow](../.github/workflows/windows-package.yml) runs only on demand and for a release. A manual run builds and tests both CPUs or the one you choose. Without `--release` the filename has `test` and the commit in it, and the installer shows them. Only the release workflow passes `--release`. The x64 test of a manual run also updates the last two packages of that branch, with a window and a session open.

`--placeholder all` packages stand-ins in place of every program, `--placeholder desktop` only for the desktop. Both test the installer when a program does not build. Add any further file to `stage` in [package_windows.py](../scripts/package_windows.py). The installer copies the whole folder.

The installer relies on this behavior.

- `gladterm --internal-end-sessions FOLDER` ends the service that runs from this folder with all its sessions. It fails and changes nothing if a service of another folder answers.
- Setup records in its uninstall key which programs it moved aside, the checksums of these and of its FFmpeg, and whether it added PATH. It deletes such a file only if the checksum still matches. On Linux, `scripts/install.sh` does the same with `installed.sha256`. Add new programs to `ProgramNames` in [gladterm.iss](../packaging/windows/gladterm.iss), so that it notices when they run.
- The uninstall log is new with every update. A file that a later version no longer installs needs its own cleanup in the script.
- `gladtermd.exe` is the service. Its helpers start from the folder where it started, even after its file was renamed.
- Every `gladterm` command except `--version` ends with code 77 if GladTerm [refuses to run](windows.md#administrator-rights). The installer then does not offer to open it or try to end sessions, and `gladterm-start` lets the desktop show the message.
- User data is only in the two [folders of the Windows guide](windows.md#where-files-are). An uninstallation with `/DELETEDATA` removes both.

#### Publish them

The job `windows` in [preview.yml](../.github/workflows/preview.yml) builds and tests the x64 and ARM64 packages for a release and in a manual run on `main`. They need the same checksums and build provenance as the others. If they fail, nothing is published for any system.

Signing, publishing and the text on the release page follow the packages of that job. To leave out ARM64, give the job `arch: x86_64` and correct the [release notes](alpha-notes.md), the READMEs, the website and the [Windows guide](windows.md).

#### WinGet

[packaging/winget](../packaging/winget) has the manifest templates. `scripts/winget.py` fills in the version, checksums and links for a folder with the installers or their `.sha256` files. It leaves out ARM64 if there is no such installer. A manual run of the package workflow for both CPUs validates the result. So does a release.

```powershell
python scripts\winget.py target\dist manifests
winget validate --manifest manifests
```

Nothing is submitted. After a release with Windows installers, a maintainer can propose these files in [microsoft/winget-pkgs](https://github.com/microsoft/winget-pkgs) under `manifests/g/GladOffice/GladTerm/VERSION/`. WinGet compares the checksum, so publish the release first and never replace its files. Afterwards the update notice can offer `winget upgrade GladOffice.GladTerm`.

#### Code signing

A signature names the publisher and lets SmartScreen carry its trust from one version to the next. It does not remove the first warnings. Since 2024 that is also true for EV certificates. The table follows [Microsoft's comparison](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/code-signing-options) and the [terms of SignPath Foundation](https://signpath.org/terms.html), read in December 2026.

| Option | Cost | Needs |
| --- | --- | --- |
| Azure Artifact Signing | About $10 a month | A paid Azure subscription and an identity check. Open to organizations in the USA, Canada, the EU and the UK, and to individuals in the USA and Canada. Signs from GitHub Actions |
| OV certificate | $150 to $300 a year | An identity check. The key stays on a hardware token or in a cloud HSM. Only the latter works with GitHub Actions |
| EV certificate | $400 a year or more | As above, with a stricter check and no advantage in SmartScreen |
| SignPath Foundation | Free for accepted open source projects | A public code signing policy, multi-factor authentication and an approval of each release. Windows then names SignPath Foundation as the publisher |
| Microsoft Store | Free as MSIX | A developer account and another package format. An EXE installer in the Store still needs an own certificate |

To add a signature, sign the programs in `stage` before the ZIP and installer are made. Then pass Inno Setup a `SignTool`, so that it also signs the installer and the uninstaller. Use a timestamp, or the signature ends with the certificate.
