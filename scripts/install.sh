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
# Files of the user can have these names too. The others belong to the programs.
# NOTICE.md allows another build of these two.
programs=(7zz ffmpeg)
shared=("${programs[@]}" "${checkout_notices[@]##*/}" "${archive_notices[@]}")
built=("${bins[@]}" gladterm-ui)
own=("${built[@]}" gladterm.desktop gladterm.svg "${notices[@]}" lucide-license
     "${other_licenses[@]}" "${font_licenses[@]}" "${shell_files[@]}" "${gtk_files[@]}")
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
# Exec is parsed as a desktop entry, then as quoted arguments. No shell is invoked.
exe=$(printf '%s' "$cli" | sed 's/[\\"$`]/\\&/g; s/\\/\\\\/g; s/%/%%/g')
# text/plain covers source code and other text. Do not name any type below it or a
# picture. GLib prefers a program that names the exact type to the default for
# text/plain, so GladTerm would replace the text editor for that type.
desktop_entry() { cat <<DESKTOP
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
}
# The checksum and name of each installed file. 1.0.0-alpha.1 and dev.8 did not
# write it.
record=$dir/installed.sha256
header='# The installer of GladTerm put these files here.'
recorded='f94066e93f9a807547a3bff1021b3ec79d5ea4f57dfead018e9698182ad283b5  7zz
798bf71d3e2c33ae098c32965b9868e1b4ae8bfaeeba9bed06d9eabceffcd1a4  7zz
4ad1188936f6fcfc01d67f9b8ce001e840274b45e641db3e4f8800e19dd45f46  ffmpeg
a7d7ea215a98c85890c16f6c4b3428201bde39f7ab38a0081231cb26b6ffe9c4  ffmpeg
6d8fcf66d9bb6df39848f4da2c4f6370424e09f6901d5c642b76f8855f6337b5  THIRD-PARTY-LICENSES.txt
27cadcca4292f122564b634d3764d79b668aaff09ef1eeedf0a8e6c375167fd4  THIRD-PARTY-LICENSES.txt
b17e357d4116fa37f7bbbb1f7913e9a87c465849fff4737f4f705aa7a81360e3  THIRD-PARTY-LICENSES.txt
2b8da64ae4bc240af9571c95f25b5c0e0d2a6dd9d48175593281f6ecd0235329  THIRD-PARTY-LICENSES.txt
dab37945e3097e43c74c08437196152a50f8d5d5e1d0335f469b203e183e21b8  CATPPUCCIN-LICENSE
cdab3014d4f69b49dde2b85e81792208c72de613aa6aed7f7a9b5c6609b89670  MATERIAL-LICENSE
d4d2d888c6a0a220a7b0e2d6013cf37539b0e05ef937002b3b33bdb364575b88  SETI-LICENSE
ee1cf054fe6df76e77337e29116d3049b7e5d410601bb3f464dabc1a91b1d726  SYMBOLS-LICENSE
121194741d4a915b9f5890fdd6dd95121f9b1f816517c792358d72d7c838d664  DEVICON-LICENSE
7df20dcdf9197e9945c14858d41c60f11b52b93e5b69e2b63416b874d598d322  FREEHAND-LICENSE
add9d7531d1b21646317a8958e38fc727506fa39d24bdecb44154d943c82753a  LOBE-LICENSE
386211873e5b7a02f663ae4d7adf96285999f91608f8f9f31fecfd0f4095e6f1  Ghostty-MIT.txt
625f0f619133f89bbbb2abe37369613dfa1885eba1e50d02170deb62bb42cb6b  OpenCode-MIT.txt
1db0ef638a5527da6b45c0c24b824104429d6e72c566634a6306b0ea896a1ace  libghostty-vt.txt
752daf2fb234ca4a1fa372c073fe127f44b7b90fd2529ae44273a64f9d53da7a  LICENSE-APACHE
efa1224931b98468f5005f77285457f8d2eab0a77a15941aa10abbab1ae9a74e  LICENSE-zed-xim'
# The other texts of these two versions. A record knows better what belongs here.
unrecorded='cfc7749b96f63bd31c3c42b5c471bf756814053e847c10f3eb003417bc523d30  LICENSE
1f6f20a12630e403bd272980976b530dd02437f1cac65aed87dcfe4e9260daab  NOTICE.md
b495047bd93a9b06913511076f504daba17d5bbeb3e0650f3bb53a4220329c57  lucide-license
13ac45973594f2148873afe39491c521d9ee1a336003aed354114053c8cacf50  gladterm.svg
f69aec2ad43f9ee015675ce3c0da092c58af590367757929cc56fc15570ef6ab  theme-licenses.txt
d19843da1154a6673b0d1fe7a2bd036e630a3059e1261b274cda2abdfb27f57f  7-Zip.txt
991a56058a01e37032bdc6018f9e15272e73f8f8324dbfc04d178c49c70681f4  FFmpeg.txt
d66c377db5070ef1442d47519a558300e21791bebec2efa56efc6bfbf6e2c643  CascadiaCode-OFL.txt
055f91395bbf674dc6e1ef4a06ca5bd43d6080eb34dfb53be0831aa950457722  Geist-OFL.txt
d741e57d5f865e294df801f96b7b5161a88b211df65887e4358d271c9fc5fb4f  IBMPlexSans-OFL.txt
262481e844521b326f5ecd053e59b98c8b2da78c8ee1bdbb6e8174305e54935a  Inter-OFL.txt
60d55f23c6ce05a81099a762cb67ca2c9b6ea251c7912720998b4c89ebfd4faa  JetBrainsMono-OFL.txt
bae3beff9e15f1a680c2764c4bbdb25b995b9bf539aeaf8467482a495c75ad0c  JuliaMono-OFL.txt
6a73f9541c2de74158c0e7cf6b0a58ef774f5a780bf191f2d7ec9cc53efe2bf2  NotoColorEmoji-OFL.txt
fcac737e761ec63dbfbdce11030a1780161920d80315edba9c8beff1c2bac5a2  SourceHanSans-OFL.txt
84a7a98c82140fb12c37fe42b93805baa16024cb3e5acc599b7ffe612c55d847  SymbolsNerdFont-LICENSE.txt
b400acb1a0d46650a3177332d5ee331668be7c8101e54aa9c48af736902df39d  gladterm-chat.sh
890d4625f62560cf51b48f0833c8df13557a5fbbc75c2456be9fddf0d178519e  gladterm-bashrc
c304a8246a22d6b681d6d3fe66a267a69fcc4b0b3f89a6439af4c880cc1dae7f  gladterm-zsh/.zshenv
e1ee3a1ad3c66ca4d8be25c59c723ba22a58e4778a70445c466153908d0c7fab  ui/app.py
1ba9a3bb591f3c525c6aaa13ebf69c76df789b9426718fb013e5c126477b1ddc  ui/grid.py
7d94d72b9440d336de418475075badbb810fb610c0a8a69cabcf4a6523b3113d  ui/style.css
dc8c68806f326b198c67b299e0f262a4b2ca40d70eef1d8a572cb6c5115cdd01  ui/wire.py
6ed96f19a7b05e3accc7a8c81822222ba082d311e5abf42516a95149792a5444  gladterm-bashrc
216ac1e74c66fb77cab34aadb9b5880c94e91e1ec4b3876a33097c1e7be5c007  gladterm-chat.sh
7daf74f9151341077d7be0c0b8c254741f36929936446e4e50b2908b43dc0be4  gladterm.svg
20e1d5c74477ae75a25f9c3e377cb89a2bf47f8a084b8282ded3a801c32bc396  gladterm-zsh/.zshenv
80504ac8baf6c99f16a6cad34decc46978f67f7a78d923d5431e82c559924cbe  NOTICE.md
c52afd22b156330cb7af446b66d69075f58c39c1fbc18251c66b2a4abb4d13c3  theme-licenses.txt
6d75cb6373f4862487017209ac9a5fd2f5338d1e4eb6f7d3535c8e42bd918cd8  ui/app.py
67d2fbf04509f2991ec4e995e739367c9d051014ecaec0fd95e7c2ce7a0f979d  ui/grid.py'
# Both wrote this entry, dev.8 without the files to open.
entry=$(desktop_entry | sha256sum)
unrecorded+=$'\n'"${entry%% *}  gladterm.desktop"
entry=$(desktop_entry | sed 's/ %F$//; /^MimeType=/d' | sha256sum)
unrecorded+=$'\n'"${entry%% *}  gladterm.desktop"
if [[ -e $record || -L $record ]]; then
    # A list of the user must not decide what goes away.
    [[ -f $record && ! -L $record && $(head -n 1 -- "$record") == "$header" ]] \
        || die "Move the existing $record out of the way first."
    recorded+=$'\n'$(< "$record")
