#!/bin/bash
# Put the signing identity of a workflow run into its own keychain and print the
# variables for scripts/macos-image.sh. Reads the five MACOS_* secrets that
# docs/packaging.md lists. Without any of them it prints nothing.
set -euo pipefail
dir=${1:?Usage: scripts/macos-identity.sh EMPTY_PRIVATE_DIR}
names=(MACOS_CERTIFICATE MACOS_CERTIFICATE_PASSWORD MACOS_NOTARY_KEY MACOS_NOTARY_KEY_ID MACOS_NOTARY_ISSUER)
missing=()
for name in "${names[@]}"; do
    if [[ -z ${!name:-} ]]; then missing+=("$name"); fi
done
if [[ ${#missing[@]} == "${#names[@]}" ]]; then exit 0; fi
if [[ ${#missing[@]} != 0 ]]; then
    echo "Add these repository secrets too, or remove the others: ${missing[*]}" >&2
    exit 1
fi

umask 077
keychain=$dir/signing.keychain-db
password=$(uuidgen)
security create-keychain -p "$password" "$keychain"
security set-keychain-settings -lut 21600 "$keychain" # Locks after six hours.
security unlock-keychain -p "$password" "$keychain"
base64 -D <<< "$MACOS_CERTIFICATE" > "$dir/identity.p12"
security import "$dir/identity.p12" -k "$keychain" -P "$MACOS_CERTIFICATE_PASSWORD" -T /usr/bin/codesign >&2
rm "$dir/identity.p12"
security set-key-partition-list -S apple-tool:,apple: -s -k "$password" "$keychain" > /dev/null
# codesign finds a certificate only in the keychains on this list.
others=()
while IFS= read -r other; do
    other=${other#*\"}
    others+=("${other%\"*}")
done < <(security list-keychains -d user)
security list-keychains -d user -s "$keychain" "${others[@]}"
identity=$(security find-identity -p codesigning "$keychain" |
    awk '/"Developer ID Application: / { print $2; exit }')
if [[ -z $identity ]]; then
    echo 'MACOS_CERTIFICATE needs a "Developer ID Application" certificate with its private key.' >&2
    exit 1
fi
printf '%s\n' "$MACOS_NOTARY_KEY" > "$dir/notary.p8"
printf '%s\n' "GLADTERM_SIGN_IDENTITY=$identity" "GLADTERM_NOTARY_KEY=$dir/notary.p8" \
    "GLADTERM_NOTARY_KEY_ID=$MACOS_NOTARY_KEY_ID" "GLADTERM_NOTARY_ISSUER=$MACOS_NOTARY_ISSUER"
