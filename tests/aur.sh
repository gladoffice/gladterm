#!/bin/bash
# Build, install and remove the AUR package as root in an Arch container.
# usage: tests/aur.sh FOLDER VERSION
set -euo pipefail
[[ -e /.dockerenv && $EUID == 0 ]] || { echo 'Run this as root in a disposable container.' >&2; exit 1; }
version=$2
pacman -Syu --noconfirm --needed base-devel namcap xorg-server-xvfb xorg-xauth xdotool vulkan-swrast \
    ttf-dejavu > /dev/null
useradd --create-home tester
echo 'tester ALL=(ALL) NOPASSWD: ALL' > /etc/sudoers.d/tester
cp -R "$1" /home/tester/aur
chown -R tester: /home/tester/aur
install -d -m 700 -o tester /run/tester
user() { (cd /home/tester/aur && sudo -u tester env HOME=/home/tester XDG_RUNTIME_DIR=/run/tester "$@"); }
user makepkg --printsrcinfo | diff - "$1/.SRCINFO"
user makepkg --syncdeps --install --noconfirm
pacman -Qi gladterm-bin
user namcap PKGBUILD
user bash -c 'namcap *.pkg.tar.zst'
user bash -c 'bsdtar -tf *.pkg.tar.zst' | grep '^usr/share/licenses/gladterm-bin/'
if ldd /usr/libexec/gladterm/* 2> /dev/null | grep 'not found'; then exit 1; fi
user bash /work/tests/installed-shell.sh "$version"
pacman -R --noconfirm gladterm-bin
test ! -e /usr/libexec/gladterm
echo "The AUR package of GladTerm $version runs and leaves no files."
