#!/bin/bash
# Exercise each system package without modifying the host or starting a user service.
set -euo pipefail
out=$(realpath "${1:-target/dist}")
version=${2:?Pass the expected GladTerm version}
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
cd "$out"
deb=gladterm-$version-linux-amd64.deb
rpm=gladterm-$version-linux-x86_64.rpm
tar=gladterm-$version-linux-x86_64.tar.gz
sha256sum -c "$deb.sha256" "$rpm.sha256" "$tar.sha256"
revision=${version/-/\~}
test "$(dpkg-deb -f "$deb" Version)" = "$revision"
test "$(dpkg-deb -f "$deb" Architecture)" = amd64
test "$(rpm --dbpath "$work/rpmdb" -qp --qf '%{VERSION} %{ARCH}' "$rpm")" = "$revision x86_64"
dpkg-deb -x "$deb" "$work/deb"
mkdir "$work/rpm"
rpm2cpio "$rpm" | (cd "$work/rpm" && cpio -id --quiet)
diff -qr "$work/deb/usr" "$work/rpm/usr"
tar -xzf "$tar" -C "$work"
preview=$work/${tar%.tar.gz}
for format in deb rpm; do
    usr=$work/$format/usr
    lib=$usr/libexec/gladterm
    docs=$usr/share/doc/gladterm
    # Extraction makes us the owner. A system install gives ownership to root.
    test "$(stat -c %a "$lib")" = 755
    test "$usr/bin/gladterm" -ef "$lib/gladterm"
    for bin in "$preview"/{target/release/*,native-ui/target/release/gladterm-ui}; do
        test "$(stat -c %a "$lib/${bin##*/}")" = 755
        cmp "$bin" "$lib/${bin##*/}"
    done
    desktop=$usr/share/applications/gladterm.desktop
    desktop-file-validate "$desktop"
    grep -Fxq 'Exec=/usr/bin/gladterm' "$desktop"
    grep -Fxq 'Exec=/usr/bin/gladterm open --ui gpui' "$desktop"
    cmp "$preview/assets/gladterm.svg" "$usr/share/icons/hicolor/scalable/apps/gladterm.svg"
    cmp "$preview/LICENSE" "$docs/copyright"
    cmp "$preview/assets/lucide/LICENSE" "$docs/lucide-license"
    cmp "$preview/licenses/theme-licenses.txt" "$docs/licenses/theme-licenses.txt"
    for notice in "$preview"/{NOTICE.md,THIRD-PARTY-LICENSES.txt,assets/fonts/*-OFL.txt}; do
        cmp "$notice" "$docs/${notice##*/}"
    done
    mkdir -m700 "$work/$format/home"
    env -i PATH=/usr/bin:/bin HOME="$work/$format/home" XDG_RUNTIME_DIR="$work/$format/home" \
        bash -eu -s -- "$usr/bin/gladterm" "$version" <<'SH'
cli=$1
[[ $("$cli" --version) == "GladTerm $2 ("*")" ]]
cd "$HOME"
id=$("$cli" open --detach -- /bin/bash -c 'test -t 0 && echo ready > ready; exec cat')
trap '"$cli" close "$id"; "$cli" stop' EXIT
for _ in {1..100}; do
    [[ -s ready ]] && break
    sleep 0.05
done
grep -qx ready ready
SH
    echo "$format CLI, PTY and desktop entry passed."
done
