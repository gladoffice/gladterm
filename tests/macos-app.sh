#!/bin/bash
# Run the packaged daemon and CLI from a DMG for this CPU. The Bash 3.2 of
# macOS runs this script. It installs nothing outside a temporary directory.
# With a file name as the second argument it also checks and saves the icon.
set -euo pipefail
dmg=${1:?Pass a GladTerm DMG}
root=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d /private/tmp/gladterm.XXXXXXXX)
mkdir "$work/disk" "$work/home" "$work/bin"
cli=(env -i HOME="$work/home" XDG_RUNTIME_DIR="$work/home" PATH=/usr/bin:/bin SHELL=/bin/zsh
     "$work/bin/gladterm")
cleanup() {
    for id in $("${cli[@]}" list 2>/dev/null | cut -d' ' -f1); do "${cli[@]}" close "$id"; done
    "${cli[@]}" stop 2>/dev/null || true
    hdiutil detach -quiet "$work/disk" || true
    rm -rf "$work"
}
trap cleanup EXIT

(cd "$(dirname "$dmg")" && shasum -a 256 -c "$(basename "$dmg").sha256")
hdiutil attach -quiet -readonly -nobrowse -mountpoint "$work/disk" "$dmg"
[[ $(readlink "$work/disk/Applications") == /Applications ]]
ditto "$work/disk/GladTerm.app" "$work/My Apps/GladTerm.app"
app="$work/My Apps/GladTerm.app"
codesign --verify --deep --strict "$app"
# Every program has the hardened runtime. Only the three that macOS can ask on
# behalf of a program in a terminal have entitlements, and only these.
for file in "$app"/Contents/MacOS/*; do
    details=$(codesign --display --verbose=2 "$file" 2>&1)
    [[ $details == *flags=*runtime* ]] || { echo "No hardened runtime: $file" >&2; exit 1; }
    rights=$(codesign --display --entitlements - --xml "$file" 2>/dev/null | grep -o 'com\.apple[^<]*' || true)
    case ${file##*/} in
        gladterm|gladtermd|gladterm-ui)
            [[ $(sort <<< "$rights") == "$(grep -o 'com\.apple[^<]*' "$root/packaging/macos/entitlements.plist" | sort)" ]] ;;
        *) [[ -z $rights ]] ;;
    esac || { echo "Unexpected entitlements of $file: $rights" >&2; exit 1; }
done
if [[ ${GLADTERM_NOTARY_KEY:-} ]]; then
    xcrun stapler validate "$app"
    xcrun stapler validate "$dmg"
    spctl --assess --type execute --verbose=2 "$app"
fi
# A service must not run from the image.
if message=$("${cli[@]:0:${#cli[@]}-1}" "$work/disk/GladTerm.app/Contents/MacOS/gladterm" \
    open --detach 2>&1); then
    echo 'The service started from the disk image.' >&2
    exit 1
fi
[[ $message == *'Move GladTerm to Applications first'* ]]
plutil -lint "$app/Contents/Info.plist"
# What macOS shows when a program in a terminal asks for one of these.
for access in AppleEvents AudioCapture BluetoothAlways Calendars CalendarsFullAccess \
    CalendarsWriteOnlyAccess Camera Contacts LocalNetwork Location Microphone Motion \
    PhotoLibrary Reminders RemindersFullAccess SpeechRecognition SystemAdministration; do
    text=$(plutil -extract "NS${access}UsageDescription" raw "$app/Contents/Info.plist")
    [[ $text == 'A program running in GladTerm wants to '*. ]]
done
# More exact types could make GladTerm the default program for them.
types=$(plutil -extract CFBundleDocumentTypes xml1 -o - "$app/Contents/Info.plist")
[[ $(grep -c '>Alternate<' <<< "$types") == 2 ]]
[[ $(grep -o 'public\.[^<]*\|com\.[^<]*\|org\.[^<]*' <<< "$(grep '<string>' <<< "$types")" | xargs) == 'public.plain-text public.folder' ]]
[[ -s $app/Contents/Resources/GladTerm.icns ]]
if [[ ${2:-} ]]; then "$root/tests/macos-icon.sh" "$app" "$2"; fi
for notice in LICENSE NOTICE.md SECURITY.md; do
    cmp "$root/$notice" "$app/Contents/Resources/licenses/$notice"
done
for license in 7-Zip.txt FFmpeg.txt; do
    cmp "$root/licenses/$license" "$app/Contents/Resources/licenses/$license"
done
if [[ -e $app/Contents/MacOS/gladterm-ui ]]; then
    "$app/Contents/MacOS/7zz" i > /dev/null
    "$app/Contents/MacOS/ffmpeg" -version > /dev/null
fi
grep -q 'GladTerm macOS third-party notices' "$app/Contents/Resources/licenses/THIRD-PARTY-LICENSES.txt"

# The link that docs/macos.md suggests for the command line.
ln -s "$app/Contents/MacOS/gladterm" "$work/bin/gladterm"
"${cli[@]}" --version

# Default shells read the login files and find the shell integration.
cat > "$work/home/.zshrc" <<'SH'
locale charmap > "$HOME/charmap"
[[ -o login && -r $_gladterm_chat_script ]] && touch "$HOME/zsh-ready"
SH
# shellcheck disable=SC2016 # The login shell expands HOME.
echo 'touch "$HOME/bash-ready"' > "$work/home/.bash_profile"
wait_for() {
    for _ in {1..100}; do
        if [[ -e $1 ]]; then return; fi
        sleep 0.1
    done
    echo "Missing $1" >&2
    return 1
}
"${cli[@]}" open --detach -- "$app/Contents/MacOS/gladterm" --internal-shell
wait_for "$work/home/zsh-ready"
# Finder sets no locale, like the empty environment here.
[[ $(< "$work/home/charmap") == UTF-8 ]]
"${cli[@]}" open --detach -- /usr/bin/env SHELL=/bin/bash "$app/Contents/MacOS/gladterm" --internal-shell
wait_for "$work/home/bash-ready"
[[ $("${cli[@]}" list | grep -c 'running detached') == 2 ]]
echo "Checked $(basename "$dmg")"
