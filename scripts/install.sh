#!/bin/bash
# Install already-built Linux binaries for this user. Never modify a running service.
set -euo pipefail
cd "$(dirname "$0")/.."

die() { printf '%s\n' "$*" >&2; exit 1; }
bins=(gladterm gladtermd gladterm-adapter gladterm-acp gladterm-codex gladterm-claude)
# scripts/fetch_7zip.py and scripts/build_ffmpeg.py put the last two there.
desktop_bins=(gladterm-ui 7zz ffmpeg)
other_licenses=(theme-licenses.txt 7-Zip.txt FFmpeg.txt)
shell_files=(gladterm-chat.sh gladterm-bashrc gladterm-zsh/.zshenv)
font_licenses=(CascadiaCode-OFL.txt Geist-OFL.txt IBMPlexSans-OFL.txt Inter-OFL.txt JetBrainsMono-OFL.txt JuliaMono-OFL.txt NotoColorEmoji-OFL.txt SourceHanSans-OFL.txt SymbolsNerdFont-LICENSE.txt)
gtk_files=(ui/{app.py,grid.py,style.css,wire.py})
notices=(LICENSE NOTICE.md)
# Archives combine dependency, artwork and syntax notices into a single file.
checkout_notices=(assets/harness/{DEVICON,FREEHAND,LOBE}-LICENSE assets/files/{CATPPUCCIN,MATERIAL,SETI,SYMBOLS}-LICENSE
                  licenses/{OpenCode-MIT,libghostty-vt,Ghostty-MIT}.txt
                  vendor/zed-xim/LICENSE-zed-xim vendor/gpui_platform_linux/LICENSE-APACHE)
