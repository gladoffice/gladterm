#!/bin/bash
# Wrap the programs of a GladTerm DEB as a Flatpak bundle and a classic snap.
# Neither format builds anything: they carry the same tested executables.
set -euo pipefail
umask 022
scripts=$(dirname "$(realpath "$0")")
deb=$(realpath "${1:?Pass a GladTerm DEB}")
out=$(realpath "${2:-"$(dirname "$deb")"}")
kinds=${3:-flatpak snap}
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
cd "$work"
dpkg-deb -x "$deb" deb
usr=$work/deb/usr
lib=$usr/libexec/gladterm
read -r _ version _ < <("$lib/gladterm" --version)
arch=$(uname -m)
name=gladterm-$version-linux-$arch
build_id=$("$scripts/build-id.sh" "$lib")

# The window calls itself gladterm. Without this line the dock shows a second icon.
desktop() {
    sed "s|^Exec=/usr/bin/gladterm|Exec=gladterm|; s|^Icon=.*|Icon=$1|; /^Terminal=/a StartupWMClass=gladterm" \
        "$usr/share/applications/gladterm.desktop"
}

flatpak_bundle() {
    local id=com.gladterm.GladTerm app=$work/flatpak
    local files=$app/files
    mkdir -p "$files"/{bin,libexec,share/{applications,metainfo,icons/hicolor/scalable/apps}} "$app/var"
    # flatpak build-init writes the same file but wants the SDK, which nothing
    # here uses. Only the launcher runs in the runtime.
    cat > "$app/metadata" <<METADATA
[Application]
name=$id
runtime=org.freedesktop.Platform/$arch/25.08
sdk=org.freedesktop.Sdk/$arch/25.08
METADATA
    cp -R "$lib" "$files/libexec/"
    cp -R "$usr/share/doc" "$files/share/"
    install -m755 "$scripts/run-copy.sh" "$files/run-copy.sh"
    ln -s ../run-copy.sh "$files/bin/gladterm"
    echo "$build_id" > "$files/build-id"
    desktop "$id" > "$files/share/applications/$id.desktop"
    cp "$usr/share/icons/hicolor/scalable/apps/gladterm.svg" "$files/share/icons/hicolor/scalable/apps/$id.svg"
    "$scripts/metainfo.sh" "$version" "$id" > "$files/share/metainfo/$id.metainfo.xml"
    # Software centers read this summary and icon out of the bundle.
    appstreamcli compose --print-report=full --prefix=/ --origin="$id" --components="$id" --result-root="$files" \
        --data-dir="$files/share/app-info/xmls" --icons-dir="$files/share/app-info/icons/flatpak" "$files"
    # Starting host programs is the one permission that matters: it allows
    # everything that the user can do. Reading the host file system only lets a
    # launch from a terminal keep its working directory.
    flatpak build-finish "$app" --command=gladterm \
        --talk-name=org.freedesktop.Flatpak --filesystem=host:ro
    flatpak build-export "$work/repo" "$app" stable
    flatpak build-bundle --runtime-repo=https://dl.flathub.org/repo/flathub.flatpakrepo \
        "$work/repo" "$out/$name.flatpak" "$id" stable
}

snap_package() {
    local snap=$work/snap
    mkdir -p "$snap"/{meta/gui,usr/libexec,usr/share}
    cp -R "$lib" "$snap/usr/libexec/"
    cp -R "$usr/share/doc" "$snap/usr/share/"
    install -m755 "$scripts/run-copy.sh" "$snap/run-copy.sh"
    echo "$build_id" > "$snap/build-id"
    # shellcheck disable=SC2016 # snapd expands this variable.
    desktop '${SNAP}/meta/gui/icon.svg' > "$snap/meta/gui/gladterm.desktop"
    cp "$usr/share/icons/hicolor/scalable/apps/gladterm.svg" "$snap/meta/gui/icon.svg"
    cat > "$snap/meta/snap.yaml" <<SNAP
name: gladterm
title: GladTerm
version: $version
summary: Terminal with sessions that outlive the window
description: |
  Arrange terminals, files and Git changes side by side and reconnect
  to running shells after closing the desktop.
license: Apache-2.0
links:
  website: [https://gladterm.com]
  source-code: [https://github.com/gladoffice/gladterm]
  issues: [https://github.com/gladoffice/gladterm/issues]
architectures: [$(dpkg --print-architecture)]
base: core24
confinement: classic
grade: $([[ $version == *-* ]] && echo devel || echo stable)
apps:
  gladterm:
    command: run-copy.sh
SNAP
    snap pack "$snap" --filename="$name.snap" "$out"
}

files=()
for kind in $kinds; do
    case $kind in
        flatpak) flatpak_bundle ;;
        snap) snap_package ;;
        *) echo "Unknown format $kind" >&2; exit 1 ;;
    esac
    files+=("$name.$kind")
done
cd "$out"
for file in "${files[@]}"; do sha256sum "$file" > "$file.sha256"; done
