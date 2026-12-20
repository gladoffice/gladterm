#!/bin/bash
# Exercise each system package without modifying the host or starting a user service.
set -euo pipefail
root=$(realpath "$(dirname "$0")/..")
out=$(realpath "${1:-target/dist}")
version=${2:?Pass the expected GladTerm version}
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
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
test "$(rpm --dbpath "$work/rpmdb" -qp --qf '%{VERSION} %{ARCH}' "$rpm")" = "$revision $arch"
dpkg-deb -x "$deb" "$work/deb"
mkdir "$work/rpm"
rpm2cpio "$rpm" | (cd "$work/rpm" && cpio -id --quiet)
diff -qr "$work/deb/usr" "$work/rpm/usr"
mkdir "$work/arch" "$work/db"
printf '[options]\nArchitecture = auto\n' > "$work/pacman.conf"
test "$(pacman --config "$work/pacman.conf" --dbpath "$work/db" -Qp "$pacman")" = "gladterm ${version/-/}-1"
bsdtar -xOf "$pacman" .PKGINFO | grep -Fx "arch = $arch"
bsdtar -xf "$pacman" -C "$work/arch"
diff -qr "$work/deb/usr" "$work/arch/usr"
cp "$image" "$work/"
chmod +x "$work/$image"
(cd "$work" && "./$image" --appimage-extract >/dev/null)
desktop-file-validate "$work/squashfs-root/gladterm.desktop"
test -s "$work/squashfs-root/usr/share/doc/gladterm/appimage-runtime.txt"
diff -qr "$work/deb/usr/libexec" "$work/squashfs-root/usr/libexec"
tar -xzf "$tar" -C "$work"
preview=$work/${tar%.tar.gz}
for format in deb rpm arch; do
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
cd "$root"
native-ui/tests/run.sh native-ui/tests/appimage.py "$work/$image" --extract
