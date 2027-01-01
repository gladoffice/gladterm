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
target=$arch-apple-darwin

# Name the commit in --version. Sources without Git must supply it themselves.
if [[ -e .git ]]; then
    changes=$(git status --porcelain)
    if [[ -n $changes ]]; then
        echo 'Commit or remove local changes before packaging.' >&2
        exit 1
    fi
    GLADTERM_BUILD_COMMIT=$(git rev-parse --short=12 HEAD)
fi
export GLADTERM_BUILD_COMMIT="${GLADTERM_BUILD_COMMIT:?Set it to the source commit}"
# The const-random crate puts random numbers into programs without a seed.
export CONST_RANDOM_SEED=$GLADTERM_BUILD_COMMIT

python3 scripts/build_ghostty.py "$target"
export RUSTFLAGS="${RUSTFLAGS:---remap-path-prefix=$HOME=/builder --remap-path-prefix=$PWD=/source}"
export CFLAGS="${CFLAGS:-} -ffile-prefix-map=$HOME=/builder -ffile-prefix-map=$PWD=/source"
MACOSX_DEPLOYMENT_TARGET=$(plutil -extract LSMinimumSystemVersion raw packaging/macos/Info.plist)
export MACOSX_DEPLOYMENT_TARGET
# The programs come from these folders, also if CARGO_TARGET_DIR names another.
cargo build --release --locked --features ghostty --target "$target" --target-dir target
if [[ $desktop ]]; then
    cargo build --manifest-path native-ui/Cargo.toml --release --locked --target "$target" \
        --target-dir native-ui/target
    python3 scripts/fetch_7zip.py --target "$target" "native-ui/target/$target/release"
    python3 scripts/build_ffmpeg.py --target "$target" "native-ui/target/$target/release"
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
app=$work/GladTerm.app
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
        LICENSE|NOTICE.md|SECURITY.md|licenses/*|assets/fonts/*) cp "$file" "$res/licenses/" ;;
    esac
done < "$work/files"
python3 scripts/license_texts.py --target "$target" "$res/licenses/THIRD-PARTY-LICENSES.txt"
if [[ $desktop ]]; then
    # With a named target, Cargo reuses the build of the desktop for this CPU.
    host=$(rustc -vV | sed -n 's/^host: //p')
    cargo run --manifest-path native-ui/Cargo.toml --release --locked --target "$host" \
        --example syntax_notices >> "$res/licenses/THIRD-PARTY-LICENSES.txt"
fi

icon=$work/GladTerm.iconset
mkdir "$icon"
osascript -l JavaScript packaging/macos/icon.js assets/gladterm.svg "$icon"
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
    # Every program must start on the oldest macOS that Info.plist allows.
    minimum=$(vtool -show-build "$file" | awk '$1 == "minos" { print $2 }')
    # 7-Zip allows an older one than ours.
    if [[ ${file##*/} == 7zz && ${minimum%%.*} -lt ${MACOSX_DEPLOYMENT_TARGET%%.*} ]]; then continue; fi
    if [[ $minimum != "$MACOSX_DEPLOYMENT_TARGET" ]]; then
        echo "Check the minimum macOS version of $file." >&2
        exit 1
    fi
done
if grep -rlF -e "$HOME/" -e "$PWD/" "$app"; then
    echo 'Remove local build paths from these files.' >&2
    exit 1
fi

scripts/macos-image.sh "$app" "$out/$name.dmg"
echo "Local preview at $out/$name.dmg"
