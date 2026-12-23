#!/bin/bash
# Put the Cask of a published release into a Homebrew tap. The release workflow
# runs this after publishing. Other programs share the tap, so this changes
# only Casks/gladterm.rb. Extra arguments go to homebrew_cask.py.
set -euo pipefail
usage='Usage: scripts/update-tap.sh VERSION REPOSITORY [--dist DIR]'
version=${1:?$usage}
repository=${2:?$usage}
shift 2
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
git clone -q --depth 1 "$repository" "$work/tap"
mkdir -p "$work/tap/Casks"
scripts/homebrew_cask.py "$version" "$@" > "$work/tap/Casks/gladterm.rb"
cd "$work/tap"
git add Casks/gladterm.rb
if git diff --cached --quiet; then
    echo "The tap already offers GladTerm $version."
    exit 0
fi
git -c user.name='github-actions[bot]' \
    -c user.email='41898282+github-actions[bot]@users.noreply.github.com' \
    commit -qm "Update GladTerm to $version"
git push -q origin HEAD:main
echo "The tap now offers GladTerm $version."
