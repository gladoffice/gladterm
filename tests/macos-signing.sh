#!/bin/bash
# Try the signing scripts with a certificate made here and a stand-in for the
# services of Apple. Real notarization needs an Apple Developer account.
set -euo pipefail
usage='Usage: tests/macos-signing.sh GladTerm.app'
app=$(cd "${1:?$usage}" && pwd)
cd "$(dirname "$0")/.."
work=$(mktemp -d /private/tmp/gs.XXXXXXXX)
keychains=()
while IFS= read -r line; do
    line=${line#*\"}
    keychains+=("${line%\"*}")
done < <(security list-keychains -d user)
cleanup() {
    # A failed command wrote its reason to a file that goes away below.
    if (($?)); then cat "$work/message" "$work/log" >&2 2>/dev/null || true; fi
    security list-keychains -d user -s "${keychains[@]}"
    security delete-keychain "$work/keys/signing.keychain-db" 2>/dev/null || true
    rm -rf "$work"
}
trap cleanup EXIT
ditto "$app" "$work/GladTerm.app"
mkdir "$work/bin" "$work/keys" "$work/none" "$work/out"

# Without secrets nothing is set. With some of them the message names the rest.
[[ -z $(scripts/macos-identity.sh "$work/none") ]]
if MACOS_CERTIFICATE=x scripts/macos-identity.sh "$work/none" 2> "$work/message"; then exit 1; fi
grep -q 'MACOS_CERTIFICATE_PASSWORD MACOS_NOTARY_KEY MACOS_NOTARY_KEY_ID MACOS_NOTARY_ISSUER' "$work/message"

cat > "$work/openssl.cnf" <<'CNF'
[req]
distinguished_name = name
x509_extensions = code
prompt = no
[name]
CN = Developer ID Application: GladTerm test (TEST000000)
OU = TEST000000
[code]
basicConstraints = critical,CA:false
keyUsage = critical,digitalSignature
extendedKeyUsage = critical,codeSigning
CNF
/usr/bin/openssl req -x509 -newkey rsa:2048 -nodes -days 2 -config "$work/openssl.cnf" \
    -keyout "$work/key.pem" -out "$work/cert.pem" 2>/dev/null
/usr/bin/openssl pkcs12 -export -inkey "$work/key.pem" -in "$work/cert.pem" \
    -passout pass:test -out "$work/test.p12"
MACOS_CERTIFICATE=$(base64 -i "$work/test.p12") MACOS_CERTIFICATE_PASSWORD=test \
    MACOS_NOTARY_KEY='test key' MACOS_NOTARY_KEY_ID=KEY MACOS_NOTARY_ISSUER=ISSUER \
    scripts/macos-identity.sh "$work/keys" > "$work/env"
grep -qx 'test key' "$work/keys/notary.p8"
[[ ! -e $work/keys/identity.p12 ]]

cat > "$work/bin/xcrun" <<'SH'
#!/bin/bash
echo "$*" >> "$APPLE/calls"
case "$1 $2" in
    'notarytool submit')
        [[ "$*" == *'--key-id KEY --issuer ISSUER --wait'* && -s $3 ]] || exit 1
        echo "{\"id\":\"1234\",\"status\":\"$(cat "$APPLE/answer")\"}" ;;
    'notarytool log') echo 'The reason Apple gave' ;;
    'stapler staple') [[ -e $3 ]] ;;
    *) exec /usr/bin/xcrun "$@" ;;
esac
SH
cat > "$work/bin/spctl" <<'SH'
#!/bin/bash
echo "spctl $*" >> "$APPLE/calls"
SH
chmod +x "$work"/bin/*
image() {
    local line settings=()
    while IFS= read -r line; do settings+=("$line"); done < "$work/env"
    env APPLE="$work" PATH="$work/bin:$PATH" "${settings[@]}" \
        scripts/macos-image.sh "$work/GladTerm.app" "$work/out/$1.dmg"
}
echo Invalid > "$work/answer"
if image refused > "$work/log" 2>&1; then exit 1; fi
grep -q 'The reason Apple gave' "$work/log"
grep -q 'Apple did not notarize' "$work/log"
[[ -z $(ls "$work/out") ]]
echo Accepted > "$work/answer"
: > "$work/calls"
image signed | tail -n1 | grep '^Signed and notarized'
cat "$work/calls"
[[ $(grep -c '^notarytool submit' "$work/calls") == 2 ]]
[[ $(grep -c '^stapler staple' "$work/calls") == 2 ]]
[[ $(grep -c '^spctl --assess' "$work/calls") == 2 ]]
for file in "$work/out/signed.dmg" "$work"/GladTerm.app/Contents/MacOS/*; do
    details=$(codesign --display --verbose=4 "$file" 2>&1)
    [[ $details == *'Authority=Developer ID Application: GladTerm test'* ]]
    # Apple notarizes only signatures with its own time.
    [[ $details == *'Timestamp='* ]]
done
echo 'Signing, refusal, notarization order and stapling passed with stand-ins for Apple.'
