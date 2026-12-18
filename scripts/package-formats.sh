#!/bin/bash
# Package the same binaries and shell integration as the tested user installer.
set -euo pipefail
umask 022
archive=$(realpath "${1:?Pass a GladTerm Linux x86-64 preview tar.gz}")
out=$(dirname "$archive")
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
cd "$work"
tar -xzf "$archive"
src=$work/$(basename "$archive" .tar.gz)
read -r _ version _ < <("$src/target/release/gladterm" --version)
[[ $src == "$work/gladterm-$version-linux-x86_64" && $(dpkg --print-architecture) == amd64 ]]
pkg=debian/gladterm
lib=$pkg/usr/lib/gladterm
docs=$pkg/usr/share/doc/gladterm
HOME="$work/home" XDG_DATA_HOME="$work/home/.local/share" "$src/scripts/install.sh"
mkdir -p "$pkg"/{DEBIAN,usr/{bin,lib,share/applications,share/icons/hicolor/scalable/apps}} "$docs"
mv home/.local/lib/gladterm "$lib"
ln -s ../lib/gladterm/gladterm "$pkg/usr/bin/gladterm"
sed -i 's|^Exec=.* open$|Exec=/usr/bin/gladterm open|; s|^Exec=.*"$|Exec=/usr/bin/gladterm|' "$lib/gladterm.desktop"
mv "$lib/gladterm.desktop" "$pkg/usr/share/applications/"
install -m644 "$lib/gladterm.svg" "$pkg/usr/share/icons/hicolor/scalable/apps/"
cp -R "$src"/{CREDITS.md,NOTICE.md,SECURITY.md,THIRD-PARTY-LICENSES.txt,docs,licenses} "$docs/"
cp "$src/LICENSE" "$docs/copyright"
cp "$src"/assets/fonts/*-OFL.txt "$docs/"
cp "$src/assets/lucide/LICENSE" "$docs/lucide-license"
cat > debian/control <<'CONTROL'
Source: gladterm
Section: utils
Priority: optional
Maintainer: GladTerm contributors <gladoffice@users.noreply.github.com>

Package: gladterm
Architecture: amd64
CONTROL
mapfile -t binaries < <(find "$lib" -maxdepth 1 -type f -executable)
deps=$(dpkg-shlibdeps -O "${binaries[@]}")
# A tilde keeps the prerelease below the corresponding stable package.
revision=${version/-/\~}
cat > "$pkg/DEBIAN/control" <<CONTROL
Package: gladterm
Version: $revision
Architecture: amd64
Section: utils
Priority: optional
Maintainer: GladTerm contributors <gladoffice@users.noreply.github.com>
Homepage: https://github.com/gladoffice/gladterm
Installed-Size: $(du -sk "$pkg/usr" | cut -f1)
Depends: ${deps#shlibs:Depends=}, libvulkan1, libfontconfig1, libwayland-client0
Recommends: libglib2.0-bin, fonts-dejavu-core
Description: GPU-accelerated terminal with persistent sessions
 Arrange terminals, files and Git changes side by side and reconnect
 to running shells after closing the desktop.
CONTROL
deb=gladterm-$version-linux-amd64.deb
dpkg-deb --build --root-owner-group -Zxz -z4 "$pkg" "$out/$deb"

# Preserve the tested Rust executables byte for byte in both packages.
cat > gladterm.spec <<SPEC
%global __os_install_post %{nil}
%global _build_id_links none
Name: gladterm
Version: $revision
Release: 1
Summary: GPU-accelerated terminal with persistent sessions
License: Apache-2.0
URL: https://github.com/gladoffice/gladterm
Requires: libvulkan.so.1()(64bit), libfontconfig.so.1()(64bit), libwayland-client.so.0()(64bit)

%description
Arrange terminals, files and Git changes side by side and reconnect
to running shells after closing the desktop.

%install
mkdir -p "%{buildroot}"
cp -a "%{_topdir}/$pkg/usr" "%{buildroot}/"

%files
/usr/bin/gladterm
/usr/lib/gladterm
/usr/share/applications/gladterm.desktop
/usr/share/icons/hicolor/scalable/apps/gladterm.svg
/usr/share/doc/gladterm
SPEC
rpmbuild -bb --dbpath "$work/rpmdb" --define "_topdir $work" --define '_binary_payload w6.xzdio' gladterm.spec
rpm=gladterm-$version-linux-x86_64.rpm
mv RPMS/x86_64/*.rpm "$out/$rpm"
cd "$out"
for file in "$deb" "$rpm"; do sha256sum "$file" > "$file.sha256"; done
