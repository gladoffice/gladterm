#!/bin/bash
# Check that the release workflow built these files for a tag, under these names.
# usage: .github/attested.sh TAG FILE...
set -euo pipefail
tag=$1
shift
repo=gladoffice/gladterm
for file; do
    sum=$(sha256sum < "$file")
    # The provenance names the package of each checksum, so that none can have the
    # name of another. On Windows gh ends lines with a carriage return.
    gh attestation verify "$file" --repo "$repo" \
        --signer-workflow "$repo/.github/workflows/preview.yml" \
        --source-ref "refs/tags/$tag" --deny-self-hosted-runners \
        --format json --jq '.[].verificationResult.statement.subject[] | "\(.digest.sha256)  \(.name)"' |
        tr -d '\r' | grep -Fx "${sum%% *}  ${file##*/}" >&2 || {
        echo "The release workflow did not build $file for $tag." >&2
        exit 1
    }
done
