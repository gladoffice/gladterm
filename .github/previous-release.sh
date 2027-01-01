#!/bin/bash
# Download packages of an earlier release, check where they come from and print
# its tag. A run for a tag takes the published version right below that one, also
# when it is repeated. Any other run takes the latest release.
# usage: .github/previous-release.sh FOLDER PATTERN...
set -euo pipefail
folder=$1
shift
repo=gladoffice/gladterm
if [[ ${GITHUB_REF_TYPE:-} == tag ]]; then
    tag=$("$(dirname "$0")/previous-tag.sh" "$GITHUB_REF_NAME")
else
    # On Windows gh ends lines with a carriage return.
    tag=$(gh release view --repo "$repo" --json tagName --jq .tagName | tr -d '\r')
fi
mkdir -p "$folder"
gh release download "$tag" --repo "$repo" --dir "$folder" "${@/#/--pattern=}"
for file in "$folder"/*; do
    if [[ $file == *.sha256 ]]; then continue; fi
    "$(dirname "$0")/attested.sh" "$tag" "$file"
done
echo "$tag"
