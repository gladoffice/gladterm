#!/bin/bash
# Update GladTerm from a disk image and with the Homebrew Cask, as its notice of
# a new version says. Uses the images of a workflow run. Works only on a hosted
# runner, because both install into /Applications.
set -euo pipefail
[[ ${RUNNER_ENVIRONMENT:-} == github-hosted ]] || { echo 'Run this on a hosted runner.' >&2; exit 1; }
dist=$(cd "${1:?Pass the folder with both images and their checksums}" && pwd)
cd "$(dirname "$0")/.."
out=$(mkdir -p "${2:?Pass a folder for pictures}" && cd "$2" && pwd)
work=$(mktemp -d /private/tmp/gb.XXXXXX)
arch=$(uname -m)
arch=${arch/arm64/aarch64}
image=$(ls "$dist"/*-macos-"$arch".dmg)
version=${image##*/gladterm-}
version=${version%-macos-"$arch".dmg}
next=99.0.0-beta.1
failed=0
app=/Applications/GladTerm.app
mkdir "$work/run" "$work/disk"

# Ask the installed application about a newer release on a server here.
cat > "$work/releases.py" <<PY
import json
from http.server import BaseHTTPRequestHandler
from socketserver import ThreadingTCPServer
class Release(BaseHTTPRequestHandler):
    def do_GET(self):
        body = json.dumps({"tag_name": "v$next", "body": "- Faster."}).encode()
        self.send_response(200)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)
# HTTPServer looks up the name of this computer first, which can take a minute.
ThreadingTCPServer(("127.0.0.1", 8766), Release).serve_forever()
PY
python3 "$work/releases.py" 2> /dev/null &
releases=$!
answers() {
    for _ in {1..120}; do
        if curl -fs --max-time 2 -o /dev/null "http://127.0.0.1:$1/"; then return; fi
        sleep 1
    done
    echo "::error::The test server on port $1 does not answer." >&2
    exit 1
}
answers 8766
trap 'kill "$releases"' EXIT
gt=(env XDG_RUNTIME_DIR="$work/run" XDG_CONFIG_HOME="$work/config" XDG_STATE_HOME="$work/state"
    GLADTERM_UPDATE_PORT=8766 GLADTERM_GPU=1 "$app/Contents/MacOS/gladterm")
start() {
    : > "$work/log"
    "${gt[@]}" open > "$work/log" 2>&1 &
    desktop=$!
    for _ in {1..300}; do
        if grep -q '^GPU' "$work/log"; then sleep 1; return; fi
        sleep 0.1
    done
    cat "$work/log"
    exit 1
}
stop() {
    kill "$desktop" 2> /dev/null || true
    wait "$desktop" || true
    for id in $("${gt[@]}" list | cut -d' ' -f1); do "${gt[@]}" close "$id"; done
    "${gt[@]}" stop || true
}
# The notice must contain the given steps.
notice() {
    "${gt[@]}" update check || true
    "${gt[@]}" update notes --json | tee "$work/notes" || true
    if ! grep -qF -- "$1" "$work/notes"; then
        echo "::error::The notice does not say: $1"
        failed=1
    fi
    screencapture -x "$out/notice-$2.png"
}
# Finder replaces the application, as after dragging it from the image.
hdiutil attach -quiet -readonly -nobrowse -mountpoint "$work/disk" "$image"
drag() {
    osascript - "$work/disk/GladTerm.app" <<'APPLESCRIPT'
on run {source}
    set old to POSIX file source as alias
    with timeout of 60 seconds
        tell application "Finder" to duplicate old to (path to applications folder) with replacing
    end timeout
end run
APPLESCRIPT
}
drag
start
notice 'quit GladTerm and replace it in Applications' dmg
inode=$(stat -f %i "$app/Contents/MacOS/gladtermd")
if drag; then
    echo 'Finder replaces the application while it is open.'
else
    echo 'Finder does not replace the application while it is open.'
fi
screencapture -x "$out/finder-replace.png"
"${gt[@]}" list # The service goes on.
kill "$desktop"
wait "$desktop" || true
if drag; then
    echo 'Finder replaces the application while only its service runs.'
else
    echo '::error::Finder does not replace the application while its service runs.'
    failed=1
fi
stop
drag
[[ $(stat -f %i "$app/Contents/MacOS/gladtermd") != "$inode" ]]
"$app/Contents/MacOS/gladterm" --version
hdiutil detach -quiet "$work/disk"
rm -rf "$app"

