#!/bin/bash
# Print the AppStream metadata for a version and the name of its desktop entry and icon.
set -euo pipefail
root=$(dirname "$(realpath "$0")")/..
version=$1
name=$2
type=stable
if [[ $version == *-* ]]; then type=development; fi
# Name the day of the source, or today outside a checkout.
date=$(git -C "$root" log -1 --format=%cs 2>/dev/null || date -u +%F)
sed -e "s|@VERSION@|$version|g; s|@DATE@|$date|; s|@TYPE@|$type|" \
    -e "s|@DESKTOP@|$name.desktop|; s|@ICON@|$name|; /^<!-- scripts/d" \
    "$root/packaging/com.gladterm.GladTerm.metainfo.xml"
