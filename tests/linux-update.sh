#!/bin/bash
# Install a test version as root in a container, let its window find a newer
# release on a server here and run exactly the command that its notice shows.
#
# usage: tests/linux-update.sh KIND FILES PICTURES
# FILES has a folder for each version, and the older one is current/.
# With PUBLISHED=1 both are releases, and published_update.py asks GitHub itself.
# Or, as a regular user with two unpacked Linux archives:
# tests/linux-update.sh rollback OLD_DIRECTORY NEW_DIRECTORY
set -euo pipefail
if [[ ${1:-} == rollback ]]; then
    [[ $# == 3 && $EUID != 0 ]] || {
        echo 'Run tests/linux-update.sh rollback OLD_DIRECTORY NEW_DIRECTORY as a regular user.' >&2
        exit 1
    }
    exec xvfb-run -a -s '-screen 0 1280x960x24' python3 -I "$(dirname "$0")/upgrade.py" "$2" "$3"
fi
kind=$1 files=$(realpath "$2") pictures=$(realpath "$3")
[[ -e /.dockerenv && $EUID == 0 ]] || { echo 'Run this as root in a disposable container.' >&2; exit 1; }
old=$(cat "$files/current/version") new=$(cat "$files/next/version") arch=$(uname -m)

case $kind in
    deb|appimage|targz)
        export DEBIAN_FRONTEND=noninteractive
        apt-get update -q
        apt-get install -yq --no-install-recommends sudo python3 curl ca-certificates openssl xvfb \
            xdotool x11-apps imagemagick mesa-vulkan-drivers fonts-dejavu-core jq > /dev/null
        # These two formats leave the libraries to the user.
        if [[ $kind != deb ]]; then
            apt-get install -yq --no-install-recommends libxkbcommon-x11-0 libvulkan1 libfontconfig1 \
                libwayland-client0 libxcb1 file > /dev/null
        fi ;;
    rpm) dnf install -yq sudo python3 xorg-x11-server-Xvfb xdotool ImageMagick mesa-vulkan-drivers \
        dejavu-sans-mono-fonts jq which procps-ng ;;
    zypper) zypper -nq install sudo python3 xorg-x11-server-Xvfb xdotool ImageMagick libvulkan_lvp \
        dejavu-fonts jq which procps util-linux findutils ;;
    arch) pacman -Syu --noconfirm --needed sudo python xorg-server-xvfb xdotool imagemagick vulkan-swrast \
        ttf-dejavu jq > /dev/null ;;
