#!/bin/bash
# Install a snap, use the computer from its terminals and update it while a
# session runs. Works only on a hosted runner.
# usage: tests/snap.sh OLD.snap OLD-VERSION NEW.snap NEW-VERSION
set -euo pipefail
[[ ${RUNNER_ENVIRONMENT:-} == github-hosted ]] || { echo 'Run this on a hosted runner.' >&2; exit 1; }
old=$(realpath "$1") old_version=$2 new=$(realpath "$3") new_version=$4
cd "$(dirname "$0")/.."
export PATH=$PATH:/snap/bin

# snapd finds running programs through the session of a user.
sudo loginctl enable-linger "$USER"
XDG_RUNTIME_DIR=/run/user/$(id -u)
export XDG_RUNTIME_DIR DBUS_SESSION_BUS_ADDRESS=unix:path=$XDG_RUNTIME_DIR/bus
for _ in {1..50}; do [[ -S $XDG_RUNTIME_DIR/bus ]] && break; sleep 0.2; done

# A server for SSH on this computer.
install -d -m 700 ~/.ssh
ssh-keygen -q -t ed25519 -N '' -f ~/.ssh/snap-test
cat ~/.ssh/snap-test.pub >> ~/.ssh/authorized_keys
chmod 600 ~/.ssh/authorized_keys
chmod go-w ~
sudo systemctl start ssh

snap version
sudo snap install --dangerous --classic "$old"
snap list gladterm
[[ $(command -v gladterm) == /snap/bin/gladterm ]]
desktop=/var/lib/snapd/desktop/applications/gladterm_gladterm.desktop
cat "$desktop"
desktop-file-validate "$desktop"
icon=$(sed -n 's/^Icon=//p' "$desktop")
[[ -s $icon ]]
bash tests/installed-shell.sh "$old_version"

work=$(mktemp -d)
cat > "$work/session.sh" <<'SH'
cd "$(dirname "$0")"
exec 2> errors
set -eux
test -t 0
env > environment
ls -l /etc/hostname /usr/bin/git > files
git init -q repository
python3 -c 'print("host program")' > program
ssh -i ~/.ssh/snap-test -o StrictHostKeyChecking=accept-new "$USER@localhost" 'echo over SSH' > ssh
sudo -n id -u > sudo
echo $$ > pid
while :; do
    if [ -e ping ]; then mv ping pong; fi
    sleep 0.1
done
SH
wait_for() {
    for _ in {1..200}; do if [[ -s $work/$1 ]]; then return; fi; sleep 0.1; done
    cat "$work/errors"
    echo "The session did not write $1." >&2
    exit 1
}
answers() { rm -f "$work/pong"; echo "$1" > "$work/ping"; wait_for pong; }
session=$(gladterm open --detach -- /bin/bash "$work/session.sh")
wait_for pid
[[ $(cat "$work/program") == 'host program' && $(cat "$work/ssh") == 'over SSH' && $(cat "$work/sudo") == 0 ]]
cat "$work/files"
if grep -E '^(SNAP|LD_)' "$work/environment"; then echo 'The shell knows the snap.' >&2; exit 1; fi
grep -x "HOME=$HOME" "$work/environment"
grep -x "XDG_RUNTIME_DIR=$XDG_RUNTIME_DIR" "$work/environment"
grep '^GLADTERM_CLI=' "$work/environment"
cat "/proc/$(cat "$work/pid")/cgroup"
before=$(gladterm list)
[[ $before == *"pid $(cat "$work/pid") "* ]]
answers before

if sudo snap install --dangerous --classic "$new"; then
    echo '::warning::snapd updated without --ignore-running.'
else
    sudo snap install --dangerous --classic --ignore-running "$new"
fi
snap list gladterm --all
[[ $(gladterm --version) == "GladTerm $new_version ("*")" ]]
[[ $(gladterm list) == "$before" ]]
answers after
# snapd removes the oldest revision after two more updates.
sudo snap remove gladterm --revision=x1 || echo '::warning::snapd keeps the old revision while it runs.'
snap list gladterm --all
[[ $(gladterm list) == "$before" ]]
answers removed
second=$(gladterm open --detach -- /bin/bash -c "echo works > '$work/second'; exec cat")
wait_for second
gladterm close "$second"
gladterm close "$session"
gladterm stop
bash tests/installed-shell.sh "$new_version"
sudo snap remove --purge gladterm
test ! -e "$desktop"
echo "The snap updated from $old_version to $new_version and kept the session."
