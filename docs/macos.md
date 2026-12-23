# GladTerm on macOS

The daemon, the command line and the Chat helpers run on macOS. The desktop is still being ported, so there is no download yet. The [macOS workflow](../.github/workflows/macos.yml) builds test images without the desktop. They contain everything on this page except the window.

GladTerm needs macOS 12 or later on Intel or Apple silicon. Automated tests run on macOS 15 with Intel. The Apple silicon version is built and checked for its architecture only.

## Install

1. Run `uname -m`. Choose the `x86_64` image on Intel and `aarch64` if the command prints `arm64`.
2. Compare the checksum. Both files must be in the current directory.

   ```bash
   shasum -a 256 -c gladterm-*-macos-*.dmg.sha256
   ```

3. Open the image and drag **GladTerm** to **Applications**.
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

## Where files are

| Files | Location |
| --- | --- |
| Settings, keys, plugins, `startup.lua` | `~/.config/gladterm/` or `$XDG_CONFIG_HOME/gladterm/` |
| Control sockets and Chat events | `gladterm-<uid>/` in the directory printed by `getconf DARWIN_USER_DIR` |

An absolute `XDG_RUNTIME_DIR` replaces the second directory. Keep it short because macOS limits socket paths to 103 bytes. The `.lock` file beside a socket shows that its owner is still running.

New shells are login shells, as in Terminal. Zsh also reads `~/.zprofile`. Bash reads `/etc/profile` and the first of `~/.bash_profile`, `~/.bash_login` and `~/.profile`, not `~/.bashrc`. GladTerm looks for agents in `PATH`, your home directory, `/opt/homebrew/bin` and `/usr/local/bin`.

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

## Build an image

Install Rust and the Xcode command line tools, and `librsvg` for the icon.

```bash
scripts/package-macos.sh x86_64
tests/macos-app.sh target/dist/gladterm-*-macos-x86_64.dmg
```

Either CPU can build for both after `rustup target add`. Until the desktop builds, pass `--without-desktop` before the CPU. The tests run only an image for the current CPU.

`GLADTERM_SIGN_IDENTITY` selects a Developer ID in the keychain and turns on the hardened runtime. `GLADTERM_NOTARY_PROFILE` names a `notarytool` profile and also notarizes the image. The workflow sets both from repository secrets. No such secrets exist, and this path has never run.
