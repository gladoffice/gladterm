#!/bin/bash
# Name a set of programs by their contents, so each build gets its own private copy.
set -euo pipefail
cd "$1"
find . -type f -print0 | sort -z | xargs -0 sha256sum | sha256sum | cut -d' ' -f1
