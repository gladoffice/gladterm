#!/bin/bash
# Build on an isolated Linux checkout with the Rust toolchain used by CI.
set -euo pipefail
cd "$(dirname "$0")/.."
[[ $(uname -sm) == 'Linux x86_64' ]] || { echo 'Build on x86-64 Linux.' >&2; exit 1; }

export RUSTFLAGS="${RUSTFLAGS:---remap-path-prefix=$HOME=/builder --remap-path-prefix=$PWD=/source}"
# Tree-sitter also embeds C source locations in assertions.
export CFLAGS="${CFLAGS:-} -ffile-prefix-map=$HOME=/builder -ffile-prefix-map=$PWD=/source"
cargo build --release --locked
cargo build --manifest-path native-ui/Cargo.toml --release --locked --features distribution

version=$(target/release/gladterm --version)
name=gladterm-${version#GladTerm }-linux-x86_64
out=$PWD/target/dist
mkdir -p "$out"
work=$(mktemp -d "$out/build.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
stage=$work/$name
mkdir "$stage"
scripts/install.sh --payload > "$work/files"
printf '%s\n' scripts/install.sh LICENSE NOTICE.md SECURITY.md docs/linux-release.md \
    docs/rust-dependencies.md docs/alpha-notes.md docs/remote.md docs/daily.md CREDITS.md \
    assets/files/MATERIAL-LICENSE assets/lucide/LICENSE >> "$work/files"
while IFS= read -r file; do
    cp --parents -- "$file" "$stage/"
done < "$work/files"
python3 scripts/license_texts.py "$stage/THIRD-PARTY-LICENSES.txt"
cargo run --manifest-path native-ui/Cargo.toml --release --locked --features distribution \
    --example syntax_notices >> "$stage/THIRD-PARTY-LICENSES.txt"

# Check the actual files for builder paths, including Rust panic locations.
if LC_ALL=C grep -raFl -e "$HOME/" -e "$PWD/" "$stage"; then
    echo 'Found a local build path. Check path remapping before sharing.' >&2
    exit 1
fi
tar --sort=name --owner=0 --group=0 --numeric-owner --mtime=@0 -C "$work" -cf - "$name" \
    | gzip -n > "$work/$name.tar.gz"
cd "$work"
sha256sum "$name.tar.gz" > "$name.tar.gz.sha256"
mv -- "$name.tar.gz" "$name.tar.gz.sha256" "$out/"
echo "Local preview at $out/$name.tar.gz"
