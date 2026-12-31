#!/bin/bash
# Download packages of an earlier release, check where they come from and print
# its tag. "latest" is the latest release. "previous" is the published version
# right below that of the checkout, also when an old run is repeated.
# usage: .github/previous-release.sh latest|previous FOLDER PATTERN...
set -euo pipefail
kind=$1 folder=$2
shift 2
repo=gladoffice/gladterm
# On Windows gh ends lines with a carriage return.
if [[ $kind == previous ]]; then
    version=$(sed -n 's/^version = "\(.*\)"\r*$/\1/p' "$(dirname "$0")/../Cargo.toml" | head -n1)
    published=$(gh release list --repo "$repo" --exclude-drafts --limit 1000 \
        --json tagName --jq '.[].tagName' | tr -d '\r')
    # sort puts a tilde before the end, as in 1.0.0~beta.1 and 1.0.0.
    tag=$(printf '%s\n' "$published" "v$version" | tr - '~' | sort -uV |
        grep -B1 -Fx "v${version/-/\~}" | head -n1 | tr '~' -)
else
    tag=$(gh release view --repo "$repo" --json tagName --jq .tagName | tr -d '\r')
fi
mkdir -p "$folder"
gh release download "$tag" --repo "$repo" --dir "$folder" "${@/#/--pattern=}"
for file in "$folder"/*; do
    if [[ $file == *.sha256 ]]; then continue; fi
    gh attestation verify "$file" --repo "$repo" \
        --signer-workflow "$repo/.github/workflows/preview.yml" \
        --source-ref "refs/tags/$tag" --deny-self-hosted-runners >&2
done
echo "$tag"