else
    recorded+=$'\n'$unrecorded
fi
# Whether this is still the file that an installer put there. Others stay.
ours() {
    [[ -f $dir/$1 && ! -L $dir/$1 ]] || return 1
    local sum
    sum=$(sha256sum < "$dir/$1")
    grep -Fxq -- "${sum%% *}  $1" <<< "$recorded"
}
# Whether another file or a link of the user has the place of this staged one.
taken() {
    [[ " ${shared[*]} " == *" $1 "* ]] || return 1
    [[ -L $dir/$1 ]] || { [[ -e $dir/$1 ]] && ! ours "$1" && ! cmp -s "$stage/$1" "$dir/$1"; }
}
# The first program file that is not the recorded one. The installer of
# 1.0.0-alpha.1 replaces them and leaves the record as it was. Nobody knows the
# programs of an installation without a record, which can be built from source.
changed() {
    local file
    for file in "${own[@]}"; do
        if [[ ! -f $record && -L $cli && " ${built[*]} " == *" $file "* ]]; then continue; fi
        if [[ -e $dir/$file || -L $dir/$file ]] && ! ours "$file"; then
            printf '%s\n' "$file"
            return
        fi
    done
}
check_link "$cli" gladterm
check_link "$desktop" gladterm.desktop
check_link "$icon" gladterm.svg
if [[ -e $dir || -L $dir ]]; then
    [[ -d $dir && ! -L $dir && ! -L $dir/ui && ! -L $dir/plugins && ! -L $dir/gladterm-zsh ]] \
        || die "Cannot replace unmanaged $dir."
    # An uninstaller can leave the record, notices and programs of the user.
    [[ -L $cli || -z $(changed) ]] || die "Cannot replace unmanaged $dir."