esac
useradd --create-home --shell /bin/bash tester
echo 'tester ALL=(ALL) NOPASSWD: ALL' > /etc/sudoers.d/tester
home=/home/tester
install -d -o tester -g "$(id -g tester)" "$home/downloads" "$home/apps"
install -d -m 700 -o tester -g "$(id -g tester)" /run/tester
# Only what a person would download from the release page.
place() { install -o tester -m 644 "$@" "$home/downloads/"; }
program=gladterm
case $kind in
    deb)
        place "$files"/next/*.deb
        apt-get install -yq "$files"/current/*.deb ;;
    rpm)
        place "$files"/next/*.rpm
        dnf install -yq "$files"/current/*.rpm ;;
    zypper)
        place "$files"/next/*.rpm
        zypper -nq install --allow-unsigned-rpm "$files"/current/*.rpm ;;
    arch)
        place "$files"/next/*.pkg.tar.zst
        pacman -U --noconfirm "$files"/current/*.pkg.tar.zst ;;
    appimage)
        # Containers have no FUSE.
        export APPIMAGE_EXTRACT_AND_RUN=1
        place "$files"/next/*.AppImage
        install -o tester -m 755 "$files"/current/*.AppImage "$home/apps/GladTerm.AppImage"
        program=$home/apps/GladTerm.AppImage ;;
    targz)
        sudo -u tester tar -xzf "$files"/current/*.tar.gz -C "$home/apps"
        sudo -u tester tar -xzf "$files"/next/*.tar.gz -C "$home/apps"
        sudo -u tester HOME="$home" "$home/apps/gladterm-$old-linux-$arch/scripts/install.sh"
        program=$home/.local/bin/gladterm
        # Stand in for gladterm.com and github.com with an authority of our own.
        # docker --add-host sends both names here.
        mkdir /tmp/site
        openssl req -x509 -newkey rsa:2048 -nodes -days 2 -subj /CN=test -keyout /tmp/site/key.pem \
            -out /tmp/site/cert.pem -addext subjectAltName=DNS:gladterm.com,DNS:github.com 2> /dev/null
        cp /tmp/site/cert.pem /usr/local/share/ca-certificates/test.crt
        update-ca-certificates > /dev/null ;;
esac
if [[ ${PUBLISHED:-} ]]; then
    Xvfb :7 -screen 0 1280x960x24 &> /dev/null &
    sleep 2
    chown tester "$pictures"
    cd "$home"
    exec sudo -u tester env HOME="$home" XDG_RUNTIME_DIR=/run/tester DISPLAY=:7 SHELL=/bin/bash \
        LANG=C.UTF-8 XDG_SESSION_TYPE=x11 LP_NUM_THREADS=2 GLADTERM_GPU=1 GLADTERM_DISPOSABLE=1 \
        PIPEWIRE_REMOTE=none PULSE_SERVER=unix:/dev/null ALSA_CONFIG_PATH=/dev/null \
        ${APPIMAGE_EXTRACT_AND_RUN:+APPIMAGE_EXTRACT_AND_RUN=1} \
        python3 -I "$OLDPWD/tests/published_update.py" "$kind" "$files" "$pictures"
fi

cat > /tmp/releases.py <<'PY'
"""Answer as the release list of GitHub, and serve the website installer."""
import json, ssl, sys, threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

folder = Path(sys.argv[1])
version = (folder / "version").read_text().strip()

class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        if self.server.server_port == 8000:
            body = json.dumps({"tag_name": f"v{version}", "body": "- A test release."}).encode()
        elif self.path == "/install.sh":
            body = (folder / "install.sh").read_bytes()
        elif self.path.startswith(f"/gladoffice/gladterm/releases/download/v{version}/"):
            body = (folder / self.path.rsplit("/", 1)[1]).read_bytes()
        else:
            return self.send_error(404)
        self.send_response(200)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

if Path("/tmp/site/key.pem").exists():
    web = ThreadingHTTPServer(("127.0.0.1", 443), Handler)
    context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    context.load_cert_chain("/tmp/site/cert.pem", "/tmp/site/key.pem")
    web.socket = context.wrap_socket(web.socket, server_side=True)
    threading.Thread(target=web.serve_forever, daemon=True).start()
ThreadingHTTPServer(("127.0.0.1", 8000), Handler).serve_forever()
PY
python3 -I /tmp/releases.py "$files/next" &
Xvfb :7 -screen 0 1280x960x24 &> /dev/null &
sleep 2

user() {
    # shellcheck disable=SC2024 # The caller may write the output.
    (cd "$home/downloads" && exec sudo -u tester env HOME="$home" XDG_RUNTIME_DIR=/run/tester DISPLAY=:7 \
        SHELL=/bin/bash LANG=C.UTF-8 XDG_SESSION_TYPE=x11 LP_NUM_THREADS=2 GLADTERM_UPDATE_PORT=8000 \
        PIPEWIRE_REMOTE=none PULSE_SERVER=unix:/dev/null ALSA_CONFIG_PATH=/dev/null \
        GLADTERM_GPU=1 ${APPIMAGE_EXTRACT_AND_RUN:+APPIMAGE_EXTRACT_AND_RUN=1} "$@")
}
check() {
    if [[ $2 != "$3" ]]; then echo "::error::$kind: $1 is \"$2\", expected \"$3\"" >&2; exit 1; fi
    echo "$kind: $1 is \"$2\""
}
start() {
    user "$program" open &> /tmp/window.log &
    for _ in {1..600}; do
        if grep -q '^GPU' /tmp/window.log; then return; fi
        sleep 0.1
    done
    cat /tmp/window.log
    exit 1
}
picture() { import -display :7 -window root "$pictures/$kind-$1.png"; }

if [[ $kind == targz ]]; then
    user python3 -I "$(realpath tests/upgrade.py)" "$home/apps/gladterm-$old-linux-$arch" \
        "$home/apps/gladterm-$new-linux-$arch"
fi

start
sleep 7 # The first automatic check follows after five seconds.
known=$(user "$program" update status --json | jq -r .release.version)
check 'the release found without a question' "$known" "$new"
picture icon
DISPLAY=:7 xdotool mousemove "${ICON_X:-973}" "${ICON_Y:-73}" click 1
sleep 1
picture notice
if cmp -s "$pictures/$kind-icon.png" "$pictures/$kind-notice.png"; then
    echo "::error::$kind: the click opened no notice" >&2
    exit 1
fi
user "$program" update notes --json > /tmp/notes.json
jq . /tmp/notes.json
command=$(jq -r '.command // empty' /tmp/notes.json)
[[ $command ]] || { echo "::error::$kind: no command" >&2; exit 1; }
session=$(user "$program" list | cut -d' ' -f1)

# Answer the question of a package manager as a person would.
echo "Running: $command"
answers() { while sleep 5; do echo y; done; }
if [[ $kind == zypper ]]; then
    # It takes an answer only from a terminal.
    user script -qec "$command" /dev/null < <(answers 2> /dev/null)
else
    user bash -c "$command" < <(answers 2> /dev/null)
fi
if [[ $kind == appimage ]]; then mv "$home/downloads"/*.AppImage "$program"; fi

check 'the installed version' "$(user "$program" --version | cut -d' ' -f2)" "$new"
# The window and the service go on until they restart.
check 'the version of the open window' "$(user "$program" update status --json | jq -r .window.version)" "$old"
check 'the session' "$(user "$program" list | cut -d' ' -f1)" "$session"
pkill -x gladterm-ui
sleep 1
user "$program" close "$session"
user "$program" stop
start
sleep 7
user "$program" update status --json > /tmp/status.json
check 'the version of the new window' "$(jq -r .window.version /tmp/status.json)" "$new"
check 'the version of the new service' "$(jq -r .service.version /tmp/status.json)" "$new"
check 'the newer release' "$(user "$program" update check --json | jq -r .release)" null
picture updated
pkill -x gladterm-ui
echo "$kind: updated from $old to $new with the command of the notice."