export HOMEBREW_NO_AUTO_UPDATE=1 HOMEBREW_NO_INSTALL_CLEANUP=1 HOMEBREW_NO_ENV_HINTS=1
brew --version
git -c init.defaultBranch=main init -q "$work/homebrew-tap"
mkdir "$work/homebrew-tap/Casks"
cask=$work/homebrew-tap/Casks/gladterm.rb
save() {
    git -C "$work/homebrew-tap" add .
    git -C "$work/homebrew-tap" -c user.name=Test -c user.email=test@example.com commit -qm "$1"
}
# The Cask also names the files for Linux. Their content does not matter here.
for cpu in x86_64 aarch64; do echo test > "$dist/gladterm-$version-linux-$cpu.AppImage"; done
scripts/homebrew_cask.py "$version" --dist "$dist" > "$cask"
cat "$cask"
save "gladterm $version"
brew tap gladterm-test/tap "$work/homebrew-tap"
name=gladterm-test/tap/gladterm
trust() { if brew trust --help > /dev/null 2>&1; then brew trust --cask "$name"; fi; }
trust
# The published cask as it is, with the real addresses.
brew style --cask "$name" || failed=1
brew audit --cask --strict "$name" || failed=1
# The latest release on GitHub, whatever it is, keeps its suffix.
latest=$(gh release view --repo gladoffice/gladterm --json tagName --jq .tagName)
# Anonymous requests share a small limit with other jobs at the same address.
HOMEBREW_GITHUB_API_TOKEN="${GH_TOKEN:-}" brew livecheck --cask --json "$name" | tee "$work/livecheck" || true
if ! grep -qF "\"latest\": \"${latest#v}\"" "$work/livecheck"; then
    echo "::error::livecheck does not find $latest"
    failed=1
fi

# From here on the images come from this computer. The second version is the
# same image under the name of a newer release.
mkdir -p "$work/files/v$version" "$work/files/v$next"
cp "$dist"/*.{dmg,AppImage} "$work/files/v$version/"
for file in "$work/files/v$version"/*; do
    other=${file##*/}
    cp "$file" "$work/files/v$next/${other/$version/$next}"
done
python3 -m http.server 8765 --bind 127.0.0.1 --directory "$work/files" > "$work/server.log" 2>&1 &
server=$!
answers 8765
trap 'kill "$server" "$releases"' EXIT
local_cask() {
    scripts/homebrew_cask.py "$1" --dist "$work/files/v$1" |
        sed 's|"https://github.com/gladoffice/gladterm/releases/download/|"http://127.0.0.1:8765/|' > "$cask"
    save "gladterm $1"
}
local_cask "$version"
brew update
trust
brew install --cask "$name"
[[ $(command -v gladterm) -ef /Applications/GladTerm.app/Contents/MacOS/gladterm ]]
gladterm --version | grep -F "$version"
xattr -p com.apple.quarantine /Applications/GladTerm.app
if spctl --assess --type execute --verbose=2 "$app"; then
    echo 'Gatekeeper accepts the application.'
else
    # Show what a person sees at the first launch and where to allow it.
    echo 'Gatekeeper blocks the first launch.'
    spctl --status || true
    perl -e 'alarm 20; exec @ARGV' open "$app" || true
    sleep 6
    screencapture -x "$out/first-launch.png"
    osascript -e 'tell application "System Events" to get value of static texts of windows of process "CoreServicesUIAgent"' || true
    osascript -e 'tell application "System Events" to get name of buttons of windows of process "CoreServicesUIAgent"' || true
    osascript -e 'tell application "System Events" to tell process "CoreServicesUIAgent"
        repeat with panel in windows
            if exists button "Done" of panel then click button "Done" of panel
        end repeat
    end tell' || true
    sleep 2
    open 'x-apple.systempreferences:com.apple.settings.PrivacySecurity.extension?Security'
    sleep 8
    screencapture -x "$out/open-anyway.png"
    osascript -e 'tell application "System Settings" to quit' || true
    xattr -d -r com.apple.quarantine "$app"
fi
# What the notice in GladTerm shows for an installation with Homebrew.
command='brew update && brew upgrade --cask gladterm'
start
notice "$command" homebrew
session=$("${gt[@]}" list | cut -d' ' -f1)
local_cask "$next"
bash -euc "$command"
# The open window and its session go on in the previous version.
if ! kill -0 "$desktop" || [[ -z $session || $("${gt[@]}" list | cut -d' ' -f1) != "$session" ]]; then
    echo '::error::The upgrade closed the window or its session.'
    failed=1
fi
screencapture -x "$out/upgraded.png"
stop
brew list --cask --versions gladterm | grep -F "$next"
gladterm --version
# An uninstallation keeps settings.
mkdir -p ~/.config/gladterm
touch ~/.config/gladterm/kept
brew uninstall --cask gladterm
[[ ! -e /Applications/GladTerm.app && -e ~/.config/gladterm/kept ]]
hash -r
if command -v gladterm; then exit 1; fi
# With --zap it also deletes what macOS and GladTerm saved.
preferences=~/Library/Preferences/dev.gladterm.desktop.plist
touch "$preferences"
# Homebrew forgets the trust with the uninstallation.
trust
brew uninstall --cask --zap --force "$name"
[[ ! -e ~/.config/gladterm && ! -e $preferences ]]
brew untap gladterm-test/tap
if ((failed)); then exit 1; fi
echo 'The disk image and the Cask passed style, audit, livecheck, installation, update and removal.'
