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
     --signer-workflow gladoffice/gladterm/.github/workflows/preview.yml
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

New shells are login shells, as in Terminal. Zsh also reads `~/.zprofile`. Bash reads `/etc/profile` and the first of `~/.bash_profile`, `~/.bash_login` and `~/.profile`, not `~/.bashrc`. If no locale is set, as in Finder, the service uses `LC_CTYPE=UTF-8`. GladTerm looks for agents in `PATH`, your home directory, `/opt/homebrew/bin` and `/usr/local/bin`.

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
```

With Homebrew, run `brew uninstall --cask gladterm` instead. Add `--zap` to delete the settings and saved state too.

## Limitations

- The GTK client and the Daily profile need Linux.
- The bundled Bash 3.2 changes the folder when Files asks for it, but its prompt keeps the old name until the next Enter. Bash completion needs Bash 4 or later. Zsh is not affected.
- A program that reads whole lines gets at most 1023 bytes per line. GladTerm refuses a longer paste instead of letting macOS cut it.
- When a shell exits, macOS disconnects its background programs from the terminal. They keep running, but later output is lost.
- New sessions use the libghostty engine. Nobody has used it on macOS yet, and its developers test it only on macOS 14 or later. **Settings → Terminal → Terminal engine** also offers Alacritty.
- Scroll select and the primary selection do not exist here. Menus leave them out.
- `gladterm screenshot` takes pictures of terminals and, with a selection by you, of the screen. Pictures of a window, a tab or a view and `gladterm screenshot color` need Linux.
- Files cannot open the SFTP folders of GNOME. Mount an SSH file system instead.
- macOS hides the environment of its own programs. Folder changes in `/bin/zsh` fall back to a `cd` command that you review.
- Previews of PDF files need Poppler, as on Linux, for example from Homebrew. Office documents also need LibreOffice in **Applications**.
- Quitting asks about unsaved documents and drafts. This also stops a logout or restart. Choose it again afterwards.
- Text that you add to a picture uses the bundled Source Han Sans for Chinese, Japanese and Korean by default. Its font menu leaves out fonts that only CoreText can draw, such as PingFang in new versions of macOS.

## Build an image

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

### Sign and notarize releases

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
8. Then remove [the steps for an application that is not notarized](#open-an-application-that-is-not-notarized) from this guide, and the word unsigned from the READMEs, the website and the release checklist. The release notes change by themselves.

Everybody who can push a branch can use repository secrets. Give write access only to people you trust with the certificate. Only the release workflow reads these secrets, on version tags and on `main`. The workflow for branches never gets them. If the key or certificate leaks, revoke it on the pages of steps 3 and 5. After a certificate is revoked, macOS can also refuse the images published with it. Developer ID certificates are valid for five years.

### Homebrew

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
