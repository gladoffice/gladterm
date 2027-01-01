#!/bin/bash
# Make the signed metadata of an apt and a dnf repository. Uploads nothing.
# PACKAGES has the DEB and RPM packages of one release for both CPUs, OUTPUT is a
# new folder to publish, and KEY is the fingerprint of the signing key in GnuPG.
# See docs/packaging.md.
set -euo pipefail
umask 022
usage='Usage: scripts/linux_repository.sh PACKAGES OUTPUT KEY'
for tool in apt-ftparchive createrepo_c gpg sqv; do
    command -v "$tool" > /dev/null || { echo "Install $tool first. See docs/packaging.md." >&2; exit 1; }
done
packages=$(realpath "${1:?$usage}")
output=${2:?$usage}
key=${3:?$usage}
host=https://packages.gladterm.com
releases=https://github.com/gladoffice/gladterm/releases/download
mkdir "$output"
output=$(realpath "$output")
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT

cd "$packages"
files=(gladterm-*-linux-{amd64,arm64}.deb gladterm-*-linux-{x86_64,aarch64}.rpm)
version=${files[0]#gladterm-}
version=${version%-linux-*}
for cpu in amd64.deb arm64.deb x86_64.rpm aarch64.rpm; do
    [[ -f gladterm-$version-linux-$cpu ]] || { echo "Missing gladterm-$version-linux-$cpu." >&2; exit 1; }
done
[[ ${#files[@]} == 4 ]] || { echo 'Pass the packages of one release only.' >&2; exit 1; }

sign() { gpg --batch --yes --local-user "$key" --digest-algo SHA512 "$@"; }
gpg --export "$key" > "$output/gladterm.gpg"
gpg --armor --export "$key" > "$output/gladterm.asc"
[[ -s $output/gladterm.gpg ]] || { echo "GnuPG has no key $key." >&2; exit 1; }

# The host sends requests for packages to the release. apt and zypper look for
# packages only below the address of the repository.
for kind in apt rpm; do echo "/$kind/pool/* $releases/:splat 302"; done > "$output/_redirects"
mkdir "$output"/{apt,rpm}
for cpu in amd64 arm64; do
    mkdir -p "$work/$cpu/pool/v$version"
    cp -- "gladterm-$version-linux-$cpu.deb" "$work/$cpu/pool/v$version/"
done
cd "$work"
suite=$output/apt/dists/stable
for cpu in amd64 arm64; do
    mkdir -p "$suite/main/binary-$cpu"
    (cd "$cpu" && apt-ftparchive packages pool) > "$suite/main/binary-$cpu/Packages"
    gzip -9nk "$suite/main/binary-$cpu/Packages"
done
apt-ftparchive -o APT::FTPArchive::Release::Origin=GladTerm \
    -o APT::FTPArchive::Release::Label=GladTerm \
    -o APT::FTPArchive::Release::Suite=stable \
    -o APT::FTPArchive::Release::Codename=stable \
    -o APT::FTPArchive::Release::Architectures='amd64 arm64' \
    -o APT::FTPArchive::Release::Components=main release "$suite" > Release
mv Release "$suite/"
sign --clearsign --output "$suite/InRelease" "$suite/Release"
sign --armor --detach-sign --output "$suite/Release.gpg" "$suite/Release"
# GnuPG 2.4.4 of Ubuntu 24.04 writes about one key in 150 in a form that it reads
# itself, but sqv refuses for good. apt of Debian 13 asks sqv.
sqv --keyring "$output/gladterm.gpg" "$suite/Release.gpg" "$suite/Release" || {
    echo "apt would refuse the key $key. Make another one, as docs/packaging.md says." >&2
    exit 1
}
cat > "$output/gladterm.sources" <<SOURCES
Types: deb
URIs: $host/apt
Suites: stable
Components: main
Signed-By: /etc/apt/keyrings/gladterm.gpg
SOURCES

mkdir rpm
cp -- "$packages/gladterm-$version-linux-"{x86_64,aarch64}.rpm rpm/
createrepo_c --quiet --location-prefix "pool/v$version/" --outputdir "$output/rpm" rpm
sign --armor --detach-sign "$output/rpm/repodata/repomd.xml"
# zypper looks for the key beside the signature.
cp "$output/gladterm.asc" "$output/rpm/repodata/repomd.xml.key"
# The signed metadata has the SHA-256 of each package. The packages themselves stay
# the files of the release, without a signature.
cat > "$output/gladterm.repo" <<REPO
[gladterm]
name=GladTerm
baseurl=$host/rpm
enabled=1
gpgcheck=0
repo_gpgcheck=1
gpgkey=$host/gladterm.asc
REPO
echo "Signed the metadata of GladTerm $version in $output. Nothing was uploaded."
