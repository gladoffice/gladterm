# GladTerm for iPhone

GladTerm uses SwiftUI and the shared Rust connection library. The minimum deployment target is iOS 15.0, which includes the iPhone 7 upgraded to iOS 15. This is a build setting. Compatibility still needs testing on a physical device.

## Use GladTerm on your iPhone

The app follows the language you choose in iOS. It supports English, French, Simplified Chinese and Traditional Chinese. Known connection errors and host messages follow the same language. Terminal output, system error details and SSH commands stay in their original form.

### One-time connection

Start sharing in GladTerm on the computer. For local sharing, connect your iPhone to the same network and grant local network access when prompted. On your iPhone, choose **Join with a code → Scan QR code** and point the camera at the computer. If you denied camera access, tap **Open Settings** to allow it. You can also paste the full invitation into the secure field and tap **Connect**. Anyone with the invitation can use it, so keep it private. The app does not add it to your saved hosts. Open a session to view it. Leaving the app disconnects the session and requires a fresh invitation.

### Saved SSH hosts

1. Install a version of GladTerm that includes `gladterm mobile` on your Linux host. Check that `gladterm list` shows your sessions and that your phone can reach the host over SSH on a trusted network or VPN.
2. Tap **Public key**. Choose **Read only** or **Allow control**, then tap **Copy authorization line**. Append the **entire line**, including the `restrict,command=…` prefix, to the login user's `~/.ssh/authorized_keys` on the host. To change permissions, replace the existing line for the same key. Read-only access reveals all sessions for that account. Control access lets the device use the shell. Authorize only trusted devices.
3. Tap **Add host**, enter the address, port and username, then tap **Check fingerprint**. Using a trusted device, run `ssh-keygen -lf /etc/ssh/ssh_host_ed25519_key.pub` directly on the host. Verify the entire SHA256 fingerprint before tapping **Confirm and connect**. A changed fingerprint blocks the connection. First verify why the host key changed, then remove the host and add it again.
4. Open a PTY from the session list. You can scroll through a plain-text snapshot of the current terminal screen and long-press it to copy. Selecting a part needs iOS 27 or later. Earlier versions copy the whole screen, including private text on it. To type, release control on the other device first, then tap **Take control** on your phone. **Send** writes a single line of text. Tap **Enter** separately to run a shell command. A TUI may respond immediately to a single key.
5. Returning to the list releases control. When the app moves to the background, it disconnects and clears local input. Reconnect manually when you return. If the connection ends while the app is open, your draft and a sent line without an answer stay on the screen. A line marked **Delivery unknown** may have reached the terminal. The app never resends input automatically. To revoke access, delete the authorization line on the host and close any SSH connections that use that key. Removing the host on your phone only deletes the local address and fingerprint.

