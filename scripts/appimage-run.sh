#!/bin/bash
# A detached daemon needs its helpers after the temporary AppImage mount disappears.
set -eu
root=$(dirname "$(realpath "$0")")
cache=${XDG_CACHE_HOME:-"$HOME/.cache"}/gladterm/appimage
dir=$cache/$(cat "$root/build-id")
if [[ ! -d $dir ]]; then
    (
        umask 077
        mkdir -p -- "$cache"
        stage=$(mktemp -d "$cache/.stage.XXXXXXXX")
        trap 'rm -rf -- "$stage"' EXIT
        cp -R "$root/usr/libexec/gladterm/." "$stage/"
        # Publish one complete copy. The subshell cleans up a competing launch.
        mv -nT -- "$stage" "$dir" || [[ -d $dir ]]
    )
fi
# The update notice asks whether Homebrew owns this image.
export GLADTERM_APPIMAGE=${APPIMAGE:-}
unset APPIMAGE APPDIR ARGV0 OWD APPIMAGE_EXTRACT_AND_RUN
exec "$dir/gladterm" "$@"
