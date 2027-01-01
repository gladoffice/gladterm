#!/bin/bash
# Package the same binaries and shell integration as the tested user installer.
set -euo pipefail
umask 022
scripts=$(dirname "$(realpath "$0")")
archive=$(realpath "${1:?Pass a GladTerm Linux preview tar.gz}")
out=$(dirname "$archive")
# Each package is made from it. A checksum of another file does not count.
[[ $(< "$archive.sha256") == "$(cd "$out" && sha256sum "${archive##*/}")" ]] || {
    echo "$archive.sha256 is not the checksum of this archive." >&2
    exit 1
}
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
cd "$work"
tar -xzf "$archive"
src=$work/$(basename "$archive" .tar.gz)
version=$("$src/target/release/gladterm" --version)
read -r _ version _ <<< "$version"
arch=$(uname -m)
debarch=$(dpkg --print-architecture)
[[ $src == "$work/gladterm-$version-linux-$arch" ]]
pkg=debian/gladterm
lib=$pkg/usr/libexec/gladterm
docs=$pkg/usr/share/doc/gladterm
HOME="$work/home" XDG_DATA_HOME="$work/home/.local/share" "$src/scripts/install.sh"
mkdir -p "$pkg"/{DEBIAN,usr/{bin,libexec,share/applications,share/icons/hicolor/scalable/apps}} "$docs"
# The user installer stages a private directory. Use a fresh system path
# because dpkg preserves the mode of an existing directory on upgrade.
mv home/.local/lib/gladterm "$lib"
chmod 755 "$lib"
ln -s ../libexec/gladterm/gladterm "$pkg/usr/bin/gladterm"
sed -i 's|^Exec=".*"|Exec=/usr/bin/gladterm|' "$lib/gladterm.desktop"
mv "$lib/gladterm.desktop" "$pkg/usr/share/applications/"
install -m644 "$lib/gladterm.svg" "$pkg/usr/share/icons/hicolor/scalable/apps/"
cp -R "$src"/{SECURITY.md,docs,licenses} "$docs/"
mv "$lib/LICENSE" "$docs/copyright"
mv "$lib"/{NOTICE.md,THIRD-PARTY-LICENSES.txt,lucide-license,SymbolsNerdFont-LICENSE.txt,*-OFL.txt} "$docs/"
# The package manager keeps its own record.
rm "$lib"/{{theme-licenses,7-Zip,FFmpeg}.txt,installed.sha256}
cat > debian/control <<CONTROL
Source: gladterm
Section: utils
Priority: optional
Maintainer: Tom Chen & GladTerm contributors <packages@gladterm.com>

Package: gladterm
Architecture: $debarch
CONTROL
mapfile -t binaries < <(find "$lib" -maxdepth 1 -type f -executable)
deps=$(dpkg-shlibdeps -O "${binaries[@]}")
# A tilde keeps the prerelease below the corresponding stable package.
revision=${version/-/\~}
cat > "$pkg/DEBIAN/control" <<CONTROL
Package: gladterm
Version: $revision
Architecture: $debarch
Section: utils
Priority: optional
Maintainer: Tom Chen & GladTerm contributors <packages@gladterm.com>
Homepage: https://github.com/gladoffice/gladterm
Installed-Size: $(du -sk "$pkg/usr" | cut -f1)
Depends: ${deps#shlibs:Depends=}, libvulkan1, libfontconfig1, libwayland-client0
Recommends: libglib2.0-bin, fonts-dejavu-core
Description: GPU-accelerated terminal with persistent sessions
 Arrange terminals, files and Git changes side by side and reconnect
 to running shells after closing the desktop.
CONTROL
deb=gladterm-$version-linux-$debarch.deb
dpkg-deb --build --root-owner-group -Zxz -z4 "$pkg" "$out/$deb"

# FFmpeg has the second and third license. 7-Zip has the second and those after
# the third. SPDX knows no name for the last.
licenses=(Apache-2.0 LGPL-2.1-or-later IJG BSD-3-Clause BSD-2-Clause LicenseRef-UnRAR)
license=$(printf ' AND %s' "${licenses[@]}")

# Preserve the tested Rust executables byte for byte in every package.
cat > gladterm.spec <<SPEC
%global __os_install_post %{nil}
%global _build_id_links none
Name: gladterm
Version: $revision
Release: 1
Summary: GPU-accelerated terminal with persistent sessions
License: ${license# AND }
URL: https://github.com/gladoffice/gladterm
Packager: Tom Chen & GladTerm contributors <packages@gladterm.com>
Requires: libvulkan.so.1()(64bit), libfontconfig.so.1()(64bit), libwayland-client.so.0()(64bit)

%description
Arrange terminals, files and Git changes side by side and reconnect
to running shells after closing the desktop.

%install
mkdir -p "%{buildroot}"
cp -a "%{_topdir}/$pkg/usr" "%{buildroot}/"

%files
/usr/bin/gladterm
/usr/libexec/gladterm
/usr/share/applications/gladterm.desktop
/usr/share/icons/hicolor/scalable/apps/gladterm.svg
/usr/share/doc/gladterm
SPEC
# The package header is public, including RPM's default build machine hostname.
rpmbuild -bb --dbpath "$work/rpmdb" --define "_topdir $work" --define '_buildhost builder' \
    --define '_binary_payload w6.xzdio' gladterm.spec
rpm=gladterm-$version-linux-$arch.rpm
mv RPMS/"$arch"/*.rpm "$out/$rpm"
# Arch sorts 1.0.0alpha before 1.0.0 and reserves the dash for pkgrel.
pkgver=${version/-/}
cat > PKGBUILD <<PKG
pkgname=gladterm
pkgver=$pkgver
pkgrel=1
pkgdesc='GPU-accelerated terminal with persistent sessions'
url='https://gladterm.com'
arch=('$arch')
license=(${licenses[*]})
depends=(bash glibc gcc-libs libxcb libxkbcommon libxkbcommon-x11 fontconfig vulkan-icd-loader wayland)
options=(!strip !debug)
package() {
    cp -a "$work/$pkg/usr" "\$pkgdir/"
}
PKG
CARCH="$arch" PKGEXT=.pkg.tar.zst PACKAGER='Tom Chen & GladTerm contributors <packages@gladterm.com>' \
    makepkg --nodeps --nosign --noconfirm
pacman=gladterm-$pkgver-1-$arch.pkg.tar.zst
mv "$pacman" "$out/"
image=gladterm-$version-linux-$arch.AppImage
"$scripts/package-appimage.sh" "$pkg/usr" "$out/$image"
cd "$out"
for file in "$deb" "$rpm" "$pacman" "$image"; do sha256sum "$file" > "$file.sha256"; done
