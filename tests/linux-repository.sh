#!/bin/bash
# Install and update GladTerm from an apt and a dnf repository in containers, with
# a key that exists only here. The packages come from their public releases.
# usage: tests/linux-repository.sh OLD-VERSION NEW-VERSION
set -euo pipefail
[[ ${RUNNER_ENVIRONMENT:-} == github-hosted ]] || { echo 'Run this on a hosted runner.' >&2; exit 1; }
old=$1 new=$2
cd "$(dirname "$0")/.."
work=$(mktemp -d)
# One new key in about 150 is unusable. scripts/linux_repository.sh explains and
# refuses it, and like its user this takes another.
for try in 1 2 3 4; do
    export GNUPGHOME=$work/gnupg-$try
    mkdir -m 700 "$GNUPGHOME"
    gpg --batch --passphrase '' --quick-generate-key 'GladTerm test' ed25519 cert never
    key=$(gpg --list-keys --with-colons | awk -F: '$1 == "fpr" { print $10; exit }')
    gpg --batch --passphrase '' --quick-add-key "$key" ed25519 sign never
    gpg --export "$key" > "$work/key.gpg"
    gpg --batch --yes --detach-sign --output "$work/key.sig" "$work/key.gpg"
    if sqv --keyring "$work/key.gpg" "$work/key.sig" "$work/key.gpg"; then break; fi
done
# Sign without the certifying key, as docs/packaging.md says.
gpg --batch --armor --export-secret-subkeys "$key" > "$work/signing.asc"
gpg --batch --yes --delete-secret-keys "$key"
gpg --batch --import "$work/signing.asc"
gpg --list-secret-keys

offer() {
    mkdir "$work/$1"
    gh release download "v$1" --repo gladoffice/gladterm --dir "$work/$1" \
        --pattern '*-linux-*.deb' --pattern '*-linux-*.rpm'
    scripts/linux_repository.sh "$work/$1" "$work/next" "$key"
    sed -i 's|https://packages.gladterm.com|http://localhost:8080|' "$work"/next/gladterm.{sources,repo}
    if [[ -e $work/www ]]; then mv "$work/www" "$work/www-old"; fi
    mv "$work/next" "$work/www"
}
offer "$old"
find "$work/www" -type f -exec ls -l {} +
gpg --verify "$work/www/apt/dists/stable/InRelease"
gpg --verify "$work/www/rpm/repodata/repomd.xml.asc" "$work/www/rpm/repodata/repomd.xml"

# Send the packages where Cloudflare Pages would.
cat > "$work/server.py" <<'PY'
import sys
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

folder = Path(sys.argv[1])

class Handler(SimpleHTTPRequestHandler):
    def __init__(self, *args):
        super().__init__(*args, directory=folder)

    def do_GET(self):
        for rule in (folder / "_redirects").read_text().splitlines():
            source, target, code = rule.split()
            source = source.removesuffix("*")
            if self.path.startswith(source):
                self.send_response(int(code))
                self.send_header("Location", target.replace(":splat", self.path.removeprefix(source)))
                self.end_headers()
                return
        super().do_GET()

ThreadingHTTPServer(("127.0.0.1", 8080), Handler).serve_forever()
PY
python3 "$work/server.py" "$work/www" &> "$work/server.log" &
server=$!
images=(ubuntu:24.04 debian:13 fedora:latest opensuse/tumbleweed:latest)
trap 'kill "$server"; tail -n 30 "$work/server.log"' EXIT
name() { tr -c 'a-z0-9\n' - <<< "$1"; }
inside() { docker exec -e DEBIAN_FRONTEND=noninteractive "$(name "$image")" bash -euc "$1"; }
installed() {
    [[ $(inside 'gladterm --version') == "GladTerm $1 ("* ]] || { echo "$image does not have $1." >&2; exit 1; }
    echo "::notice::$image has GladTerm $1 from the repository on $(uname -m)."
}

for image in "${images[@]}"; do
    docker run -d --network host --name "$(name "$image")" "$image" sleep infinity
    case $image in
        ubuntu*|debian*) inside '
            apt-get update -q
            apt-get install -yq --no-install-recommends ca-certificates curl > /dev/null
            curl -fsS --create-dirs -o /etc/apt/keyrings/gladterm.gpg http://localhost:8080/gladterm.gpg
            curl -fsS -o /etc/apt/sources.list.d/gladterm.sources http://localhost:8080/gladterm.sources
            apt-get update
            apt-get install -yq gladterm' ;;
        fedora*) inside '
            curl -fsS -o /etc/yum.repos.d/gladterm.repo http://localhost:8080/gladterm.repo
            dnf install -y gladterm' ;;
        opensuse*) inside '
            curl -fsS -o /etc/zypp/repos.d/gladterm.repo http://localhost:8080/gladterm.repo
            zypper -n --gpg-auto-import-keys refresh
            zypper -n install gladterm' ;;
    esac
    installed "$old"
done

offer "$new"
for image in "${images[@]}"; do
    case $image in
        ubuntu*|debian*) inside 'apt-get update && apt-get install -yq --only-upgrade gladterm' ;;
        fedora*) inside 'dnf upgrade -y --refresh gladterm' ;;
        opensuse*) inside 'zypper -n refresh && zypper -n update gladterm' ;;
    esac
    installed "$new"
done

# Changed metadata must not get past the signature.
sed -i 's/^Label:.*/Label: Changed/' "$work/www/apt/dists/stable/"{InRelease,Release}
sed -i 's|<revision>.*</revision>|<revision>4070908800</revision>|' "$work/www/rpm/repodata/repomd.xml"
for image in "${images[@]}"; do
    case $image in
        ubuntu*|debian*) refresh='rm -rf /var/lib/apt/lists/*; apt-get update -o APT::Update::Error-Mode=any \
            -o Dir::Etc::sourcelist=/etc/apt/sources.list.d/gladterm.sources -o Dir::Etc::sourceparts=-' ;;
        fedora*) refresh='dnf clean all; dnf makecache --repo gladterm --setopt=gladterm.skip_if_unavailable=0' ;;
        opensuse*) refresh='zypper clean --all; zypper -n refresh --force gladterm' ;;
    esac
    if output=$(inside "$refresh" 2>&1) || ! grep -i signature <<< "$output"; then
        printf '%s\n' "$output" "$image did not refuse changed metadata for its signature." >&2
        exit 1
    fi
    echo "::notice::$image refused changed metadata."
done
