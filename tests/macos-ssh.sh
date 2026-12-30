#!/bin/bash
# Start the service over SSH and look at what the user learns about it. macOS
# refuses the login keychain to everything outside the desktop session. Build
# both release programs first. This lets a new key sign in to this account, so
# run it on a disposable Mac. The argument is a folder for a picture.
set -euo pipefail
out=$(mkdir -p "$1" && cd "$1" && pwd)
cd "$(dirname "$0")/.."
if [[ ! ${CI:-} ]]; then echo 'Run this in CI. It changes who can sign in.' >&2; exit 1; fi
work=$(mktemp -d /private/tmp/gs.XXXXXX)
mkdir -p "$work/run" "$work/config/gladterm"
echo '{"check_updates":false,"notification_sound":"off"}' > "$work/config/gladterm/settings.json"
settings=(XDG_RUNTIME_DIR="$work/run" XDG_CONFIG_HOME="$work/config" XDG_STATE_HOME="$work/state" GLADTERM_UPDATE_PORT=0)
finish() {
    status=$?
    screencapture -x "$out/ssh-last.png" || true
    if [[ ${desktop:-} ]]; then kill "$desktop" 2>/dev/null || true; fi
    stop || true
    security delete-generic-password -s gladterm-test > /dev/null 2>&1 || true
    exit "$status"
}
trap finish EXIT
here() { env "${settings[@]}" ./gladterm "$@"; }
stop() {
    for id in $(here list | cut -d' ' -f1); do here close "$id"; done
    here stop
}
service() {
    /usr/bin/python3 - "$work/run" <<'PY'
import json, pathlib, socket, sys
client = socket.socket(socket.AF_UNIX)
client.connect(str(next(pathlib.Path(sys.argv[1]).glob("*/control"))))
client.sendall(b'{"op":"list"}\n')
print(json.loads(client.makefile().readline())["desktop"])
PY
}

mkdir -p ~/.ssh
chmod 700 ~/.ssh
ssh-keygen -q -t ed25519 -N '' -C fixture -f "$work/key"
cat "$work/key.pub" >> ~/.ssh/authorized_keys
chmod 600 ~/.ssh/authorized_keys
sudo systemsetup -setremotelogin on
over_ssh() {
    ssh -i "$work/key" -o BatchMode=yes -o StrictHostKeyChecking=no \
        -o UserKnownHostsFile=/dev/null localhost "cd '$PWD' && env ${settings[*]} $*"
}

# In the desktop session everything works and nobody says anything.
security add-generic-password -a me -s gladterm-test -w keychain-works
here open --detach -- /bin/cat 2> "$work/said"
if grep keychain "$work/said"; then exit 1; fi
[[ $(service) == True ]]
stop

over_ssh ./gladterm open --detach -- /usr/bin/security find-generic-password -s gladterm-test -w 2> "$work/said"
cat "$work/said"
grep -q 'cannot use the login keychain' "$work/said"
[[ $(service) == False ]]
sleep 2
here terminal read --session 1 | tee "$work/read"
if grep keychain-works "$work/read"; then echo 'macOS allows it now' >&2; exit 1; fi

# The window finds that service and says why programs seem signed out.
env "${settings[@]}" GLADTERM_GPU=1 SHELL=/bin/zsh ./gladterm > "$work/desktop.log" 2>&1 &
desktop=$!
for _ in {1..300}; do
    if grep -q '^GPU' "$work/desktop.log"; then break; fi
    sleep 0.1
done
sleep 4
screencapture -x "$out/ssh-service.png"
kill -0 "$desktop"
