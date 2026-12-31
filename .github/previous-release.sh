#!/bin/bash
# Download packages of an earlier release, check where they come from and print
# its tag. A run for a tag takes the published version right below that one, also
# when it is repeated. Any other run takes the latest release.
# usage: .github/previous-release.sh FOLDER PATTERN...
set -euo pipefail
folder=$1
shift
repo=gladoffice/gladterm
# On Windows gh ends lines with a carriage return.
if [[ ${GITHUB_REF_TYPE:-} == tag ]]; then
    version=${GITHUB_REF_NAME#v}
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
