#!/bin/bash
# Assemble GladTerm.app and a DMG for one CPU. Either CPU can build for both.
# The Bash 3.2 of macOS runs this script.
set -euo pipefail
cd "$(dirname "$0")/.."
usage='Usage: scripts/package-macos.sh [--without-desktop] [x86_64|aarch64]'
desktop=1
if [[ ${1:-} == --without-desktop ]]; then
    # Test the daemon, helpers and bundle before the desktop builds on macOS.
    desktop=
    shift
fi
[[ $(uname -s) == Darwin ]] || { echo 'Build on macOS.' >&2; exit 1; }
arch=${1:-$(uname -m)}
arch=${arch/arm64/aarch64}
[[ $# -le 1 && ( $arch == x86_64 || $arch == aarch64 ) ]] || { echo "$usage" >&2; exit 1; }
command -v rsvg-convert > /dev/null || { echo 'Install librsvg, for example with Homebrew.' >&2; exit 1; }
target=$arch-apple-darwin

# Name the commit in --version. Sources without Git must supply it themselves.
if [[ -e .git ]]; then
    if [[ -n $(git status --porcelain) ]]; then
        echo 'Commit or remove local changes before packaging.' >&2
        exit 1
    fi
    GLADTERM_BUILD_COMMIT=$(git rev-parse --short=12 HEAD)
fi
export GLADTERM_BUILD_COMMIT="${GLADTERM_BUILD_COMMIT:?Set it to the source commit}"

export RUSTFLAGS="${RUSTFLAGS:---remap-path-prefix=$HOME=/builder --remap-path-prefix=$PWD=/source}"
export CFLAGS="${CFLAGS:-} -ffile-prefix-map=$HOME=/builder -ffile-prefix-map=$PWD=/source"
MACOSX_DEPLOYMENT_TARGET=$(plutil -extract LSMinimumSystemVersion raw packaging/macos/Info.plist)
export MACOSX_DEPLOYMENT_TARGET
cargo build --release --locked --target "$target"
if [[ $desktop ]]; then
    cargo build --manifest-path native-ui/Cargo.toml --release --locked --target "$target"
else
    # The notices still cover the desktop.
    cargo fetch --manifest-path native-ui/Cargo.toml --locked --target "$target"
fi

read -r version build < <(python3 -c '
import tomllib
package = tomllib.load(open("Cargo.toml", "rb"))["package"]
print(package["version"], package["metadata"]["gladterm"]["build-number"])')
name=gladterm-$version-macos-$arch
[[ $desktop ]] || name=$name-without-desktop
out=$PWD/target/dist
mkdir -p "$out"
work=$(mktemp -d "$out/build.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
app=$work/GladTerm/GladTerm.app
bin=$app/Contents/MacOS
res=$app/Contents/Resources
mkdir -p "$bin" "$res/licenses"

# The Linux payload is the one list of programs, shell files and notices.
scripts/install.sh --payload > "$work/files"
while IFS= read -r file; do
    case $file in
        target/release/*) cp "target/$target/release/${file##*/}" "$bin/" ;;
        native-ui/target/release/*)
            if [[ $desktop ]]; then
                cp "native-ui/target/$target/release/${file##*/}" "$bin/"
            fi ;;
        shell/*)
            mkdir -p "$res/$(dirname "${file#shell/}")"
            cp "$file" "$res/${file#shell/}" ;;
        assets/lucide/LICENSE) cp "$file" "$res/licenses/lucide-license" ;;
        LICENSE|NOTICE.md|licenses/*|assets/fonts/*) cp "$file" "$res/licenses/" ;;
    esac
done < "$work/files"
python3 scripts/license_texts.py --target "$target" "$res/licenses/THIRD-PARTY-LICENSES.txt"
if [[ $desktop ]]; then
    cargo run --manifest-path native-ui/Cargo.toml --release --locked \
        --example syntax_notices >> "$res/licenses/THIRD-PARTY-LICENSES.txt"
fi

# macOS keeps a margin around icons. Fill the open middle of the logo.
icon=$work/GladTerm.iconset
mkdir "$icon"
sed 's|</title>|&<rect x="1" y="1" width="14" height="14" fill="#0C1320"/>|' \
    assets/gladterm.svg > "$work/icon.svg"
for size in 16 32 128 256 512; do
    for scale in 1 2; do
        px=$((size * scale))
        inner=$((px * 13 / 16))
        margin=$(((px - inner) / 2))
        suffix=
        if ((scale == 2)); then suffix=@2x; fi
        rsvg-convert -w "$inner" -h "$inner" --page-width "$px" --page-height "$px" \
            --left "$margin" --top "$margin" \
            -o "$icon/icon_${size}x$size$suffix.png" "$work/icon.svg"
    done
done
iconutil -c icns -o "$res/GladTerm.icns" "$icon"

plist=$app/Contents/Info.plist
cp packaging/macos/Info.plist "$plist"
plutil -insert CFBundleShortVersionString -string "${version%%-*}" "$plist"
plutil -insert CFBundleVersion -string "$build" "$plist"
plutil -lint -s "$plist"

for file in "$bin"/*; do
    if [[ $(lipo -archs "$file") != "${arch/aarch64/arm64}" ]]; then
        echo "Check the CPU architecture of $file." >&2
        exit 1
    fi
done
if grep -rlF -e "$HOME/" -e "$PWD/" "$app"; then
    echo 'Remove local build paths from these files.' >&2
    exit 1
fi

# Without an Apple Developer identity, sign ad hoc. Apple silicon requires it.
sign() {
    if [[ -n ${GLADTERM_SIGN_IDENTITY:-} ]]; then
        codesign --force --options runtime --timestamp \
            --entitlements packaging/macos/entitlements.plist --sign "$GLADTERM_SIGN_IDENTITY" "$1"
    else
        codesign --force --sign - "$1"
    fi
}
for file in "$bin"/*; do
    if [[ ${file##*/} != gladterm ]]; then sign "$file"; fi
done
sign "$app" # Signs the main executable and seals the resources.
codesign --verify --deep --strict "$app"

ln -s /Applications "$work/GladTerm/Applications"
hdiutil create -quiet -volname GladTerm -srcfolder "$work/GladTerm" -fs HFS+ -format UDZO \
    "$work/$name.dmg"
if [[ -n ${GLADTERM_NOTARY_PROFILE:-} ]]; then
    xcrun notarytool submit "$work/$name.dmg" --keychain-profile "$GLADTERM_NOTARY_PROFILE" --wait
    xcrun stapler staple "$work/$name.dmg"
fi
cd "$work"
shasum -a 256 "$name.dmg" > "$name.dmg.sha256"
mv -- "$name.dmg" "$name.dmg.sha256" "$out/"
echo "Local preview at $out/$name.dmg"
