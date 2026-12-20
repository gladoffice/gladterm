#!/bin/sh
# https://gladterm.com/install.sh is built with the same release pins as the Nix flake.
# The shell must parse the whole block before it can change an installation.
{
    set -eu
    fail() { printf '%s\n' "GladTerm: $*" >&2; exit 1; }

    case "$#:${1-}" in
        0:|1:--uninstall) ;;
        *) fail 'Usage: sh install.sh [--uninstall]' ;;
    esac
    version='@version@'
    arch=$(uname -m)
    case "$(uname -s)/$arch" in
        Linux/x86_64) digest='@x86_64@' ;;
        Linux/aarch64) digest='@aarch64@' ;;
        *) fail 'Choose a supported Linux system (x64 or ARM64). See https://gladterm.com/#download' ;;
    esac
    for tool in curl sha256sum tar gzip bash mktemp install; do
        command -v "$tool" >/dev/null || fail "Install $tool and run this command again."
    done
    work=$(mktemp -d "${TMPDIR:-/tmp}/gladterm.XXXXXXXX")
    trap 'rm -rf -- "$work"' EXIT
    trap 'exit 1' HUP INT TERM
    bundle="gladterm-$version-linux-$arch"
    url="https://github.com/gladoffice/gladterm/releases/download/v$version/$bundle.tar.gz"
    printf 'Downloading GladTerm v%s for Linux %s...\n' "$version" "$arch"
    curl -q -fsSL --proto '=https' --retry 2 -o "$work/archive.tar.gz" "$url" ||
        fail 'Download failed. Retry or choose a package at https://gladterm.com/#download'
    actual=$(sha256sum < "$work/archive.tar.gz")
    [ "${actual%% *}" = "$digest" ] ||
        fail 'The archive failed SHA-256 verification. Check the release at https://github.com/gladoffice/gladterm/releases'
    tar -xzf "$work/archive.tar.gz" -C "$work"
    bash "$work/$bundle/scripts/install.sh" "$@"
    if [ "$#" -eq 0 ]; then
        printf 'Open GladTerm from your apps menu or run %s/.local/bin/gladterm\n' "$HOME"
    fi
}
