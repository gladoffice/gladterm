#!/bin/bash
# Build on an isolated Linux checkout with the Rust toolchain used by CI.
set -euo pipefail
cd "$(dirname "$0")/.."
arch=$(uname -m)
[[ $(uname -s) == Linux && ( $arch == x86_64 || $arch == aarch64 ) ]] || {
    echo 'Build on native x86-64 or ARM64 Linux.' >&2
    exit 1
}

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

target=$arch-unknown-linux-gnu
python3 scripts/build_ghostty.py "$target"
export RUSTFLAGS="${RUSTFLAGS:---remap-path-prefix=$HOME=/builder --remap-path-prefix=$PWD=/source}"
# Tree-sitter also embeds C source locations in assertions.
export CFLAGS="${CFLAGS:-} -ffile-prefix-map=$HOME=/builder -ffile-prefix-map=$PWD=/source"
# Name the folders of the programs, which a setting of the user can change.
cargo build --release --locked --features ghostty --target "$target" --target-dir target
cargo build --manifest-path native-ui/Cargo.toml --release --locked --target "$target" \
    --target-dir native-ui/target
python3 scripts/fetch_7zip.py "native-ui/target/$target/release"
python3 scripts/build_ffmpeg.py "native-ui/target/$target/release"

version=$("target/$target/release/gladterm" --version)
read -r _ version _ <<< "$version"
name=gladterm-$version-linux-$arch
out=$PWD/target/dist
mkdir -p "$out"
work=$(mktemp -d "$out/build.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
stage=$work/$name
mkdir "$stage"
scripts/install.sh --payload > "$work/files"
while IFS= read -r file; do
    source=$file
    if [[ $file == *target/release/* ]]; then source=${file%/release/*}/$target/release/${file##*/}; fi
    mkdir -p "$(dirname "$stage/$file")"
    cp -- "$source" "$stage/$file"
done < "$work/files"
python3 scripts/license_texts.py "$stage/THIRD-PARTY-LICENSES.txt"
cargo run --manifest-path native-ui/Cargo.toml --release --locked \
    --target "$target" --target-dir native-ui/target \
    --example syntax_notices >> "$stage/THIRD-PARTY-LICENSES.txt"

tar --sort=name --owner=0 --group=0 --numeric-owner --mtime=@0 -C "$work" -cf - "$name" \
    | gzip -n > "$work/$name.tar.gz"
python3 scripts/check_archive.py "$work/$name.tar.gz"
cd "$work"
sha256sum "$name.tar.gz" > "$name.tar.gz.sha256"
mv -- "$name.tar.gz" "$name.tar.gz.sha256" "$out/"
echo "Local preview at $out/$name.tar.gz"
