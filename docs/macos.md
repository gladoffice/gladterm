# GladTerm on macOS

GladTerm for macOS is an early preview without an Apple signature. [Releases](https://github.com/gladoffice/gladterm/releases) after 1.0.0-alpha.0.dev.8 include a disk image for each CPU.

GladTerm needs macOS 11 or later on Intel or Apple silicon. Automated tests run only on GitHub's Macs with macOS 15. The package is tested on both CPUs, the source code on Intel. They use stand-ins for Codex, Claude Code and ACP agents, not the real programs. One person opened GladTerm on an Intel MacBook Pro with macOS 11, and it worked. macOS 12 to 14 are untested. Nobody has used the Apple silicon version by hand yet.

## Install

With [Homebrew](https://brew.sh), one command installs the application for your CPU and the command `gladterm`. Then [allow the first launch](#open-an-application-that-is-not-notarized).

```bash
brew install --cask gladoffice/tap/gladterm
```

If you installed GladTerm from a disk image before, first move it to the Trash and remove a link that you made at `/usr/local/bin/gladterm`. Settings stay.

Without Homebrew, use a disk image.

1. Run `uname -m`. Choose the `x86_64` image on Intel and `aarch64` if the command prints `arm64`.
2. Compare the checksum. Both files must be in the current directory.

   ```bash
   shasum -a 256 -c gladterm-*-macos-*.dmg.sha256
   ```

   With [GitHub CLI](https://cli.github.com/) you can also check that GladTerm's release workflow built the image.

   ```bash
   gh attestation verify gladterm-*-macos-*.dmg --repo gladoffice/gladterm \
     --signer-workflow gladoffice/gladterm/.github/workflows/preview.yml \
     --source-ref refs/tags/vVERSION
   ```

3. Open the image and drag **GladTerm** to **Applications**. The service does not start from the image or from a download that was never moved.
4. For the command line, link the program inside the application. `/usr/local/bin` may not exist yet on Apple silicon.

   ```bash
   sudo mkdir -p /usr/local/bin
   sudo ln -s /Applications/GladTerm.app/Contents/MacOS/gladterm /usr/local/bin/gladterm
   gladterm --version
   ```

In Finder, **Open With** offers GladTerm for plain text and folders. Use **Other…** for the rest. It is not the default for any of them unless you [choose that](guide/workspace.md#open-files-with-gladterm). If a file started GladTerm, click its icon in the Dock or press **Command+N** to open your usual window with the saved layout.

### Open an application that is not notarized

There is no Apple Developer account for GladTerm yet. The application has an ad hoc signature, which protects against damage but does not name a developer. macOS therefore blocks the first launch of a download.

1. Open GladTerm once. In the warning, choose **Done**, not **Move to Trash**.
2. Open **System Settings → Privacy & Security**, scroll to **Security** and choose **Open Anyway** next to GladTerm.
3. Confirm with your password.

Do this only for a file whose checksum you compared with the one from GladTerm's own workflow. Homebrew compares it for you, and its installations need the same three steps. From a terminal, `xattr -d -r com.apple.quarantine /Applications/GladTerm.app` has the same effect.

An ad hoc signature changes with every build. After an update, macOS can ask again for access to folders, the microphone or other applications.

## Keyboard

Command belongs to GladTerm and Control to the program in the terminal. Option types characters or acts as Alt for the program. Shortcuts that this table does not list use Command where [Desktop actions](actions.md) and the other guides name Ctrl. Your own shortcuts replace these.

The window shows shortcuts with the symbols of Mac menus: ⌃ Control, ⌥ Option, ⇧ Shift and ⌘ Command. Cmd+Shift+P in this table appears as ⇧⌘P.

| Purpose | Keys |
| --- | --- |
| New window | Cmd+N |
| New tab, close pane | Cmd+T, Cmd+W. Also Cmd+Shift+T, Cmd+Shift+W |
| Next, previous tab | Ctrl+Tab, Ctrl+Shift+Tab. Also Cmd+Shift+], Cmd+Shift+[ |
| Go to tab 1 to 9 | Cmd+1…9. Also Cmd+Option+1…9 |
| Split right, split below | Cmd+D, Cmd+Shift+D |
| Next, previous pane | Cmd+Shift+Space or Cmd+], Cmd+[ |
| Focus a pane by direction | Cmd+Option+arrow |
| Zoom a pane | Cmd+Shift+Enter |
| Copy, paste | Cmd+C, Cmd+V. Also Cmd+Shift+C, Cmd+Shift+V |
| Fold, unfold in the Editor | Cmd+Option+[, Cmd+Option+] |
| Find in the terminal, Chat or Editor | Cmd+F |
| Next match | Cmd+G or F3. Shift+F3 goes back |
| Clear scrollback | Cmd+K in a terminal |
| Scroll to the start or end | Cmd+Home, Cmd+End |
| Previous, next prompt | Cmd+Shift+Up, Cmd+Shift+Down |
| Chat and terminal | Cmd+L or F6 |
| Search files, AI conversations | Cmd+Shift+F, Cmd+Shift+Y |
| New Codex | Cmd+Shift+I |
| Command palette, Help | Cmd+Shift+P, Cmd+? |
| Settings | Cmd+, |
| Minimize, full screen | Cmd+M, Ctrl+Cmd+F |
| Hide, quit | Cmd+H, Cmd+Q |
| **Editor** | |
| Replace, replace all | Cmd+Option+F, Cmd+Option+Enter |
| Go to line | Ctrl+G |
| Select the next, all occurrences | Cmd+D, Cmd+Shift+L |
| Add a cursor | Option+click |
| **Files** | |
| New file, new folder | Cmd+Option+N, Cmd+Shift+N |
| Show or hide names with a dot | Cmd+Shift+. |
| Duplicate, properties | Cmd+D, Option+Enter |
| Move to the Trash | Cmd+Backspace or Delete |
| Back, forward, parent folder | Cmd+[, Cmd+], Cmd+Up |
| Copy path, relative path, name | Cmd+Shift+C, Cmd+Option+Shift+C, Cmd+Option+C |
| **Panels, search and Settings** | |
| An option of the view | Cmd+Option and the letter or digit. The other guides name Alt |
| Hidden files in a search, related conversations | Cmd+Option+Y |
| Delete an index | Cmd+Option+Backspace |
| Menu of Files or Editor | Cmd+Option+O |
| Settings page | Cmd+digit |

**Move to…** in Files has no key here, because Cmd+M minimizes the window. The view with the keyboard focus decides, so Cmd+D selects the next occurrence in Editor and duplicates in Files.

In text fields and Editor:

| Keys | Action |
| --- | --- |
| Option+Left, Option+Right | Move by word |
| Cmd+Left, Cmd+Right | Go to the start or end of the line |
| Cmd+Up, Cmd+Down | Go to the start or end of the text |
| Option+Backspace, Option+Delete | Delete a word |
| Cmd+Backspace | Delete to the start of the line |

Add Shift to select while moving. In the terminal, Option+Left and Option+Right send Esc b and Esc f, Cmd+Left and Cmd+Right send Ctrl+A and Ctrl+E, and Cmd+Backspace sends Ctrl+U. A program that turns on the Kitty keyboard protocol gets Option with an arrow as such and none of the Command keys.

With the mouse, Cmd+click opens a link or adds to a selection, Shift+click extends it, and Cmd with the wheel zooms pictures and the icons of Files. Ctrl+click is a right click. Shift+drag selects text while a program uses the mouse.

- Option acts as Alt in the terminal with the US and ABC keyboard layouts. With other layouts it types characters such as `@` and `[`.
- With the US layout Option+E, I, N, U and the backquote key start an accent.
- Cmd+[ and Cmd+] need a layout that types brackets without Option. On a French keyboard, hold Shift for the digits.
- Holding a letter repeats it.

## Where files are

| Files | Location |
| --- | --- |
| Settings, keys, plugins, `startup.lua` | `~/.config/gladterm/` or `$XDG_CONFIG_HOME/gladterm/` |
| Window layout, search indexes with text of saved agent conversations, update check | `~/.local/state/gladterm/` or `$XDG_STATE_HOME/gladterm/` |
| Control sockets and Chat events | `gladterm-<uid>/` in the directory printed by `getconf DARWIN_USER_DIR` |

An absolute `XDG_RUNTIME_DIR` replaces the last directory. Keep it short because macOS limits socket paths to 103 bytes. The `.lock` file beside a socket shows that its owner is still running.

New shells read the same startup files as in Terminal. Zsh and Fish are login shells, and Zsh also reads `~/.zprofile`. Bash is not a login shell, so `shopt login_shell` is off and `~/.bash_logout` does not run. It still reads `/etc/profile` and the first of `~/.bash_profile`, `~/.bash_login` and `~/.profile`, not `~/.bashrc`. If no locale is set, as in Finder, the service uses `LC_CTYPE=UTF-8`. GladTerm looks for agents in `PATH`, your home directory, `/opt/homebrew/bin` and `/usr/local/bin`.

## Update or uninstall

End your sessions and stop the service first. Replacing the application does not change a running service. If you replaced it already, [restart the window and the service](guide/README.md#restart-after-an-update).

```bash
gladterm list
gladterm stop
```

To update, quit GladTerm and replace the application in **Applications**. Finder refuses while GladTerm is open. With Homebrew, run `brew update && brew upgrade --cask gladterm`. macOS asks again whether to open the new version. To uninstall, move GladTerm to the Trash and remove the link in `/usr/local/bin`. Settings and saved state stay until you delete them.

```bash
sudo rm /usr/local/bin/gladterm
rm -r ~/.config/gladterm ~/.local/state/gladterm
rm -f ~/Library/Preferences/dev.gladterm.desktop.plist
```

With Homebrew, run `brew uninstall --cask gladterm` instead. Add `--zap` to delete the settings and saved state too.

## Limitations

- The GTK client needs Linux.
- The bundled Bash 3.2 changes the folder when Files asks for it, but its prompt keeps the old name until the next Enter. Bash completion needs Bash 4 or later. Zsh is not affected.
- A program that reads whole lines gets at most 1023 bytes per line. GladTerm refuses a longer paste instead of letting macOS cut it.
- When a shell exits, macOS disconnects its background programs from the terminal. They keep running, but later output is lost.
- New sessions use the libghostty engine. Nobody has used it on macOS yet, and its developers test it only on macOS 14 or later. **Settings → Terminal → Terminal engine** also offers Alacritty.
- Scroll select and the primary selection do not exist here. Menus leave them out.
- `gladterm screenshot` takes pictures of terminals and, with a selection by you, of the screen. Pictures of a window, a tab or a view and `gladterm screenshot color` need Linux.
- macOS keeps the login keychain from everything that starts outside the desktop. If a command over SSH started the service, programs in all its terminals can appear signed out, also in a window that you open later on the Mac. The command and the window say so. Once your sessions can end, choose **Restart service** in **Settings → About & updates**.
- Files cannot open the SFTP folders of GNOME. Mount an SSH file system instead.
- macOS hides the environment of its own programs. Folder changes in `/bin/zsh` fall back to a `cd` command that you review.
- Previews of PDF files need Poppler, as on Linux, for example from Homebrew. Office documents also need LibreOffice in **Applications**.
- Quitting asks about unsaved documents and drafts. This also stops a logout or restart, and so does a running file operation. Choose it again afterwards.
- Text that you add to a picture uses the bundled Source Han Sans for Chinese, Japanese and Korean by default. Its font menu leaves out fonts that only CoreText can draw, such as PingFang in new versions of macOS.
