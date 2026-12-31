#!/bin/bash
# Exercise each system package without modifying the host or starting a user service.
set -euo pipefail
root=$(realpath "$(dirname "$0")/..")
out=$(realpath "${1:-target/dist}")
version=${2:?Pass the expected GladTerm version}
previous=${3:+"$(realpath "$3")"}
# Only package transactions need root in their private installation trees. Hosted
# Ubuntu runners can restrict user namespaces. Never elevate the desktop or shell.
if [[ $EUID == 0 ]]; then
    echo "Run the package checks as a regular user." >&2
    exit 1
fi
as_root=(unshare --map-root-user)
if [[ ${RUNNER_ENVIRONMENT:-} == github-hosted ]]; then as_root=(sudo -n); fi
work=$(mktemp -d)
trap '"${as_root[@]}" rm -rf -- "$work"' EXIT
cd "$out"
arch=$(uname -m)
debarch=$(dpkg --print-architecture)
deb=gladterm-$version-linux-$debarch.deb
pacman=gladterm-${version/-/}-1-$arch.pkg.tar.zst
image=gladterm-$version-linux-$arch.AppImage
rpm=gladterm-$version-linux-$arch.rpm
tar=gladterm-$version-linux-$arch.tar.gz
sha256sum -c "$deb.sha256" "$rpm.sha256" "$tar.sha256" "$pacman.sha256" "$image.sha256"
revision=${version/-/\~}
test "$(dpkg-deb -f "$deb" Version)" = "$revision"
test "$(dpkg-deb -f "$deb" Architecture)" = "$debarch"
test "$(rpm --dbpath "$work/rpmdb" -qp --qf '%{VERSION} %{ARCH} %{BUILDHOST}' "$rpm")" = "$revision $arch builder"
dpkg-deb -x "$deb" "$work/reference"
bsdtar -xOf "$pacman" .PKGINFO | grep -Fx "arch = $arch"
cp "$image" "$work/"
chmod +x "$work/$image"
(cd "$work" && "./$image" --appimage-extract >/dev/null)
desktop-file-validate "$work/squashfs-root/gladterm.desktop"
grep -Fxq 'Exec=gladterm %F' "$work/squashfs-root/gladterm.desktop"
grep -Fxq 'MimeType=text/plain;' "$work/squashfs-root/gladterm.desktop"
test -s "$work/squashfs-root/usr/share/doc/gladterm/appimage-runtime.txt"
sources=$work/squashfs-root/usr/share/doc/gladterm/runtime-sources
tar -tf "$sources/type2-runtime-20251108.tar.gz" type2-runtime-20251108/src/runtime/runtime.c
tar -tf "$sources/fuse-3.15.0.tar.xz" fuse-3.15.0/lib/fuse.c
tar -tf "$sources/squashfuse-0.5.2.tar.gz" squashfuse-0.5.2/ll.c
diff -qr "$work/reference/usr/libexec" "$work/squashfs-root/usr/libexec"
tar -xzf "$tar" -C "$work"
preview=$work/${tar%.tar.gz}

# Keep the old daemon in the foreground so a failed transaction cannot strand it.
live_upgrade() (
    cd "$home"
    cli=(env -i HOME="$home" XDG_RUNTIME_DIR="$home" PATH=/usr/bin:/bin SHELL=/bin/bash
         "$usr/bin/gladterm")
    "${cli[@]}" serve &
    daemon=$!
    trap 'kill "$daemon" 2>/dev/null || true' EXIT
    for _ in {1..100}; do
        [[ -S gladterm-$EUID/control ]] && break
        sleep 0.05
    done
    test -S "gladterm-$EUID/control"
    # shellcheck disable=SC2016 # Record the child shell's PID and private HOME inside its PTY.
    id=$("${cli[@]}" open --detach -- /bin/bash -c 'test -t 0 && echo "$$" > "$HOME/pty"; exec cat')
    for _ in {1..100}; do
        [[ -s pty ]] && break
        sleep 0.05
    done
    original="$id pid $(cat pty) running detached"
    test "$("${cli[@]}" list)" = "$original"
    "${install[@]}" "$out/$pkg"
    test "$("${cli[@]}" list)" = "$original"
    "${cli[@]}" close "$id"
    "${cli[@]}" stop
    wait "$daemon"
    trap - EXIT
    echo "$format upgrade kept the original PTY running."
)

