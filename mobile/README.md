# GladTerm for Android and iOS

Connect to an existing GladTerm daemon on Linux to check on running jobs and take control of a terminal from your phone. Android uses Jetpack Compose and iOS uses SwiftUI. Both apps use the same Rust pairing and SSH client through UniFFI. Your phone runs neither the GPUI desktop app nor a local shell.

Both apps follow your phone’s language preferences and support English, French, Simplified Chinese and Traditional Chinese. On Android 13 and later, you can also choose a language for GladTerm in the system’s app language settings. Known connection errors and host messages appear in the same language. Terminal output, system error details and other host messages appear as received.

## Scan a code on the same Wi-Fi

On the computer, open a local GladTerm window and choose **Ctrl+Shift+H → Share this computer → Wi-Fi / LAN → Create pairing code**. Keep the panel open. On the phone, use GladTerm’s QR scanner or paste the invitation privately within two minutes. Start with **Read only**. Closing the share or disconnecting requires a new code. The app does not save the invitation.

See [pairing and Cloudflare Tunnel](../docs/remote.md#pair-without-ssh) for control permissions, privacy and Internet access. For repeat access without creating a new code, use SSH.

## Connect over SSH

1. On the Linux host, [update GladTerm](../README.md#install-for-your-linux-account). Use the same revision of the phone app and the host launcher. The launcher needs a daemon that supports `gladterm list --details`. If you need to replace a running daemon, finish or save your work first. Updating the app and launcher doesn't require a new authorization line if the device key and permissions stay the same. Run `gladterm list` to see your sessions. If there are none, start one with `gladterm open --detach`.
2. Check that your phone can reach the host's SSH service over your LAN or VPN. The host needs OpenSSH public key login, an Ed25519 host key, and permission to run restricted commands. You don't need to open a network port for GladTerm. The app doesn't configure or start `sshd`.
3. Open **Device public key** on Android or **Public key** on iPhone. Choose **Read only** or **Allow control**, then tap **Copy authorization line**. The line finds `gladterm` in `~/.local/bin`, in the `PATH` of SSH logins and in the folders of Nix, Homebrew and Snap, in this order. For another place, such as a downloaded AppImage, replace `gladterm` before `mobile` in the line with the full path. A line from an earlier app runs only `~/.local/bin/gladterm`. Copy a new one if a package installed GladTerm. Append the **entire line** to `~/.ssh/authorized_keys` for the login account on the host. Preserve all other entries. You can prepare the directory with `install -d -m 700 ~/.ssh` and restrict file permissions after editing with `chmod 600 ~/.ssh/authorized_keys`. To change access, replace the existing line for that key. Use a separate key for each phone. Never copy the phone's private key to the host. If the app reports an invalid or unreadable device key, tap **Create new key** on the same screen and confirm. The app never replaces the key without asking. Then replace the old authorization line on every host.
4. Tap **Add host**. Enter the host's IP address or domain name, Linux username, and SSH port. If a name has several addresses, the app tries them in turn. Tap **Check fingerprint**. Run the following command in a trusted terminal on the host and compare the entire SHA256 fingerprint. If the fingerprints match exactly, tap **Confirm and connect**.

   ```bash
   ssh-keygen -lf /etc/ssh/ssh_host_ed25519_key.pub
   ```

5. Tap a session to open it in read-only mode. The phone checks for screen changes about every half second. The end of the screen shows first. Drag to see the rest and long-press to copy. On Android, a selection stays while the program draws in other rows. It ends when a selected row changes, also by scrolling. On iOS 26 and earlier, a long press copies the whole screen.

## Find and control a running agent

The session list shows the PTY, PID and foreground program or configured agent when available. The list updates every 10 seconds while it is open. Tap **Refresh** to update it at once. Managed agents can report activity such as **Working** or **Needs approval**. For [many agents](../docs/agents.md#status-of-agents-without-events) launched directly from the shell, the host reads the activity from the screen. Others show only a program name. The apps do not show the **Needs input** status of the desktop yet. **Available** and **In use** describe who controls the terminal, independently of agent activity. Always read the current screen before acting on a prompt.

1. If the desktop has control, press **Ctrl+Shift+O** there and click **Release**. On the phone, tap **Take control**. If the desktop was scrolled up, return to the bottom to enable input. This also works while a program keeps drawing.
2. Finish choosing any keyboard candidates, then tap **Send** to type a single line. Check what the program echoes, then tap **Enter** separately to submit. A local draft disables Enter until you send or clear it.
3. Use the arrows to navigate a menu or shell history. Use **Tab** for completion or focus. **Esc** often closes a menu and **Ctrl+C** can interrupt a running task. Each tap goes directly to the live program, which may act immediately. Navigation keys never edit the phone's unsent draft. Keys arrive as from the desktop, also in programs that ask for enhanced keyboard reports.
4. If the screen or your draft changes while you hold **Send**, or the screen changes while you hold a key other than **Ctrl+C**, lift your finger, read the new prompt and tap again only if you still want to send the input. TalkBack and VoiceOver should keep their place on a key when the screen changes. A double tap goes to the screen shown at that moment.
5. Tap **Release** to let the desktop take control again. This works at once, also while the terminal is busy. An unsent draft stays below the screen, where you can copy it, and returns to the editor when you take control again. It also stays with the last screen if the session ends. Leaving the session releases control and discards the draft. Nothing more can be typed from the moment you go back.

When the app moves to the background, it disconnects and discards unsent input. A computer that does not answer delays only its own connection. Going back from a terminal first waits for the result of a running request. After three seconds without one, the app disconnects, so you can open another computer. If the computer had not confirmed your last input by then, the app says so. Check the screen before you send it again. If the connection is lost while the app is open, or ends because the computer did not answer when you went back, your draft stays on the screen. So does a line that you sent without an answer. **Not sent** means that the line certainly never left the phone. **Delivery unknown** means that it may have reached the terminal. You can copy both there and, over SSH, in the session list after reconnecting. The app never sends them or puts them into an editor by itself and removes them when you leave the computer. After a network interruption, reconnect, select the session, and take control again. While a paired terminal is open, the screen stays on, because locking the phone also disconnects and a new connection needs a new code. The app never replays keystrokes. Input you already sent may have taken effect. If the phone takes control and then stops sending requests, a dedicated bridge process on the host times out after 30 seconds, exits, and releases control.

## Permissions and limits

The [OpenSSH options `restrict` and `command`](https://man.openbsd.org/sshd.8#AUTHORIZED_KEYS_FILE_FORMAT) bind the device key to a fixed command on the host. **Keep the entire authorization line.** Installing the key without its prefix grants ordinary SSH access to the account. The app accepts no passwords and rejects changed host keys. If a host key changes, verify the reason, remove the old host from the app, and add it again.

- **Read only.** The phone can see the PID, program or agent name, activity, control status and current screen of every GladTerm session for this user, including any sensitive information on screen. The catalog omits directories, workspace names and event contents. The host rejects requests to take control, send input, create sessions, or close them. You can't limit access to a project or a single terminal.
- **Allow control.** The phone can also take control, return to the live screen, send single-line text and press individual keys. An existing shell lets the phone run any command the user can run. Grant this permission only to devices you fully trust with the account. You must respond to permission prompts yourself. If you lose your phone, revoke its public key on every host and terminate its existing SSH connections. Removing a host on the phone only deletes its saved address and fingerprint.
- **Terminal display.** The app shows the raw terminal's current viewport as plain text and leaves the PTY size unchanged. It has no full keyboard, terminal colors, independent scrollback, structured Chat, attachments, background notifications, or option to start sessions. Full-screen TUIs and double-width characters may look different from their desktop versions. If rapid screen updates cause the host to reject input, review the new screen before trying again. **Ctrl+C** also reaches a program that keeps drawing.
- **Connections and keys.** With SSH, the phone connects directly to the host, independently of the desktop host manager. It doesn't read the computer's `~/.ssh/config` or use desktop plugins. The phone generates its own pairing key. Android encrypts it with a key in Android Keystore and stores it in an app directory excluded from backups. iOS uses Keychain.
- **App previews.** The recent apps screen hides open terminals. On Android 9 to 12, this requires marking the window as secure while a terminal is open, which also blocks screenshots and screen recording of it. Other screens, including the session list, stay visible in the preview on those versions.
- **Custom sockets.** If the SSH login uses a different runtime directory or the daemon has a custom socket path, change `gladterm mobile` in the host's authorization line to `gladterm --socket /absolute/path/on/host/control mobile`. Keep the ` --control` after it for devices allowed to take control. Never build this command from untrusted input.
- **Windows hosts.** The command in the line needs `sh`, which the OpenSSH server of Windows does not start. Use an account without administrator rights, because GladTerm [refuses them over SSH](../docs/windows.md#administrator-rights). Replace the command so that the line begins with `restrict,command="gladterm mobile"`, or with `restrict,command="gladterm mobile --control"` for control. This needs the installer option that adds `gladterm` to `PATH`. For another folder, `cmd` must be the default shell of OpenSSH, as it is unless you changed it. Then write `restrict,command="\"C:\full path\gladterm.exe\" mobile"`. This has not been tried on a real computer.

## Build

The [localization guide](../docs/languages.md) describes the source catalogs. Update the English, French and Simplified Chinese Android XML files under `app/src/main/res`. From the repository root, `python3 scripts/localize.py --platform android` uses OpenCC to regenerate the Traditional Chinese strings. The Android build script refreshes changed language files. The host and the shared client report fixed sentences in English. After editing one in `src/bin/gladterm/mobile.rs` or `mobile/core/src/lib.rs`, update the catalogs for both apps and run `python3 mobile/tests/messages.py`.

Building for Android requires x86_64 Linux, Rust, JDK 21, Android SDK 36, and NDK 27.0.12077973. The build looks in `$HOME/Android/Sdk` by default. Set `ANDROID_HOME` and `ANDROID_NDK_HOME` to use other tool directories. Run these commands from the repository root.

```bash
rustup toolchain install
rustup target add aarch64-linux-android x86_64-linux-android
./mobile/android-build.sh
```

The build produces `mobile/android/app/build/outputs/apk/debug/app-debug.apk` for testing on 64-bit devices running Android 9 or later. The first build downloads dependencies. Use the debug signature only for testing. The minimum deployment target for iOS is 15.0. See [Building and signing for iPhone](ios/README.md).

## Run the tests

Run the shared client tests and check the phone message catalogs from the repository root. The transport tests use loopback sockets.

```bash
cargo test --locked --manifest-path mobile/core/Cargo.toml
python3 mobile/tests/messages.py
```

Follow the [desktop SSH test instructions](../docs/remote.md#test-coverage) to prepare an isolated `sshd` and bubblewrap, then build the release binary at the repository root. The test host listens only on loopback, uses fresh keys in a temporary directory, and starts a separate Bash process. The host test also runs a raw PTY to check the bytes of all eight keys in normal and application cursor modes, and of Esc and Ctrl+C with the Kitty keyboard protocol. The approval prompt comes from a fixture event producer.

```bash
PYTHONPATH=$PWD python3 mobile/tests/host.py
(cd mobile/core && cargo build --locked --features bindings && \
  target/debug/bindgen generate --library target/debug/libgladterm_mobile.so \
    --language python --no-format --out-dir target/debug)
PYTHONPATH="$PWD:$PWD/mobile/core/target/debug" python3 mobile/tests/connection.py
PYTHONPATH="$PWD:$PWD/mobile/core/target/debug" python3 mobile/tests/pair.py
# Give a host, a phone and a laptop a network namespace each. This needs no root.
PYTHONPATH="$PWD:$PWD/mobile/core/target/debug" unshare -Urn python3 mobile/tests/pair.py --lan
# Leave the real invitation open for two minutes and check that it expires.
PYTHONPATH="$PWD:$PWD/mobile/core/target/debug" python3 mobile/tests/pair.py --expiry
```

Use a dedicated, disposable `gladterm-test` emulator with the default English locale for the Android end-to-end test. **The test clears GladTerm's app data on this emulator** and starts the UI Automator test service. It forwards a temporary emulator loopback port to the test SSH server using `adb reverse` and removes the mapping when the test ends. This exercises the SSH connection without testing Wi-Fi or VPN routing. Use the lightweight API 31 AOSP ATD x86_64 image and create the AVD on the first run. This example uses port 5582. Run the install and test commands in a second terminal. The test captures terminal screenshots only on Android 13 or later, because older versions block them.

```bash
export ANDROID_HOME="${ANDROID_HOME:-$HOME/Android/Sdk}"
"$ANDROID_HOME/cmdline-tools/latest/bin/sdkmanager" 'system-images;android-31;aosp_atd;x86_64'
echo no | "$ANDROID_HOME/cmdline-tools/latest/bin/avdmanager" create avd \
  --name gladterm-test --device pixel_6 --package 'system-images;android-31;aosp_atd;x86_64'
"$ANDROID_HOME/emulator/emulator" -avd gladterm-test -port 5582 -no-snapshot -memory 3072
# In a second terminal, wait for the emulator to finish booting before continuing.
"${ANDROID_HOME:-$HOME/Android/Sdk}/platform-tools/adb" -s emulator-5582 install -r \
  mobile/android/app/build/outputs/apk/debug/app-debug.apk
PATH="${ANDROID_HOME:-$HOME/Android/Sdk}/platform-tools:$PATH" PYTHONPATH=$PWD uv run --with uiautomator2==3.12.0 python mobile/tests/android.py
```

The [test of a paired phone](tests/paired.py) uses an API 36 image and the network of the emulator, so airplane mode really cuts the connection. Its [keyboard](tests/ime/Keyboard.java) marks and commits text as a Chinese input method does. The test covers composition during rotation and with keyboards of several heights, a prompt that changes under a finger, copying from a busy screen, canceling, a sent line without an answer, airplane mode, the background and revocation. It shows nothing about real keyboards, Wi-Fi or touch screens.

```bash
mobile/tests/ime/build.sh
PYTHONPATH=$PWD uv run --with uiautomator2==3.12.0 python mobile/tests/paired.py
```

The [app language test](tests/languages.py) needs an API 33 or newer disposable emulator named `gladterm-test` with the debug APK installed. It exercises the public key permission switch in French and both Chinese locales, then resets the app language. Run this from the same environment as the Android test.

```bash
PYTHONPATH=$PWD uv run --with uiautomator2==3.12.0 python mobile/tests/languages.py
```

On GitHub, the [general workflow](../.github/workflows/ci.yml) runs the shared client tests and checks the message catalogs. The [mobile workflow](../.github/workflows/ios.yml) runs the host, connection, pairing, emulator and app language tests. It keeps the APK, the pictures and the log of the emulator for three days. Its iOS job pairs the simulator with a service on the runner. If a test fails there, the job keeps the results with screenshots for three days.

### Check on a phone

Use a disposable session and synthetic input. Repeat on Android and iPhone.

1. Open a shell, take control and start composing Chinese, Japanese or Korean text. Before choosing a candidate, rotate both ways and change the keyboard height. Check that the draft stays local and the screen remains readable. On iPhone, **Send** ignores marked text. On Android, it types exactly the text shown in the field, because some keyboards there also mark ordinary words. **Enter** stays disabled. Choose the candidate and send once. Check the exact echo before pressing **Enter**.
2. Run `printf 'First? '; sleep 5; printf 'Second? '; read answer` in Bash. Hold **Enter** across the change, then lift. Bash should still be waiting. Repeat with a draft and **Send**. The draft must remain local. Drag off a button to cancel, then try a fresh tap.
3. Interrupt the connection with an unsent draft and again just after sending. Reconnect manually over SSH or with a fresh invitation. Check that the unsent draft and the sent line can be copied before you open the session, the line as **Delivery unknown** or **Not sent**, and that the same PTY opens read-only, with an empty editor and no repeated input. Background the app with another draft. Check that the host releases control and that the draft is gone.
4. Try large system text and a screen reader in both orientations. Check the key labels, scrolling, dark colors, camera denial and paste fallback. Cancel a scan and an in-progress connection. Neither should open a session later.
