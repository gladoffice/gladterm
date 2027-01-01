#!/bin/bash
# Print the tag of the published version right below another one.
# usage: .github/previous-tag.sh TAG
set -euo pipefail
# On Windows gh ends lines with a carriage return.
published=$(gh release list --repo gladoffice/gladterm --exclude-drafts --limit 1000 \
    --json tagName --jq '.[].tagName' | tr -d '\r')
# sort puts a tilde before the end, as in 1.0.0~beta.1 and 1.0.0.
below=$(printf '%s\n' "$published" "$1" | tr - '~' | sort -uV |
    sed "/^$(tr - '~' <<< "$1")\$/,\$d" | tail -n1 | tr '~' -)
echo "${below:?There is no release before $1}"
