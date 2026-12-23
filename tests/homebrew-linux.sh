#!/bin/bash
# Try one cask for macOS and Linux with the published AppImages.
set -uo pipefail
step() { echo; echo "=== $*"; }
out=$RUNNER_TEMP/pictures; mkdir -p "$out"
brew=/home/linuxbrew/.linuxbrew/bin/brew
if [[ ! -x $brew ]]; then
    step 'Homebrew is not installed. Install it.'
    NONINTERACTIVE=1 bash -c "$(curl -fsSL https://raw.githubusercontent.com/Homebrew/install/HEAD/install.sh)" | tail -3
fi
eval "$("$brew" shellenv)"
export HOMEBREW_NO_ENV_HINTS=1
brew update > /dev/null; brew --version
tap=$RUNNER_TEMP/homebrew-tap
git init -q -b main "$tap"; mkdir "$tap/Casks"
cask() {
    v=$1
    for a in x86_64 aarch64; do
        gh release download "v$v" -R gladoffice/gladterm -p "*-$a.AppImage" -D "$RUNNER_TEMP/$v" --clobber
    done
    x=$(sha256sum "$RUNNER_TEMP/$v"/*x86_64.AppImage | cut -d' ' -f1)
    r=$(sha256sum "$RUNNER_TEMP/$v"/*aarch64.AppImage | cut -d' ' -f1)
    cat > "$tap/Casks/gladterm.rb" <<RB
cask "gladterm" do
  arch arm: "aarch64", intel: "x86_64"
  os macos: "macos", linux: "linux"

  version "$v"

  on_macos do
    sha256 arm:   "$x",
           intel: "$x"

    url "https://github.com/gladoffice/gladterm/releases/download/v#{version}/gladterm-#{version}-macos-#{arch}.dmg"

    app "GladTerm.app"
    binary "#{appdir}/GladTerm.app/Contents/MacOS/gladterm"

    zap trash: "~/.config/gladterm"
  end
  on_linux do
    sha256 arm64_linux:  "$r",
           x86_64_linux: "$x"

    url "https://github.com/gladoffice/gladterm/releases/download/v#{version}/gladterm-#{version}-linux-#{arch}.AppImage"

    app_image "gladterm-#{version}-linux-#{arch}.AppImage", target: "GladTerm.AppImage"
    binary "#{appimagedir}/GladTerm.AppImage", target: "gladterm"

    zap trash: "~/.config/gladterm"
  end

  name "GladTerm"
  desc "Terminal with persistent sessions, files, an editor and agent chats"
  homepage "https://gladterm.com/"

  livecheck do
    url :url
    regex(/^v?(\\d+(?:\\.\\d+)+(?:-[\\w.]+)?)\$/i)
    strategy :github_latest
  end
end
RB
    git -C "$tap" add .; git -C "$tap" -c user.name=t -c user.email=t@example.com commit -qm "$v"
}
old=1.0.0-alpha.0.dev.7 new=1.0.0-alpha.0.dev.8
cask "$old"
brew tap gladterm-test/tap "$tap"
brew trust --cask gladterm-test/tap/gladterm
step Style; brew style --cask gladterm-test/tap/gladterm
step Audit; brew audit --cask --strict gladterm-test/tap/gladterm
step Install; time brew install --cask gladterm-test/tap/gladterm; echo "exit $?"
step 'Files'
find ~/Applications ~/.local/share/applications ~/.local/share/icons "$(brew --prefix)/Caskroom/gladterm" -ls 2>/dev/null
cat ~/.local/share/applications/*.desktop; desktop-file-validate ~/.local/share/applications/*.desktop
command -v gladterm; ls -l "$(command -v gladterm)"
step 'FUSE'
ls -l /dev/fuse; command -v fusermount fusermount3; dpkg -l | grep -i fuse
gladterm --version; echo "exit $?"
step 'Without FUSE, in a container'
image=$(ls ~/Applications/*.AppImage)
docker run --rm -v "$image:/g.AppImage:ro" ubuntu:24.04 /g.AppImage --version; echo "exit $?"
step 'First and later starts of a command'
time gladterm --version; time gladterm --version
time "$HOME"/.cache/gladterm/appimage/*/gladterm --version
step 'Session over an upgrade'
export XDG_RUNTIME_DIR=$RUNNER_TEMP/run; mkdir -m 700 "$XDG_RUNTIME_DIR"
Xvfb :9 -screen 0 1280x960x24 & sleep 2; export DISPLAY=:9 XDG_SESSION_TYPE=x11 GLADTERM_GPU=1
gladterm open > "$RUNNER_TEMP/w.log" 2>&1 & sleep 12; cat "$RUNNER_TEMP/w.log"
gladterm list; import -window root "$out/before.png"
cask "$new"
time (brew update && brew upgrade --cask gladterm); echo "exit $?"
gladterm --version; gladterm list; gladterm update status; import -window root "$out/after.png"
find ~/Applications ~/.local/share/applications "$(brew --prefix)/Caskroom/gladterm" ~/.cache/gladterm/appimage -maxdepth 2 -ls
pkill -x gladterm-ui; sleep 1
for id in $(gladterm list | cut -d' ' -f1); do gladterm close "$id"; done; gladterm stop
step 'Another installation in the same account'
gh release download "v$new" -R gladoffice/gladterm -p "*-linux-$(uname -m).tar.gz" -D "$RUNNER_TEMP"
brew uninstall --cask gladterm; tar -xzf "$RUNNER_TEMP"/gladterm-*.tar.gz -C "$RUNNER_TEMP"; "$RUNNER_TEMP/gladterm-$new-linux-$(uname -m)/scripts/install.sh"
brew install --cask gladterm-test/tap/gladterm; echo "exit $?"
"$RUNNER_TEMP/gladterm-$new-linux-$(uname -m)/scripts/install.sh" --uninstall
step Uninstall
brew install --cask gladterm-test/tap/gladterm; brew uninstall --cask gladterm; echo "exit $?"
find ~/Applications ~/.local/share/applications "$(brew --prefix)/Caskroom" ~/.cache/gladterm -maxdepth 3 -ls
command -v gladterm || echo 'The command is gone.'
exit 0
