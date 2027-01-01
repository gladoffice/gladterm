#!/bin/bash
# Wrap the same /usr tree as the native packages with the pinned Type 2 runtime.
set -euo pipefail
here=$(dirname "$(realpath "$0")")
usr=$1
image=$2
arch=$(uname -m)
case $arch in
    x86_64) digest=2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d ;;
    aarch64) digest=00cbdfcf917cc6c0ff6d3347d59e0ca1f7f45a6df1a428a0d6d8a78664d87444 ;;
    *) exit 1 ;;
esac
curl -fsSL --retry 3 --retry-all-errors "https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-$arch" -o runtime
echo "$digest  runtime" | sha256sum -c -
mkdir AppDir
cp -a "$usr" AppDir/
install -m644 "$here/../licenses/appimage-runtime.txt" AppDir/usr/share/doc/gladterm/
"$here/appimage_sources.sh" AppDir/usr/share/doc/gladterm/runtime-sources
install -m755 "$here/appimage-run.sh" AppDir/AppRun
sed 's|^Exec=/usr/bin/gladterm|Exec=gladterm|' "$usr/share/applications/gladterm.desktop" > AppDir/gladterm.desktop
ln -s usr/libexec/gladterm/gladterm.svg AppDir/gladterm.svg
ln -s gladterm.svg AppDir/.DirIcon
(cd "$usr/libexec/gladterm" && find . -type f -print0 | sort -z | xargs -0 sha256sum) | sha256sum | cut -d' ' -f1 > AppDir/build-id
mksquashfs AppDir payload -noappend -all-root -comp zstd -no-progress
cat runtime payload > "$image"
chmod +x "$image"
