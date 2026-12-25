#!/bin/bash
# Install, update and remove the AppImage with the Homebrew Cask, as its notice
# of a new version says. Works only on a hosted runner, in the home directory.
# FILES has a folder for each version, and the older one is current/.
set -euo pipefail
[[ ${RUNNER_ENVIRONMENT:-} == github-hosted ]] || { echo 'Run this on a hosted runner.' >&2; exit 1; }
files=$(realpath "$1") pictures=$(realpath "$2")
cd "$(dirname "$0")/.."
old=$(cat "$files/current/version") new=$(cat "$files/next/version")
work=$(mktemp -d)
eval "$(/home/linuxbrew/.linuxbrew/bin/brew shellenv)"
export HOMEBREW_NO_ENV_HINTS=1
brew update
brew --version
tap=$work/homebrew-tap
cask=$tap/Casks/gladterm.rb
name=gladterm-test/tap/gladterm
git init -q -b main "$tap"
mkdir "$tap/Casks"
# The Cask also names the images for macOS and the other CPU.
offer() {
    for file in macos-{x86_64,aarch64}.dmg linux-aarch64.AppImage; do echo test > "$files/$2/gladterm-$1-$file"; done
    scripts/homebrew_cask.py "$1" --dist "$files/$2" > "$cask"
    if [[ ${3:-} == here ]]; then
        sed -i "s|https://github.com/gladoffice/gladterm/releases/download/v#{version}/|http://127.0.0.1:8001/$2/|" "$cask"
    fi
    git -C "$tap" add .
    git -C "$tap" -c user.name=Test -c user.email=test@example.com commit -qm "gladterm $1"
}
offer "$old" current
brew tap gladterm-test/tap "$tap"
brew trust --cask "$name"
brew style --cask "$name"
brew audit --cask --strict "$name"

python3 -m http.server 8001 --bind 127.0.0.1 --directory "$files" &> /dev/null &
cat > "$work/releases.py" <<'PY'
import json, sys
from http.server import BaseHTTPRequestHandler, HTTPServer
class Release(BaseHTTPRequestHandler):
    def do_GET(self):
        body = json.dumps({"tag_name": f"v{sys.argv[1]}", "body": "- A test release."}).encode()
        self.send_response(200)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)
HTTPServer(("127.0.0.1", 8000), Release).serve_forever()
PY
python3 "$work/releases.py" "$new" &> /dev/null &
trap 'kill $(jobs -p) || true' EXIT
offer "$old" current here
brew update
brew install --cask "$name"
desktop-file-validate ~/.local/share/applications/gladterm.desktop
icon=$(sed -n 's/^Icon=//p' ~/.local/share/applications/gladterm.desktop)
[[ -s $icon ]]

mkdir -m 700 "$work/run"
export XDG_RUNTIME_DIR=$work/run DISPLAY=:7 XDG_SESSION_TYPE=x11 LP_NUM_THREADS=2 GLADTERM_UPDATE_PORT=8000
export PIPEWIRE_REMOTE=none PULSE_SERVER=unix:/dev/null ALSA_CONFIG_PATH=/dev/null
Xvfb :7 -screen 0 1280x960x24 &> /dev/null &
sleep 2
start() {
    gladterm open &> "$work/window.log" &
    sleep 12
}
version() { gladterm --version | cut -d' ' -f2; }
[[ $(version) == "$old" ]]
start
gladterm update check
command=$(gladterm update notes --json | tee /dev/stderr | jq -r .command)
[[ $command == 'brew update && brew upgrade --cask gladterm' ]]
import -window root "$pictures/homebrew-icon.png"
xdotool mousemove 973 73 click 1
sleep 1
import -window root "$pictures/homebrew-notice.png"
if cmp -s "$pictures/homebrew-icon.png" "$pictures/homebrew-notice.png"; then exit 1; fi
session=$(gladterm list | cut -d' ' -f1)
offer "$new" next here
bash -euc "$command"
[[ $(version) == "$new" && $(gladterm list | cut -d' ' -f1) == "$session" ]]
pkill -x gladterm-ui
sleep 1
gladterm close "$session"
gladterm stop
brew uninstall --cask gladterm
[[ ! -e ~/Applications/GladTerm.AppImage && ! -e ~/.local/share/applications/gladterm.desktop ]]
hash -r
if command -v gladterm; then exit 1; fi
echo "The Cask updated from $old to $new and kept the session."
