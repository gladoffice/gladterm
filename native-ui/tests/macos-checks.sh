#!/bin/bash
# Run child programs, Lua and Chat in a packaged application with the hardened
# runtime, and take pictures of emoji and symbols. Finder starts the desktop.
# The first argument is a directory for the pictures, the second the application.
set -euo pipefail
out=$(mkdir -p "$1" && cd "$1" && pwd)
app=$(cd "$2" && pwd)
cd "$(dirname "$0")/../.."
work=$(mktemp -d /private/tmp/gc.XXXXXX)
config=$work/home/.config/gladterm
mkdir -p "$config/views" "$config/chat-hooks" "$work/run" "$work/home/bin"
gt=(env -i HOME="$work/home" XDG_RUNTIME_DIR="$work/run" PATH="$work/home/bin:/usr/bin:/bin"
    SHELL=/bin/zsh LANG=en_US.UTF-8 GLADTERM_UPDATE_PORT=0 "$app/Contents/MacOS/gladterm")
finish() {
    status=$?
    screencapture -x "$out/checks-last.png" || true
    if [[ ${desktop:-} ]]; then kill "$desktop" 2>/dev/null || true; fi
    for id in $("${gt[@]}" list 2>/dev/null | cut -d' ' -f1); do "${gt[@]}" close "$id"; done
    "${gt[@]}" stop 2>/dev/null || true
    rm -rf "$work"
    if ((failures)); then exit 1; fi
    exit "$status"
}
trap finish EXIT
# One run on a Mac takes long, so go on after a failure to find others too.
failures=0
fail() {
    echo "::error::$*"
    "${gt[@]}" cli get-text || true
    screencapture -x "$out/checks-failure-$((failures + 1)).png" || true
    if ((++failures == 5)); then exit 1; fi
}
wait_for() {
    for _ in {1..300}; do
        if "$@" 2>/dev/null; then return; fi
        sleep 0.1
    done
    fail "Timed out: $*"
}
shows() { grep -qF -- "$1" < <("${gt[@]}" cli get-text); }
keys() { osascript -e "tell application \"System Events\" to $1"; }
paste_text() {
    LC_ALL=en_US.UTF-8 pbcopy <<< "$1"
    keys 'keystroke "v" using command down'
}
picture() { sleep 1; screencapture -x "$out/$1.png"; }
start() {
    printf '%s\n' "$1" > "$config/settings.json"
    : > "$work/desktop.log"
    open -n --env HOME="$work/home" --env XDG_RUNTIME_DIR="$work/run" --env GLADTERM_GPU=1 \
        --env GLADTERM_UPDATE_PORT=0 --env SHELL=/bin/zsh --env PATH="$work/home/bin:/usr/bin:/bin" \
        --stdout "$work/desktop.log" --stderr "$work/desktop.log" "$app"
    wait_for grep -q '^GPU' "$work/desktop.log"
    # Only this window writes to the log.
    desktop=$(lsof -t "$work/desktop.log" | head -n1)
    sleep 1
}
stop() {
    kill "$desktop"
    while kill -0 "$desktop" 2>/dev/null; do sleep 0.1; done
}

# Without this file zsh asks its questions for new users.
printf 'PROMPT="%%1~ %%# "\n' > "$work/home/.zshrc"
# One column each, then two columns each, then icons and other scripts. A bar
# after every sign shows whether it keeps its cells.
cat > "$work/home/symbols.txt" <<'TEXT'
1 |⏺|●|✻|✶|✢|✳|✽|⎿|❯|◐|☐|☒|✓|✗|⚠|ℹ|→|…|
2 |😀|👍|✅|⚡|🎉|🧑‍💻|👩🏽‍🚀|
3 |🇨🇳|🇯🇵|🇺🇸|🏴󠁧󠁢󠁥󠁮󠁧󠁿|
4 |❤️|❤|⚠️|▶️|⏺️|1️⃣|
TEXT
printf '5 |\xef\x81\xbb|\xee\x82\xa0|\xee\x9e\xa8|\xf3\xb0\x89\x8b| 中文|日本語|한국어| ╭─┤█\n' >> "$work/home/symbols.txt"

# A stand-in for an ACP agent. It answers with the prompt and the symbols.
cat > "$work/home/bin/sample-acp" <<'PY'
#!/usr/bin/python3 -u
import json, os
def send(**message):
    print(json.dumps({"jsonrpc": "2.0", **message}), flush=True)
def read():
    return json.loads(input())