The private key stays in [Keychain](https://developer.apple.com/documentation/security/ksecattraccessiblewhenunlockedthisdeviceonly) and is accessible only on this device while it's unlocked. The app has no option to export the private key. If the key is invalid or unreadable, tap **Public key → Create new key** and confirm. Then replace the old authorization line on every host.

## Build with GitHub Actions

Add the [workflow](../../.github/workflows/ios.yml) to the repository's default branch. In Actions, select **GladTerm iOS → Run workflow** and leave `ad_hoc` unchecked. The job uses Xcode on a [macOS 26 runner](https://github.com/actions/runner-images/blob/main/images/macos/macos-26-Readme.md). It generates the project with XcodeGen and runs the UI tests in the simulator. Pull requests that change the phone apps, their tests, the shared core or pairing also run this job without signing credentials. Another job of the workflow builds the Android app and [tests it in an emulator](../README.md#run-the-tests).

- `testInvalidInvitationShowsRecoveryInEnglish` submits an invalid invitation and checks that the app clears it and explains how to continue.
- `testUnusedInvitationCanBeTriedAgain` uses a valid code that no computer answers and checks that the app offers the same code again.
- `testBackgroundClearsUnsubmittedInvitationAfterRotation` rotates with a partial code and checks that backgrounding the app clears it.
- `testRestrictedAuthorizationAndDeviceKeySurviveRelaunch` switches access modes in Simplified Chinese, copies the authorization line and verifies that the same device key opens in read-only mode after relaunch.
- `testReplacingDeviceKeyNeedsConfirmation` cancels and then confirms a key replacement. It checks that only the confirmed key changes and survives a relaunch.
- `testDeniedCameraOffersSettings` denies camera access and checks that the Settings button appears.
- `testPairedTerminal` runs in a separate step with [a real service](Tests/simulator.py). It pairs, holds **Enter** while the prompt changes, rotates with Chinese text in the field, sends it and checks that revocation disconnects the app and keeps the draft. It then pairs again and checks that a sent line without an answer stays as **Delivery unknown** and arrived only once. The text arrives without marked characters.
- `testHostFormShowsValidationInFrench` opens the host form in French and checks the guidance shown after submitting it with missing fields.

After a successful run, download the `GladTerm-iOS` artifact. Use `GladTerm-simulator.zip` with the iOS Simulator on Apple silicon and `GladTerm-unsigned.zip` to inspect the device build. Neither archive installs directly on an iPhone.

### Optional Ad Hoc package

[TestFlight](https://apps.apple.com/us/app/testflight/id899247664) requires iOS 16 or later. For an iPhone 7, use [Ad Hoc distribution to registered devices](https://developer.apple.com/help/account/provisioning-profiles/create-an-ad-hoc-provisioning-profile/).

1. You'll need an Apple Developer Program account, a registered iPhone UDID, an explicit App ID, and an Apple Distribution certificate with its private key. Create an Ad Hoc provisioning profile that includes the device and certificate.
2. In your GitHub repository, create an environment named `ios-signing`. Restrict deployments to the default branch and configure reviewers. Save the values in the table below as environment secrets. See [GitHub's guide to signing Xcode applications](https://docs.github.com/en/actions/how-tos/deploy/deploy-to-third-party-platforms/sign-xcode-applications). Keep certificates and provisioning profiles out of the repository.
3. Run the workflow manually on the default branch with `ad_hoc` checked. After the unsigned build and simulator tests pass, the signing job runs on a separate macOS runner. The script reads the Team ID and Bundle ID from the provisioning profile.
4. Download the IPA from `GladTerm-AdHoc` and install it on the registered device using Apple Configurator or Xcode's **Devices and Simulators** window. GitHub Actions builds the package. You still need a tool to install it. On Linux, [ideviceinstaller](https://github.com/libimobiledevice/ideviceinstaller) is an option to evaluate. It hasn't been verified on specific devices. The IPA embeds the provisioning profile, which contains device identifiers. Restrict access to the repository and its artifacts. GitHub keeps the signed artifact for one day.

| Environment secret | Value |
|---|---|
| `IOS_P12_BASE64` | Base64-encoded `.p12` file containing the Apple Distribution certificate and private key |
| `IOS_P12_PASSWORD` | Password used when exporting the `.p12` file |
| `IOS_PROFILE_BASE64` | Base64-encoded Ad Hoc `.mobileprovision` file |

### Build locally on a Mac with Apple silicon

Install Xcode 26 or later, stable Rust, and Homebrew. Run these commands from the repository root.

```bash
brew install xcodegen librsvg
mobile/ios/prepare.sh
open mobile/ios/GladTerm.xcodeproj
```

The generated project, Swift bindings, and static libraries stay out of version control. Rerun `prepare.sh` after changing the Rust core, project configuration, or list of Swift source files.

The interface and local network permission prompt use `Localizable.strings` and `InfoPlist.strings` in `App/*.lproj`. Edit the English, French and Simplified Chinese files directly. To regenerate the Traditional Chinese translations, install OpenCC 1.4.1 and run `python3 scripts/localize.py --platform ios` from the repository root. The build also refreshes these files when the Simplified Chinese source changes.

## Test the Swift and Rust integration on Linux

This test requires Swift 6.2 for Linux, Rust, and the repository's [OpenSSH test fixture](../../tests/ssh_tunnel.py). Run the commands from the repository root. The test generates temporary keys in an isolated environment and connects to a real Bash session in both read-only and control modes. It checks foreground program metadata, Chinese input, sending Enter separately, navigating history with Up and Down, releasing control and Swift object deinitialization. It runs without the iOS SDK and doesn't cover SwiftUI or Keychain.

```bash
cargo build --locked --release
(cd mobile/core && cargo build --locked --features bindings --lib --bin bindgen)
PYTHONPATH="$PWD:$PWD/mobile/tests" python3 mobile/ios/Tests/connection.py
```