# The host supplies the libraries for all three installations. Check real Debian
# dependencies against a private copy of installed package records. RPM and Arch
# have empty package databases on Ubuntu, so check their runtime by launching.
for format in deb rpm arch; do
    base=$work/$format
    usr=$base/usr
    case $format in
        deb)
            pkg=$deb
            suffix=$debarch.deb
            db=$base/var/lib/dpkg
            mkdir -p "$db/info"
            cp /var/lib/dpkg/status "$db/"
            cp /var/lib/dpkg/info/*.list "$db/info/"
            manager=("${as_root[@]}" dpkg --root="$base" --log="$base/dpkg.log")
            install=("${manager[@]}" --install)
            remove=("${manager[@]}" --purge gladterm)
            query=(dpkg-query --admindir="$db" -W gladterm)
            expected=$'gladterm\t'$revision
            ;;
        rpm)
            pkg=$rpm
            suffix=$arch.rpm
            mkdir "$base"
            manager=("${as_root[@]}" rpm --root "$base" --dbpath /var/lib/rpm)
            # A test build can still have the version of the release.
            install=("${manager[@]}" -U --replacepkgs --nodeps)
            remove=("${manager[@]}" -e gladterm)
            query=("${manager[@]}" -q --qf '%{VERSION}' gladterm)
            expected=$revision
            ;;
        arch)
            pkg=$pacman
            suffix=$arch.pkg.tar.zst
            mkdir -p "$base"/var/{lib/pacman,log,cache/pacman/pkg}
            printf '[options]\nArchitecture = auto\nLocalFileSigLevel = Optional\n' > "$base/pacman.conf"
            manager=("${as_root[@]}" pacman --config "$base/pacman.conf" --root "$base"
                     --dbpath "$base/var/lib/pacman" --logfile "$base/var/log/pacman.log"
                     --cachedir "$base/var/cache/pacman/pkg" --noconfirm)
            install=("${manager[@]}" -Udd)
            remove=("${manager[@]}" -R gladterm)
            query=("${manager[@]}" -Q gladterm)
            expected="gladterm ${version/-/}-1"
            ;;
    esac
    home=$base/home/test
    mkdir -p "$home"/{.config/gladterm,.local/state/gladterm}
    chmod 700 "$home"
    echo keep > "$home/.config/gladterm/example.lua"
    echo saved > "$home/.local/state/gladterm/example.txt"
    if [[ -n $previous ]]; then
        "${install[@]}" "$previous"/gladterm-*-"$suffix"
        live_upgrade
    else
        "${install[@]}" "$out/$pkg"
    fi
    test "$("${query[@]}")" = "$expected"
    diff -qr "$work/reference/usr" "$usr"
    lib=$usr/libexec/gladterm
    docs=$usr/share/doc/gladterm
    test "$(stat -c %a "$lib")" = 755
    test ! -e "$lib/installed.sha256"
    test "$usr/bin/gladterm" -ef "$lib/gladterm"
    for bin in "$preview"/{target/release/*,native-ui/target/release/*}; do
        test "$(stat -c %a "$lib/${bin##*/}")" = 755
        cmp "$bin" "$lib/${bin##*/}"
    done
    "$lib/7zz" i > /dev/null
    "$lib/ffmpeg" -version > /dev/null
    desktop=$usr/share/applications/gladterm.desktop
    desktop-file-validate "$desktop"
    grep -Fxq 'Exec=/usr/bin/gladterm %F' "$desktop"
    grep -Fxq 'MimeType=text/plain;' "$desktop"
    grep -Fxq 'Exec=/usr/bin/gladterm open --ui gpui' "$desktop"
    cmp "$preview/packaging/linux/gladterm.svg" "$usr/share/icons/hicolor/scalable/apps/gladterm.svg"
    cmp "$preview/LICENSE" "$docs/copyright"
    cmp "$preview/assets/lucide/LICENSE" "$docs/lucide-license"
    diff -r "$preview/licenses" "$docs/licenses"
    for notice in "$preview"/{NOTICE.md,THIRD-PARTY-LICENSES.txt,assets/fonts/*-OFL.txt}; do
        cmp "$notice" "$docs/${notice##*/}"
    done
    env -i PATH="$PATH" HOME="$home" XDG_RUNTIME_DIR="$home" SHELL=/bin/bash LANG=C.UTF-8 \
        XDG_SESSION_TYPE=x11 LP_NUM_THREADS=2 GLADTERM_UPDATE_PORT=0 \
        PIPEWIRE_REMOTE=none PULSE_SERVER=unix:/dev/null ALSA_CONFIG_PATH=/dev/null \
        xvfb-run -a -s '-screen 0 1280x960x24' \
        bash -eu -s -- "$usr/bin/gladterm" "$version" <<'SH'
cd "$HOME"
cli=$1
[[ $("$cli" --version) == "GladTerm $2 ("*")" ]]
"$cli" open >session &
window=$!
trap 'kill "$window" 2>/dev/null || true; "$cli" close "$(head -n1 session)"; "$cli" stop' EXIT
wid=$(timeout 45 xdotool search --sync --onlyvisible --pid "$window" | head -n1)
xdotool windowfocus "$wid"
xdotool type --delay 25 'echo $((113*7))'
xdotool key Return
for _ in {1..100}; do
    if "$cli" cli --window "$window" get-text 2>/dev/null | grep -Fxq 791; then exit 0; fi
    sleep 0.1
done
echo 'The installed terminal did not display the Bash result.' >&2
exit 1
SH
    "${remove[@]}"
    if "${query[@]}" >/dev/null 2>&1; then
        echo "Package still registered after $format removal." >&2
        exit 1
    fi
    test ! -L "$usr/bin/gladterm"
    test ! -d "$lib"
    test ! -e "$desktop"
    test ! -e "$usr/share/icons/hicolor/scalable/apps/gladterm.svg"
    test ! -d "$docs"
    grep -qx keep "$home/.config/gladterm/example.lua"
    grep -qx saved "$home/.local/state/gladterm/example.txt"
    echo "$format installation, desktop, PTY, removal and retained data passed."
done
cd "$root"
options=(--extract)
if [[ -n $previous ]]; then options+=(--previous "$previous"/gladterm-*-"$arch".AppImage); fi
native-ui/tests/run.sh native-ui/tests/appimage.py "$work/$image" "${options[@]}"