send(id=read()["id"], result={"protocolVersion": 1, "agentCapabilities": {}})
send(id=read()["id"], result={"sessionId": "active"})
symbols = open(os.path.expanduser("~/symbols.txt")).read()
while True:
    turn = read()
    prompt = "".join(part.get("text", "") for part in turn["params"]["prompt"])
    lines = "\n".join(f"- {line}" for line in symbols.splitlines())
    text = f"Prompt: {prompt}\n\n**⏺ ✻ Bold 😀 🇨🇳** and `⏺ ✻ code 😀 🇨🇳`\n\n{lines}\n\n```text\n{symbols}```"
    send(method="session/update", params={"sessionId": "active", "update": {
        "sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": text}}})
    send(id=turn["id"], result={"stopReason": "end_turn"})
PY
chmod +x "$work/home/bin/sample-acp"

# Lua in the service, a view, a Chat hook and a script.
echo 'env.FROM_LUA = "startup"' > "$config/startup.lua"
cp plugins/views/snippets.lua "$config/views/"
cp plugins/chat-hooks/20-language.lua "$config/chat-hooks/"

start '{"notification_sound":"off"}'
wait_for shows '%'
# shellcheck disable=SC2016 # The shell in the terminal expands this.
keys 'keystroke "echo $((6*7))$FROM_LUA; cat ~/symbols.txt"'
keys 'key code 36'
wait_for shows 42startup
wait_for shows '한국어'
picture symbols-terminal
# A child of a hardened program is not hardened itself, so it can load a
# library of its own, such as a Python module or an injected allocator.
if command -v cc > /dev/null; then
    cc -include unistd.h -x c -dynamiclib -o "$work/home/own.dylib" - <<'C'
__attribute__((constructor)) static void start(void) { write(1, "loaded\n", 7); }
C
    echo 'int main(void) { return 0; }' | cc -x c -o "$work/home/own" -
    # shellcheck disable=SC2016 # The shell in the terminal expands this.
    keys 'keystroke "DYLD_INSERT_LIBRARIES=$HOME/own.dylib ~/own"'
    keys 'key code 36'
    wait_for shows loaded
fi
"${gt[@]}" lua examples/window.lua "$work/home" || fail 'The Lua script failed'
wait_for shows '%'
"${gt[@]}" cli list | tee "$work/panes"
[[ $(wc -l < "$work/panes") -ge 4 ]] || fail 'The Lua script opened too few panes'
"${gt[@]}" plugin open snippets || fail 'The view does not open'
sleep 1
"${gt[@]}" plugin show snippets | tee "$out/view.txt" || true
grep -q 'git status --short --branch' "$out/view.txt" || fail 'The view does not show its text'
picture view
# macOS asks once whether GladTerm may control another application. Nobody
# answers here. The picture shows the question and the name in it.
"${gt[@]}" open --detach -- /usr/bin/osascript -e 'tell application "TextEdit" to get name' || true
sleep 4
picture permission
keys 'key code 53' || true
# Which application macOS holds responsible for the programs in a terminal.
cat > "$work/responsible.py" <<'PY'
import ctypes, subprocess, sys
for line in subprocess.check_output(["ps", "-axo", "pid=,comm="], text=True).splitlines():
    pid, name = line.split(None, 1)
    if sys.argv[1] in name or "zsh" in name:
        owner = ctypes.CDLL(None).responsibility_get_pid_responsible_for_pid(int(pid))
        print(pid, name.rsplit("/", 1)[-1], "responsible:", owner)
PY
echo 'With the window:'
/usr/bin/python3 "$work/responsible.py" "$app" || true
stop
echo 'After the window closed:'
/usr/bin/python3 "$work/responsible.py" "$app" || true

chat() {
    "${gt[@]}" run sample-acp --acp --cd "$work/home" > "$work/chat.log" 2>&1 &
    chat=$!
    sleep 5
    paste_text '你好'
    sleep 1
    keys 'key code 36'
    sleep 2
    keys 'key code 36' # The hook changed the draft. Send it after a look.
    sleep 3
    picture "$1"
    kill "$chat"
    wait "$chat" || true
    cat "$work/chat.log"
}
chat symbols-chat
# The same at a size where details show.
for id in $("${gt[@]}" list | cut -d' ' -f1); do "${gt[@]}" close "$id"; done
start '{"notification_sound":"off","font_size":28,"chat_size":24}'
wait_for shows '%'
keys 'keystroke "clear; cat ~/symbols.txt"'
keys 'key code 36'
wait_for shows '한국어'
picture symbols-terminal-large
stop
chat symbols-chat-large
