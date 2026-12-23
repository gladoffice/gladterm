# Homebrew tap of GladOffice

Install software of the [gladoffice](https://github.com/gladoffice) organization with [Homebrew](https://brew.sh). Use the full name. Homebrew then trusts this one Cask instead of the whole tap.

| Software | Install |
| --- | --- |
| [GladTerm](https://gladterm.com), a terminal with persistent sessions, files, an editor and agent chats | `brew install --cask gladoffice/tap/gladterm` |

To update everything from Homebrew, run `brew update && brew upgrade`. To remove a program, run `brew uninstall --cask` with its short name. Settings stay unless you add `--zap`.

## GladTerm

The Cask adds GladTerm to your applications and the command `gladterm` to your shell. Before an update, end your sessions and run `gladterm stop`. A running service keeps its version. Report problems in the [GladTerm repository](https://github.com/gladoffice/gladterm/issues).

### macOS

The application needs macOS 11 or later on Intel or Apple silicon. It is an early preview. **Apple has not notarized it**, so macOS blocks the first launch, also after each update. Homebrew has compared the download with the checksum of the release.

1. Open GladTerm once. In the warning, choose **Done**, not **Move to Trash**.
2. Open **System Settings → Privacy & Security**, scroll to **Security** and choose **Open Anyway** next to GladTerm.
3. Confirm with your password.

The [macOS guide](https://github.com/gladoffice/gladterm/blob/main/docs/macos.md) lists the keyboard shortcuts and limitations.

### Linux

If your distribution uses deb, rpm or pacman, prefer [its package](https://gladterm.com/#download), because it brings the libraries that GladTerm needs.

On other systems, the Cask installs the AppImage for x64 or ARM64 in `~/Applications`. It needs FUSE (`fusermount3`), glibc 2.39 or later, the XCB and xkbcommon libraries and a graphics driver, which Homebrew does not install. Remove an installation from the website script first. Both use the same menu entry.

## Maintenance

Each program has one file in `Casks/`. The release workflow of GladTerm writes `Casks/gladterm.rb`, so changes made to it here are lost.
