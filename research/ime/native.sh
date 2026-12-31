#!/bin/bash
set -eu
cd "$(dirname "$0")/../.."
options=()
if [[ ${1:-} == --on-the-spot ]]; then
    options+=("$1")
    shift
fi
icd=/usr/share/vulkan/icd.d/lvp_icd
if [[ ! -f $icd.json ]]; then
    icd="$icd.$(uname -m)"
fi
PATH="$PWD/target/x11/usr/bin:$PATH" research/ime/isolated.sh "${options[@]}" env GLADTERM_NATIVE_TEST=1 \
    GLADTERM_ENGINE="${GLADTERM_ENGINE:-libghostty}" \
    LP_NUM_THREADS=3 VK_DRIVER_FILES="${VK_DRIVER_FILES:-$icd.json}" \
    /usr/bin/python3 -m research.ime.native "$@"