fi

if (( $# )); then
    file=$(changed)
    # Without its links, the rest would block every later installation.
    [[ -z $file ]] || die "Nothing was removed, because $dir/$file has changed since the installation. An older installer can do that. Run this installer without --uninstall to replace it, then uninstall again."
    for file in "${own[@]}" "${shared[@]}"; do
        if ours "$file"; then rm -- "$dir/$file"; fi
    done
    if [[ ! -f $record ]]; then
        for file in "${built[@]}"; do rm -f -- "$dir/$file"; done
    fi
    # Last, because without a record the link tells that the programs are ours. An
    # interrupted removal can run again.
    rm -f -- "$cli" "$desktop" "$icon"
    rm -f -- "$record"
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

desktop_entry > "$stage/gladterm.desktop"

sums=$(cd "$stage" && find . -type f -printf '%P\0' | sort -z | xargs -0 sha256sum)
names=$(cut -c67- <<< "$sums")
mapfile -t staged <<< "$names"
printf '%s\n' "$header" "$sums" > "$stage/installed.sha256"

# Another program does its work. An old notice would hide the current licenses.
for file in "${staged[@]}"; do
    if [[ " ${programs[*]} " != *" $file "* ]] && taken "$file"; then
        die "Move the existing $dir/$file out of the way first."
    fi
done

# First, because an application folder without its links blocks another attempt.
ln -sfnT -- "$dir/gladterm" "$cli"
ln -sfnT -- "$dir/gladterm.svg" "$icon"
ln -sfnT -- "$dir/gladterm.desktop" "$desktop"
if [[ -d $dir ]]; then
    # Rename each file over its previous version, never truncate a live executable.
    mkdir -p -- "$dir/gladterm-zsh" "$dir/plugins" "$dir/ui"
    for file in "${staged[@]}"; do
        if taken "$file"; then
            echo "Kept $dir/$file, which this installer did not put there. Move it away to get the new one."
        else
            mv -Tf -- "$stage/$file" "$dir/$file"
        fi
    done
    # Such as FFmpeg of an earlier build, which GladTerm would prefer, or the
    # notices of an archive after an installation from a checkout.
    for file in "${own[@]}" "${shared[@]}"; do
        if [[ " ${staged[*]} " != *" $file "* ]] && ours "$file"; then rm -- "$dir/$file"; fi
    done
    mv -Tf -- "$stage/installed.sha256" "$record"
else
    mv -T -- "$stage" "$dir"
fi
index_types
printf 'Installed %s and %s\nExisting sessions keep their service until you close them and run %s stop.\n' "$cli" "$desktop" "$profile"
