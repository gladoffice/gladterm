#!/bin/bash
# GitHub-hosted macOS runner only. Import credentials after the unprivileged build.
set -euo pipefail
cd "$(dirname "$0")"
: "${RUNNER_TEMP:?Run through the ios-signing environment.}"
: "${IOS_P12_BASE64:?Set IOS_P12_BASE64 in ios-signing.}"
: "${IOS_P12_PASSWORD:?Set IOS_P12_PASSWORD in ios-signing.}"
: "${IOS_PROFILE_BASE64:?Set IOS_PROFILE_BASE64 in ios-signing.}"
umask 077
dir=$(mktemp -d "$RUNNER_TEMP/gladterm.XXXXXXXX")
keychain="$dir/build.keychain-db"
profile=""
cleanup() {
  security delete-keychain "$keychain" || true
  if [[ -n "$profile" ]]; then rm -f "$profile"; fi
  rm -rf "$dir"
}
trap cleanup EXIT
printf '%s' "$IOS_P12_BASE64" | base64 -D > "$dir/key.p12"
printf '%s' "$IOS_PROFILE_BASE64" | base64 -D > "$dir/profile.mobileprovision"
unset IOS_P12_BASE64 IOS_PROFILE_BASE64
password=$(openssl rand -hex 32)
security create-keychain -p "$password" "$keychain"
security unlock-keychain -p "$password" "$keychain"
security import "$dir/key.p12" -k "$keychain" -P "$IOS_P12_PASSWORD" -T /usr/bin/codesign
unset IOS_P12_PASSWORD
security set-key-partition-list -S apple-tool:,apple: -k "$password" "$keychain" >/dev/null
security list-keychains -d user -s "$keychain"
security cms -D -i "$dir/profile.mobileprovision" > "$dir/profile.plist"
python3 - "$dir" <<'PY'
import plistlib
import sys
from pathlib import Path

directory = Path(sys.argv[1])
p = plistlib.loads((directory / 'profile.plist').read_bytes())
entitlements = p['Entitlements']
app = entitlements['application-identifier'].split('.', 1)[1]
if not p.get('ProvisionedDevices') or entitlements.get('get-task-allow') or '*' in app:
    sys.exit('Use an Ad Hoc profile with an explicit App ID and registered devices.')
team = p['TeamIdentifier'][0]
opts = dict(method='release-testing', signingStyle='manual', teamID=team,
            signingCertificate='Apple Distribution', provisioningProfiles={app: p['UUID']})
(directory / 'options.plist').write_bytes(plistlib.dumps(opts))
(directory / 'bundle').write_text(app)
PY
uuid=$(plutil -extract UUID raw "$dir/profile.plist")
team=$(plutil -extract teamID raw "$dir/options.plist")
profiles="$HOME/Library/Developer/Xcode/UserData/Provisioning Profiles"
mkdir -p "$profiles"
profile="$profiles/$uuid.mobileprovision"
cp "$dir/profile.mobileprovision" "$profile"
xcodebuild -project GladTerm.xcodeproj -scheme GladTerm -configuration Release \
  -destination 'generic/platform=iOS' -archivePath Build/GladTerm.xcarchive \
  CODE_SIGN_STYLE=Manual DEVELOPMENT_TEAM="$team" PRODUCT_BUNDLE_IDENTIFIER="$(cat "$dir/bundle")" \
  CODE_SIGN_IDENTITY="Apple Distribution" PROVISIONING_PROFILE_SPECIFIER="$uuid" archive
xcodebuild -exportArchive -archivePath Build/GladTerm.xcarchive \
  -exportOptionsPlist "$dir/options.plist" -exportPath Build/Export
