#!/bin/bash
# Sign GladTerm.app, put it into a disk image and write the checksum. With an
# Apple identity and API key, Apple also notarizes both. The Bash 3.2 of macOS
# runs this script. docs/packaging.md describes the variables.
set -euo pipefail
usage='Usage: scripts/macos-image.sh GladTerm.app IMAGE.dmg'
app=${1:?$usage}
image=${2:?$usage}
rules=$(cd "$(dirname "$0")/../packaging/macos" && pwd)
identity=${GLADTERM_SIGN_IDENTITY:-}
key=${GLADTERM_NOTARY_KEY:-}
if [[ $key ]]; then
    : "${identity:?Set GLADTERM_SIGN_IDENTITY too}"
    login=(--key "$key" --key-id "${GLADTERM_NOTARY_KEY_ID:?}" --issuer "${GLADTERM_NOTARY_ISSUER:?}")
fi
work=$(mktemp -d "$(dirname "$image")/image.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT

# Without an identity, sign ad hoc. Apple silicon requires at least that. The
# hardened runtime is on either way, so every build tests what it forbids.
sign() {
    if [[ $identity ]]; then
        codesign --force --timestamp --sign "$identity" "$@"
    else
        codesign --force --sign - "$@"
    fi
}

# Ask Apple to check a file. An older notarytool succeeds for a refused one too.
notarize() {
    local result id
    result=$(xcrun notarytool submit "$1" "${login[@]}" --wait --timeout 1h --output-format json) || true
    echo "$result"
    if [[ $(plutil -extract status raw -o - - <<< "$result") != Accepted ]]; then
        id=$(plutil -extract id raw -o - - <<< "$result") &&
            xcrun notarytool log "$id" "${login[@]}"
        echo "Apple did not notarize $(basename "$1")." >&2
        exit 1
    fi
}

for file in "$app"/Contents/MacOS/*; do
    case ${file##*/} in
        gladterm) ;; # Signed with the application, last.
        # macOS asks these about the microphone, contacts, other applications
        # and so on when a program in a terminal wants to use them.
        gladtermd|gladterm-ui)
            sign --options runtime --entitlements "$rules/entitlements.plist" "$file" ;;
        *) sign --options runtime "$file" ;;
    esac
done
sign --options runtime --entitlements "$rules/entitlements.plist" "$app"
codesign --verify --deep --strict "$app"
if [[ $key ]]; then
    # Staple the application itself. A copy then opens without a network.
    ditto -c -k --keepParent "$app" "$work/app.zip"
    notarize "$work/app.zip"
    xcrun stapler staple "$app"
fi

mkdir "$work/GladTerm"
ditto "$app" "$work/GladTerm/GladTerm.app"
ln -s /Applications "$work/GladTerm/Applications"
new=$work/$(basename "$image")
# Another program, such as a virus scan, can briefly keep the new volume busy.
for try in 1 2 3; do
    if hdiutil create -ov -volname GladTerm -srcfolder "$work/GladTerm" -fs HFS+ -format UDZO "$new"; then break; fi
    if [[ $try == 3 ]]; then exit 1; fi
    sleep 10
done
if [[ $identity ]]; then sign "$new"; fi
if [[ $key ]]; then
    notarize "$new"
    xcrun stapler staple "$new"
    # Gatekeeper decides here as it does on the computer of a user.
    spctl --assess --type execute --verbose=2 "$app"
    spctl --assess --type open --context context:primary-signature --verbose=2 "$new"
fi
(cd "$work" && shasum -a 256 "${new##*/}" > "${new##*/}.sha256")
mv -- "$new" "$new.sha256" "$(dirname "$image")/"
if [[ $key ]]; then
    echo "Signed and notarized: $image"
elif [[ $identity ]]; then
    echo "Signed but NOT notarized, so macOS blocks the first launch: $image"
else
    echo "NOT signed by a developer and not notarized, so macOS blocks the first launch: $image"
fi
