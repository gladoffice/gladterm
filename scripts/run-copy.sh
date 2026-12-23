#!/bin/bash
# Start GladTerm from an AppImage, a snap or a Flatpak. All three can lose their
# files while a detached daemon still needs its helpers, so run a private copy.
set -eu
root=$(dirname "$(realpath "$0")")
source=$root/usr/libexec/gladterm
run=()
# Leave the group of processes that a store ends or waits for. A scope keeps the
# terminal and the environment. Without a systemd user manager start directly.
# shellcheck disable=SC2016 # The inner shell expands these, on the host.
scope='if [ -S "${XDG_RUNTIME_DIR:-}/systemd/private" ] && command -v systemd-run >/dev/null; then
    exec systemd-run --user --scope --collect --quiet -- "$@"
fi
exec "$@"'
if [[ $root == /app ]]; then
    # The helper that starts host programs can survive a logout and then names
    # the old display. The user manager knows the current one.
    # shellcheck disable=SC2016
    scope='desktop=$(systemctl --user show-environment 2>/dev/null |
    grep -E "^(DISPLAY|WAYLAND_DISPLAY|XAUTHORITY|SSH_AUTH_SOCK)=[A-Za-z0-9/:._@-]+$" || true)
if [ -n "$desktop" ]; then export $desktop; fi
'$scope
    # This folder has the same path on the host. The sandbox only starts the
    # host program. It never runs a shell, the daemon or the window itself.
    source=$root/libexec/gladterm
    copies=$XDG_DATA_HOME/programs
    run=(flatpak-spawn --host)
    for name in XDG_ACTIVATION_TOKEN DESKTOP_STARTUP_ID; do
        if [[ -n ${!name:-} ]]; then run+=("--env=$name=${!name}"); fi
    done
    run+=(sh -c "$scope" sh)
elif [[ -f $root/meta/snap.yaml ]]; then
    copies=${XDG_CACHE_HOME:-"$HOME/.cache"}/gladterm/snap
    # Shells and programs must not take themselves for a part of the snap.
    for name in "${!SNAP@}"; do unset "$name"; done
    # Older versions of snapd also change this for classic snaps.
    if [[ ${XDG_RUNTIME_DIR:-} == */snap.gladterm ]]; then
        export XDG_RUNTIME_DIR=${XDG_RUNTIME_DIR%/*}
    fi
    run=(sh -c "$scope" sh)
else
    copies=${XDG_CACHE_HOME:-"$HOME/.cache"}/gladterm/appimage
    unset APPIMAGE APPDIR ARGV0 OWD APPIMAGE_EXTRACT_AND_RUN
fi
dir=$copies/$(cat "$root/build-id")
if [[ ! -d $dir ]]; then
    (
        umask 077
        mkdir -p -- "$copies"
        stage=$(mktemp -d "$copies/.stage.XXXXXXXX")
        trap 'rm -rf -- "$stage"' EXIT
        cp -R "$source/." "$stage/"
        # Publish one complete copy. The subshell cleans up a competing launch.
        mv -nT -- "$stage" "$dir" || [[ -d $dir ]]
    )
fi
exec "${run[@]}" "$dir/gladterm" "$@"
