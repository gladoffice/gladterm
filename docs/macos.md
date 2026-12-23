# GladTerm on macOS

GladTerm for macOS is an early preview without an Apple signature. [Releases](https://github.com/gladoffice/gladterm/releases) after 1.0.0-alpha.0.dev.8 include a disk image for each CPU.

GladTerm needs macOS 11 or later on Intel or Apple silicon. Automated tests run only on macOS 15 with Intel. macOS 11 to 14 are untested. They use stand-ins for Codex, Claude Code and ACP agents, not the real programs. The Apple silicon version is built and checked for its architecture only.

## Install

1. Run `uname -m`. Choose the `x86_64` image on Intel and `aarch64` if the command prints `arm64`.
2. Compare the checksum. Both files must be in the current directory.

   ```bash
   shasum -a 256 -c gladterm-*-macos-*.dmg.sha256
   ```

   With [GitHub CLI](https://cli.github.com/) you can also check that GladTerm's release workflow built the image.

   ```bash
   gh attestation verify gladterm-*-macos-*.dmg --repo gladoffice/gladterm \
     --signer-workflow gladoffice/gladterm/.github/workflows/preview.yml
   ```

3. Open the image and drag **GladTerm** to **Applications**. The service does not start from the image or from a download that was never moved.
4. For the command line, link the program inside the application. `/usr/local/bin` may not exist yet on Apple silicon.

   ```bash
   sudo mkdir -p /usr/local/bin
   sudo ln -s /Applications/GladTerm.app/Contents/MacOS/gladterm /usr/local/bin/gladterm
   gladterm --version
   ```

### Open an application that is not notarized

There is no Apple Developer account for GladTerm yet. The application has an ad hoc signature, which protects against damage but does not name a developer. macOS therefore blocks the first launch of a download.

1. Open GladTerm once and close the warning.
2. Open **System Settings → Privacy & Security**, scroll to **Security** and choose **Open Anyway** next to GladTerm.
3. Confirm with your password.

Do this only for a file whose checksum you compared with the one from GladTerm's own workflow. From a terminal, `xattr -d -r com.apple.quarantine /Applications/GladTerm.app` has the same effect.

An ad hoc signature changes with every build. After an update, macOS can ask again for access to folders, the microphone or other applications.

## Keyboard

Command has the role of Ctrl in every shortcut, except **Ctrl+Tab** and **Ctrl+Shift+Tab**, which switch tabs. [Desktop actions](actions.md) lists the keys for Linux. These also work.

| Keys | Action |
| --- | --- |
| Cmd+T, Cmd+W | New tab, close pane |
| Cmd+C, Cmd+V | Copy, paste |
| Cmd+F | Find |
| Cmd+Q, Cmd+H, Cmd+, | Quit, hide, Settings |

- Every plain Ctrl combination reaches the program in the terminal. Command never does.
- Option is the Alt key of the other guides, and the menus call it Option. It acts as Alt in the terminal with the US and ABC keyboard layouts. With other layouts it types characters such as `@` and `[`, also in search fields. Use the mouse or a [shortcut of your own](actions.md) for a command with Option and a letter or digit there.
- With the US layout Option+E, I, N, U and the backquote key start an accent.
- Holding a letter repeats it.

## Where files are

| Files | Location |
| --- | --- |
| Settings, keys, plugins, `startup.lua` | `~/.config/gladterm/` or `$XDG_CONFIG_HOME/gladterm/` |
| Control sockets and Chat events | `gladterm-<uid>/` in the directory printed by `getconf DARWIN_USER_DIR` |

An absolute `XDG_RUNTIME_DIR` replaces the second directory. Keep it short because macOS limits socket paths to 103 bytes. The `.lock` file beside a socket shows that its owner is still running.

New shells are login shells, as in Terminal. Zsh also reads `~/.zprofile`. Bash reads `/etc/profile` and the first of `~/.bash_profile`, `~/.bash_login` and `~/.profile`, not `~/.bashrc`. If no locale is set, as in Finder, the service uses `LC_CTYPE=UTF-8`. GladTerm looks for agents in `PATH`, your home directory, `/opt/homebrew/bin` and `/usr/local/bin`.

## Update or uninstall

End your sessions and stop the service first. Replacing the application does not change a running service.

```bash
gladterm list
gladterm stop
```

To update, replace the application in **Applications**. To uninstall, move it to the Trash and remove the link. Settings stay until you delete them.

```bash
sudo rm /usr/local/bin/gladterm
rm -r ~/.config/gladterm
```

## Limitations

- The GTK client and the Daily profile need Linux.
- The bundled Bash 3.2 changes the folder when Files asks for it, but its prompt keeps the old name until the next Enter. Bash completion needs Bash 4 or later. Zsh is not affected.
- A program that reads whole lines gets at most 1023 bytes per line. GladTerm refuses a longer paste instead of letting macOS cut it.
- When a shell exits, macOS disconnects its background programs from the terminal. They keep running, but later output is lost.
- The Ghostty engine is not built for macOS.
- Scroll select and the primary selection do not exist here. Menus leave them out.
- Files cannot open the SFTP folders of GNOME. Mount an SSH file system instead.
- macOS hides the environment of its own programs. Folder changes in `/bin/zsh` fall back to a `cd` command that you review.
- Previews of videos, fonts and PDF files need the same tools as on Linux, for example from Homebrew.
- Quitting asks about unsaved documents and drafts. This also stops a logout or restart. Choose it again afterwards.
- Text that you add to a picture uses the bundled Source Han Sans for Chinese, Japanese and Korean by default. Its font menu leaves out fonts that only CoreText can draw, such as PingFang in new versions of macOS.

## Build an image

Install Rust, Python 3.11 or later and the Xcode command line tools.

```bash
scripts/package-macos.sh x86_64
tests/macos-app.sh target/dist/gladterm-*-macos-x86_64.dmg
```

Either CPU can build for both after `rustup target add`. To test the service and command line alone, pass `--without-desktop` before the CPU. The tests run only an image for the current CPU.

`GLADTERM_SIGN_IDENTITY` selects a Developer ID in the keychain and turns on the hardened runtime. `GLADTERM_NOTARY_PROFILE` names a `notarytool` profile and also notarizes the image. The workflow sets both from repository secrets. No such secrets exist, and this path has never run.
