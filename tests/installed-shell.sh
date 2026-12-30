#!/bin/bash
# Type into a window of the installed gladterm on PATH and end its session.
set -euo pipefail
version=${1:?Pass the expected GladTerm version}
[[ $(gladterm --version) == "GladTerm $version ("*")" ]]
exec env XDG_SESSION_TYPE=x11 LP_NUM_THREADS=2 GLADTERM_UPDATE_PORT=0 SHELL=/bin/bash LANG=C.UTF-8 \
    PIPEWIRE_REMOTE=none PULSE_SERVER=unix:/dev/null ALSA_CONFIG_PATH=/dev/null \
    xvfb-run -a -s '-screen 0 1280x960x24' bash -eu <<'SH'
work=$(mktemp -d)
export XDG_RUNTIME_DIR=$work XDG_CONFIG_HOME=$work/config XDG_STATE_HOME=$work/state
gladterm open > "$work/session" &
window=$!
trap 'kill "$window" || true; gladterm close "$(head -n1 "$work/session")"; gladterm stop; rm -r -- "$work"' EXIT
wid=$(timeout 60 xdotool search --sync --onlyvisible --class gladterm | head -n1)
xdotool windowfocus "$wid"
xdotool type --delay 25 'echo $((113*7))'
xdotool key Return
for _ in {1..100}; do
    if gladterm cli get-text 2>/dev/null | grep -Fx 791; then exit 0; fi
    sleep 0.1
done
echo 'The installed terminal did not display the Bash result.' >&2
exit 1
SH