archive_notices=(THIRD-PARTY-LICENSES.txt)
if [[ $# == 1 && $1 == --payload ]]; then
    printf 'target/release/%s\n' "${bins[@]}"
    printf '%s\n' "${notices[@]}" assets/lucide/LICENSE
    printf 'licenses/%s\n' "${other_licenses[@]}"
    printf 'assets/fonts/%s\n' "${font_licenses[@]}"
    printf 'shell/%s\n' "${shell_files[@]}"
    printf 'native-ui/target/release/%s\n' "${desktop_bins[@]}"
    printf '%s\n' packaging/linux/gladterm.svg "${gtk_files[@]}"
    printf '%s\n' scripts/install.sh SECURITY.md docs/linux-release.md \
        docs/rust-dependencies.md docs/alpha-notes.md docs/remote.md
    exit 0
fi
if [[ -f Cargo.toml ]]; then
    notices+=("${checkout_notices[@]}")
else
    notices+=("${archive_notices[@]}")
fi
profile=gladterm
title=GladTerm
if [[ ${1:-} == --daily ]]; then
    profile=gladterm-daily
    title='GladTerm Daily'
    shift
fi
[[ $# == 0 || ( $# == 1 && $1 == --uninstall ) ]] || die 'Usage: scripts/install.sh [--daily] [--uninstall]'
data=${XDG_DATA_HOME:-"$HOME/.local/share"}
[[ $HOME == /* && $data == /* && $HOME != *$'\n'* ]] || die 'Use absolute HOME and XDG_DATA_HOME paths.'
dir=$HOME/.local/lib/$profile
cli=$HOME/.local/bin/$profile
desktop=$data/applications/$profile.desktop
icon=$data/icons/hicolor/scalable/apps/$profile.svg
files=("${bins[@]}" "${desktop_bins[@]}" gladterm.desktop gladterm.svg "${notices[@]##*/}" lucide-license
       "${other_licenses[@]}" "${font_licenses[@]}" "${shell_files[@]}" "${gtk_files[@]}")

# A checkout and an archive can replace each other. Take the notices of the other
# kind only if all of them are there. A single one belongs to the user.
if [[ -f Cargo.toml ]]; then others=("${archive_notices[@]}"); else others=("${checkout_notices[@]##*/}"); fi
for file in "${others[@]}"; do
    if [[ ! -f $dir/$file ]]; then others=(); break; fi
done
files+=("${others[@]}")

check_link() {
    if [[ -e $1 || -L $1 ]]; then
        [[ $(readlink -- "$1") == "$dir/$2" ]] || die "Move the existing $1 out of the way first."
    fi
}
# Desktops look up the programs for a file type in this cache of the folder.
index_types() {
    if command -v update-desktop-database > /dev/null; then
        update-desktop-database -q "${desktop%/*}" || true
    fi
}
check_link "$cli" gladterm
check_link "$desktop" gladterm.desktop
check_link "$icon" gladterm.svg
if [[ -e $dir || -L $dir ]]; then
    [[ -d $dir && ! -L $dir && ! -L $dir/ui && ! -L $dir/plugins && ! -L $dir/gladterm-zsh && -L $cli ]] \
        || die "Cannot replace unmanaged $dir."
fi

if (( $# )); then
    rm -f -- "$cli" "$desktop" "$icon"
    for file in "${files[@]}"; do rm -f -- "$dir/$file"; done
    for path in "$dir/ui" "$dir/plugins" "$dir/gladterm-zsh" "$dir"; do
        if [[ -d $path ]]; then rmdir -- "$path" || die "Kept additional files under $dir."; fi
    done
    index_types
    echo "Removed $title. Running services, settings, plugins and window state were left untouched."
    exit 0
fi

mkdir -p -- "${dir%/*}" "${cli%/*}" "${desktop%/*}" "${icon%/*}"
stage=$(mktemp -d "${dir%/*}/.gladterm.XXXXXXXX")
trap 'rm -rf -- "$stage"' EXIT
for bin in "${bins[@]}"; do
    install -m755 "target/release/$bin" "$stage/$bin"
done
for bin in "${desktop_bins[@]}"; do
    # Only a checkout can lack it. Archives are checked.
    if [[ $bin == ffmpeg && -f Cargo.toml && ! -f native-ui/target/release/ffmpeg ]]; then
        echo 'There is no bundled FFmpeg. Videos need the ffmpeg of the system.'
        continue
    fi
    install -m755 "native-ui/target/release/$bin" "$stage/$bin"
done
for file in "${shell_files[@]}"; do
    install -Dm644 "shell/$file" "$stage/$file"
done
install -m644 packaging/linux/gladterm.svg "${notices[@]}" "${other_licenses[@]/#/licenses/}" "$stage/"
install -m644 assets/lucide/LICENSE "$stage/lucide-license"
for file in "${font_licenses[@]}"; do
    install -m644 "assets/fonts/$file" "$stage/$file"
done
for file in "${gtk_files[@]}"; do
    install -Dm644 "$file" "$stage/$file"
done

# Exec is parsed as a desktop entry, then as quoted arguments. No shell is invoked.
exe=$(printf '%s' "$cli" | sed 's/[\\"$`]/\\&/g; s/\\/\\\\/g; s/%/%%/g')
# text/plain covers source code and other text. Do not name any type below it or a
# picture. GLib prefers a program that names the exact type to the default for
# text/plain, so GladTerm would replace the text editor for that type.
cat > "$stage/gladterm.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=$title
Comment=Resume the last terminal window
Exec="$exe" %F
Icon=$profile
Terminal=false
MimeType=text/plain;
Categories=System;TerminalEmulator;
Actions=New;

[Desktop Action New]
Name=New terminal window
Name[zh_CN]=新建终端窗口
Exec="$exe" open --ui gpui
DESKTOP

# First, because an application folder without its links blocks another attempt.
ln -sfnT -- "$dir/gladterm" "$cli"
ln -sfnT -- "$dir/gladterm.svg" "$icon"
ln -sfnT -- "$dir/gladterm.desktop" "$desktop"
if [[ -d $dir ]]; then
    # Rename each file over its previous version, never truncate a live executable.
    mkdir -p -- "$dir/gladterm-zsh" "$dir/plugins"
    for file in "${files[@]}"; do
        if [[ -e $stage/$file ]]; then
            mv -Tf -- "$stage/$file" "$dir/$file"
        # GladTerm would prefer our FFmpeg of an earlier build. Keep another one.
        elif [[ $file != ffmpeg ]] || grep -aqs -e '--cc=target-cc --ar=target-ar' "$dir/$file"; then
            rm -f -- "$dir/$file"
        fi
    done
else
    mv -T -- "$stage" "$dir"
fi
index_types
printf 'Installed %s and %s\nExisting sessions keep their service until you close them and run %s stop.\n' "$cli" "$desktop" "$profile"
