# GladTerm notices and third-party credits

Copyright 2026 Tom Chen & GladTerm contributors (https://gladterm.com). Original GladTerm code and documentation are available under the [Apache License, Version 2.0](LICENSE). Third-party works retain their own licenses and copyright notices. Product names and trademarks belong to their respective owners.

See the [dependency inventory](#dependency-inventory), [palette credits](#editor-and-terminal-palettes), [artwork and font sources](#artwork-fonts-and-screenshots), and [launcher icon inventory](#product-names-trademarks-and-fair-use).

## Dependency inventory

The Linux AppImage starts with the unmodified [AppImage Type 2 runtime, release 20251108](https://github.com/AppImage/type2-runtime/releases/tag/20251108). This separate, MIT-licensed launcher statically links [libfuse 3.15.0](https://github.com/libfuse/libfuse/blob/fuse-3.15.0/LICENSE) under LGPL-2.1, squashfuse, musl, zstd, zlib and mimalloc. The [runtime notice](licenses/appimage-runtime.txt) includes license texts and instructions for rebuilding and relinking the launcher. Starting with dev.6, each image contains that notice in `usr/share/doc/gladterm/` and [the runtime, libfuse and squashfuse sources, build scripts and patch](scripts/appimage_sources.sh) in the adjacent `runtime-sources/` directory. For dev.5, download the [runtime sources and relinking instructions for both architectures](https://github.com/gladoffice/gladterm/releases/download/v1.0.0-alpha.0.dev.5/gladterm-1.0.0-alpha.0.dev.5-appimage-runtime-sources.tar.gz). The other formats omit this runtime.

The Linux preview archive contains `THIRD-PARTY-LICENSES.txt` with license texts for Rust dependencies, launcher artwork and the Files icon theme. [Linux packaging](scripts/package-linux.sh) uses the same [launcher icons](native-ui/src/icons.rs) and [Files icons](native-ui/src/views/icons.rs) as Daily. Packages exclude screenshots. Published previews through dev.6 used generic launcher symbols, and those through dev.8 used generic file icons.

The desktop uses the [X11 client](vendor/zed-xim) from [zed-xim 0.3.0](https://crates.io/crates/zed-xim/0.3.0), copyright 2020 Riey, under the [MIT license](vendor/zed-xim/LICENSE-zed-xim). We included the x11rb client only, removed unused backends and updated Rust lifetime annotations. The client now waits for XIM replies before applying early focus and caret requests and reports text decoding errors to GPUI. Release packages include its license in `THIRD-PARTY-LICENSES.txt`. Local source installations include `LICENSE-zed-xim`.

The desktop uses [gpui_platform_linux 0.3.0](https://crates.io/crates/gpui_platform_linux/0.3.0), copyright 2022–2025 Zed Industries, Inc., under the [Apache License 2.0](vendor/gpui_platform_linux/LICENSE-APACHE). In the [Linux backend](vendor/gpui_platform_linux/src/linux), GladTerm modified `linux.rs`, `wayland/client.rs`, `x11/client.rs` and `x11/window.rs` to route tab and pane drags between windows in the same process without sharing file paths or session data with other applications, and to take files from other applications. For files dragged out of Files, `wayland/client.rs` offers other applications only the copy action, and `linux.rs` writes the list of names. The added [`x11/drag_source.rs`](vendor/gpui_platform_linux/src/linux/x11/drag_source.rs) does the same on X11 with the XDND protocol, and `x11/client.rs` and `x11/window.rs` use it. `wayland/client.rs` also stops replaying missed key repeats after a system stall, marks the repeats that an input method sends for a held key and forgets the pointer position when the window under it closes, and with `wayland/window.rs` it gives the keyboard to the window that receives a drop. `linux.rs` and `wayland/window.rs` also accept the activation token of a file manager that opens files in a running window. On GNOME, both map a window again when it would return to a monitor that was unplugged. `x11/client.rs` also marks the repeats of a held key. With `x11/window.rs` it slows the refresh timer of a window that has nothing to draw. The added [`a11y.rs`](vendor/gpui_platform_linux/src/linux/a11y.rs) gives elements that return to a window a new identity, because screen readers ignore the old one. `wayland/window.rs` and `x11/window.rs` use it. The desktop also uses [gpui_renderer_wgpu 0.3.0](https://crates.io/crates/gpui_renderer_wgpu/0.3.0) by the same authors under the [same license](vendor/gpui_renderer_wgpu/LICENSE-APACHE). GladTerm modified [`cosmic_text_system.rs`](vendor/gpui_renderer_wgpu/src/cosmic_text_system.rs) to load color emoji fonts by name and icon fonts as fallbacks. It also modified [`wgpu_renderer.rs`](vendor/gpui_renderer_wgpu/src/wgpu_renderer.rs) and [`wgpu_context.rs`](vendor/gpui_renderer_wgpu/src/wgpu_context.rs) so that windows share compiled GPU pipelines. The added [`capture.rs`](vendor/gpui_renderer_wgpu/src/capture.rs) copies a frame of a window for `gladterm screenshot`, and `wayland/window.rs` and `x11/window.rs` drop that request when they cannot draw. It also modified the [Windows backend](vendor/gpui_platform_windows/src/direct_write.rs) of the same authors and [license](vendor/gpui_platform_windows/LICENSE-APACHE) to find bundled fonts first and to draw their color emoji.

The service recognizes the status of agents on screen with the [rule files](vendor/herdr) of [herdr](https://github.com/herdrdev/herdr), copyright its contributors, under the [Apache License 2.0](vendor/herdr/LICENSE). The files are unmodified and come from the [recorded commit](vendor/herdr/COMMIT). GladTerm's own [additions](src/rules) stay separate. The [rule engine](src/rules.rs) is adapted from herdr's `src/detect/manifest.rs` and `src/detect/manifest` and rewritten for GladTerm. herdr does not endorse GladTerm.

The [OSC 7577 support](src/resume.rs) adapts the record rules and test cases of [herdr-core](https://github.com/herdrdev/herdr-core/blob/b7a5ad18f4c96ed49d1242d7aa43dc07abfde70e/crates/herdr-core/src/resume.rs) (Apache-2.0).

The [table of 297 combining marks](src/screen/graphics/cells.rs) that number the rows and columns of Unicode placeholders is part of the [Kitty graphics protocol](https://sw.kovidgoyal.net/kitty/graphics-protocol/#unicode-placeholders). It has the same code points in the same order as [`rowcolumn-diacritics.txt`](https://github.com/kovidgoyal/kitty/blob/master/gen/rowcolumn-diacritics.txt) of [Kitty](https://github.com/kovidgoyal/kitty) by Kovid Goyal, which is under GPL-3.0. Kitty selected them from `UnicodeData.txt` of Unicode 6.0.0, copyright Unicode, Inc., under the [Unicode License](https://www.unicode.org/license.txt). GladTerm contains only these numbers, which every implementation of the protocol needs, and no code or text from Kitty. Kitty does not endorse GladTerm.

The [desktop draws](native-ui/src/grid/blocks.rs) lines, blocks and similar characters itself. The two tables that give the arms and corners of the branch symbols U+F5D6 to U+F60D follow [`branch.zig`](https://github.com/ghostty-org/ghostty/blob/44d45fd828674ec65077366c9aa725a7e4741c71/src/font/sprite/draw/branch.zig) of [Ghostty](https://github.com/ghostty-org/ghostty), copyright Mitchell Hashimoto and Ghostty contributors, under the [MIT License](licenses/Ghostty-MIT.txt). The other tables come from the character names in the Unicode data. The list of drawn characters follows Ghostty, too.

The [license collector](scripts/license_texts.py) reads downloaded Cargo sources and uses [supplementary texts](licenses/rust) for crates without a top-level license file. The [SeaHash supplement](licenses/rust/seahash-4.1.0.txt) credits ticki and Tom Almeida as listed in the [4.1.0 manifest](https://docs.rs/crate/seahash/4.1.0/source/Cargo.toml) and reproduces the MIT license [added by upstream immediately after that release](https://gitlab.redox-os.org/redox-os/seahash/-/commit/3088c5c912b70b586d27bf553fbe964e025a2c89).

[All locked Rust packages](docs/rust-dependencies.md) lists the exact version, source, declared license and consuming lockfiles for each external crate. It includes the service, control library, desktop, plugin API, mobile core and research workspaces. A lockfile also includes packages specific to other platforms or build options. Review the actual linked and bundled components for each release.

| Role | Source and license |
|---|---|
| Terminal emulation and PTYs | [Alacritty terminal library](https://crates.io/crates/alacritty_terminal/0.26.0) (Apache-2.0), [rustix-openpty](https://crates.io/crates/rustix-openpty/0.2.0) (Apache-2.0 with LLVM exception, Apache-2.0 or MIT). The operating system provides the PTY and the user selects the shell. |
| Desktop and accessibility | Zed Industries and contributors’ [GPUI](https://crates.io/crates/gpui/0.3.0) and platform crates (Apache-2.0), [AccessKit](https://github.com/AccessKit/accesskit) (MIT or Apache-2.0). [option-ext](https://crates.io/crates/option-ext/0.2.0) declares MPL-2.0. |
| Tasks, transport and data | [Tokio](https://tokio.rs/) and [tokio-tungstenite](https://crates.io/crates/tokio-tungstenite) (MIT), [Serde](https://serde.rs/) and [socket2](https://crates.io/crates/socket2) (MIT or Apache-2.0). |
| Histories of other agents | [rusqlite](https://github.com/rusqlite/rusqlite) (MIT) with embedded [SQLite](https://www.sqlite.org/copyright.html) (public domain) reads their databases. |
| Scripts | [mlua](https://github.com/mlua-rs/mlua) (MIT), [lua-src](https://crates.io/crates/lua-src) (MIT) and embedded [Lua 5.4](https://www.lua.org/license.html) (MIT, copyright Lua.org, PUC-Rio). Preserve the Lua copyright and license in binaries that include it. |
| Chat and file editors | [pulldown-cmark](https://github.com/pulldown-cmark/pulldown-cmark), [Tree-sitter](https://tree-sitter.github.io/tree-sitter/) and the Rust, Python, JavaScript and JSON grammars (MIT). The file editor uses [crop](https://crates.io/crates/crop/0.4.3) (MIT) for indexed text storage and [syntect](https://github.com/trishume/syntect) (MIT) with [two-face](https://crates.io/crates/two-face) (MIT or Apache-2.0). The editor compares lines with [similar](https://crates.io/crates/similar/2.7.0) (Apache-2.0). The Markdown preview draws diagrams with [Merman](https://github.com/Latias94/merman) (MIT or Apache-2.0), which uses [cssparser](https://crates.io/crates/cssparser/0.38.0) and [dtoa-short](https://crates.io/crates/dtoa-short/0.3.5) (MPL-2.0, unmodified), and formulas with [RaTeX](https://github.com/erweixin/RaTeX) (MIT) and the [KaTeX fonts](https://github.com/KaTeX/katex-fonts) ([OFL 1.1](licenses/rust/ratex-katex-fonts-0.1.16.txt)). [emojis](https://crates.io/crates/emojis) (MIT or Apache-2.0, with Unicode-3.0 data) supplies emoji names. The [syntax definitions curated by bat](https://github.com/sharkdp/bat/tree/master/assets/syntaxes) retain their own licenses. The [Linux packager](scripts/package-linux.sh) appends [the bundled grammar notices](native-ui/examples/syntax_notices.rs) to THIRD-PARTY-LICENSES.txt. Unicode libraries and data have individual declarations in the inventory. |
| Sound of notifications | [Symphonia](https://github.com/pdeljanov/Symphonia) (MPL-2.0, unmodified) reads the sound files that users choose. The built-in sounds come from [this script](scripts/notification_sounds.py). |
| Terminal engine | [Ghostty](https://github.com/ghostty-org/ghostty/blob/main/LICENSE) (MIT) supplies libghostty-vt 1.1.0. Packages link it statically and use it by default. The library contains the Zig 0.17.1 standard library and compiler runtime (MIT) with functions ported from musl (MIT) and Go (BSD-3-Clause), [simdutf](https://github.com/simdutf/simdutf) (Apache-2.0 or MIT), [Highway](https://github.com/google/highway) (Apache-2.0 or BSD-3-Clause), [Wuffs](https://github.com/google/wuffs) (Apache-2.0 or MIT), [uucode](https://github.com/jacobsandlund/uucode) (MIT) with Unicode data (Unicode-3.0) and X11 color names (MIT). [Their notices](licenses/libghostty-vt.txt) are part of `THIRD-PARTY-LICENSES.txt`. The [build script](scripts/build_ghostty.py) downloads the source and leaves out only the shared library. |
| Mobile bindings | Mozilla and contributors’ [UniFFI](https://github.com/mozilla/uniffi-rs) (MPL-2.0), including generated bindings. Source versions appear in [mobile/core/Cargo.lock](mobile/core/Cargo.lock). |

### Mobile projects and build files

- Android pairing uses [JourneyApps ZXing Android Embedded](https://github.com/journeyapps/zxing-android-embedded) and [ZXing Core](https://github.com/zxing/zxing), both Apache-2.0.
- The [Android app manifest of dependencies](mobile/android/app/build.gradle.kts) selects [AndroidX](https://developer.android.com/jetpack/androidx) Activity, Compose and Material 3 (Apache-2.0), [Kotlin](https://github.com/JetBrains/kotlin) and [coroutines](https://github.com/Kotlin/kotlinx.coroutines) (Apache-2.0), and [JNA](https://github.com/java-native-access/jna/blob/master/LICENSE) (Apache-2.0 or LGPL-2.1-or-later). Review the native components inside the resolved AAR files before distributing an APK.
- [gradlew](mobile/android/gradlew), [gradlew.bat](mobile/android/gradlew.bat) and the [wrapper JAR](mobile/android/gradle/wrapper/gradle-wrapper.jar) come from [Gradle](https://github.com/gradle/gradle/blob/master/LICENSE), Apache-2.0. The launchers retain the 2015 original authors’ headers. The JAR carries its license in `META-INF/LICENSE`. The [wrapper properties](mobile/android/gradle/wrapper/gradle-wrapper.properties) pin the distribution.
- The [iOS build](mobile/ios/prepare.sh) uses [XcodeGen](https://github.com/yonaskolb/XcodeGen) (MIT), [librsvg](https://gitlab.gnome.org/GNOME/librsvg) (LGPL-2.1-or-later) and the Apple SDK under Apple's terms. SwiftUI and other Apple system frameworks come from the platform.

## Editor and terminal palettes

The default GladTerm palette is an original design based on the blue and red in the project logo.

[Bundled color data](native-ui/src/theme/builtins.json) adapts foreground, background, syntax and ANSI colors. GladTerm maps syntax to seven roles, pairs light and dark variants, and supplies cursor, gutter, current-line and selection colors. [Theme licenses and per-variant source links](licenses/theme-licenses.txt) ship with the application. The themed samples use no upstream rendering code.

| Themes | Source and license |
|---|---|
| GitHub, Catppuccin, Gruvbox, Kanagawa, Modus, Monokai, Paraiso, Rosé Pine, Solarized, Tokyo Night and Xcode | Editor colors from [Chroma](https://github.com/alecthomas/chroma/tree/master/styles), MIT, Alec Thomas. |
| GitHub and Catppuccin | Terminal colors from [Primer](https://github.com/primer/github-vscode-theme) and [Catppuccin for Alacritty](https://github.com/catppuccin/alacritty), MIT. GladTerm uses GitHub’s editor background in the terminal. |
| VS Code 2026 and VS Code + | [VS Code default themes](https://github.com/microsoft/vscode/tree/main/extensions/theme-defaults) and terminal color registry, MIT, Microsoft. |
| One Dark Pro | [One Dark Pro](https://github.com/Binaryify/OneDark-Pro) and [Atom One Light](https://github.com/akamud/vscode-theme-onelight), MIT. The light terminal uses the Alacritty collection below. |
| Dracula Official and Night Owl | [Dracula for VS Code](https://github.com/dracula/visual-studio-code), [Alucard for Cursor](https://github.com/dracula/cursor), and [Night Owl and Light Owl](https://github.com/sdras/night-owl-vscode-theme), MIT. |
| Gruvbox, Modus, Rosé Pine, Solarized, Kanagawa Wave, Monokai dark and One Light | Terminal colors from the [Alacritty themes collection](https://github.com/alacritty/alacritty-theme), Apache-2.0. |
| Tokyo Night | Terminal colors from [Tokyo Night for Kitty](https://github.com/folke/tokyonight.nvim/tree/main/extras/kitty), Folke Lemaitre. Kitty file headers identify MIT, the repository ships Apache-2.0. |

GladTerm supplies its own terminal palettes for Kanagawa Lotus, Monokai Light, Paraiso and Xcode. Names identify the palette sources. These adaptations are maintained by GladTerm.

## Artwork, fonts and screenshots

The window button labels follow the [Mozilla Firefox localization catalogs](https://github.com/mozilla-l10n/firefox-l10n) in `browser/browser/browser.ftl` ([MPL 2.0](https://www.mozilla.org/MPL/2.0/)). The Chinese restore label uses GladTerm’s shorter wording.

The website identifies Linux with [Tux](https://commons.wikimedia.org/wiki/File:Tux.png), created by Larry Ewing (lewing@isc.tamu.edu) using The GIMP. The [local copy](site/src/assets/tux.png) is used with attribution. The [monochrome Linux symbol](site/src/assets/linux.svg) comes from [Simple Icons](https://github.com/simple-icons/simple-icons/blob/develop/icons/linux.svg). Its [CC0 dedication covers the collection](https://github.com/simple-icons/simple-icons/blob/develop/DISCLAIMER.md). Individual marks retain their own protections. Linux is a registered trademark of Linus Torvalds.

The website identifies macOS and Windows with Lucide's laptop and monitor symbols. macOS is a trademark of Apple Inc. Windows is a trademark of the Microsoft group of companies.

The [GladTerm logo](assets/gladterm.svg), its [horizontal lockup with outlined Geist Bold lettering](assets/gladterm-horizontal.svg), its [Android rendition](mobile/android/app/src/main/res/drawable/gladterm.xml), the [plus](assets/plus.svg), [new window](assets/new-window.svg), [search](assets/search.svg), [terminal](assets/terminal.svg) and [chat](assets/chat.svg) symbols and [filled status dot](assets/circle-fill.svg) are project artwork. The [brand kit](assets/brand/README.md) includes the Geist license with the outlined lettering.

The [website credits](https://gladterm.com/licenses.txt) are [generated separately](site/src/pages/licenses.txt.js). They cover the fonts, icons, Three.js and color palettes used on the site. The [GitHub mark](site/src/assets/mark-github.svg) comes from [Octicons](https://github.com/primer/octicons/blob/main/icons/mark-github-16.svg) ([MIT](site/src/assets/Octicons-LICENSE)). It [links to this project on GitHub](https://brand.github.com/foundations/logo). GitHub is a trademark of GitHub, Inc.

The GPUI desktop embeds unmodified fonts under the SIL Open Font License 1.1, except where noted. The installer places each copyright and license file beside the executable.

- [Cascadia Code 2407.24](https://github.com/microsoft/cascadia-code/releases/tag/v2407.24) by Microsoft Corporation ([license](assets/fonts/CascadiaCode-OFL.txt)).
- [Geist and Geist Mono, source tag v1.10.0](https://github.com/vercel/geist-font/tree/v1.10.0/fonts) by the Geist Project Authors ([license](assets/fonts/Geist-OFL.txt)). The bundled TTF files come from the tag's `fonts/` directory.
- [IBM Plex Sans](https://github.com/IBM/plex/tree/ba3013d72a8419a22c758cc51c44e04ac7ea565b/packages/plex-sans/fonts/complete/ttf) by IBM Corp. ([license](assets/fonts/IBMPlexSans-OFL.txt)).
- [Inter 4.1](https://github.com/rsms/inter/releases/tag/v4.1) by the Inter Project Authors ([license](assets/fonts/Inter-OFL.txt)).
- [JetBrains Mono 2.304](https://github.com/JetBrains/JetBrainsMono/releases/tag/v2.304) by the JetBrains Mono Project Authors ([license](assets/fonts/JetBrainsMono-OFL.txt)).
- [JuliaMono v0.63.2](https://github.com/cormullion/juliamono/releases/tag/v0.63.2) by cormullion ([license](assets/fonts/JuliaMono-OFL.txt)).
- [Noto Color Emoji v2026-09-24-unicode18_0](https://github.com/googlefonts/noto-emoji/releases/tag/v2026-09-24-unicode18_0) by Google ([license](assets/fonts/NotoColorEmoji-OFL.txt)).
- [Source Han Sans 2.005R Regular collection](https://github.com/adobe-fonts/source-han-sans/blob/2.005R/OTC/SourceHanSans-Regular.ttc) by Adobe ([license](assets/fonts/SourceHanSans-OFL.txt)).
- [Symbols Nerd Font Mono v3.5.1](https://github.com/ryanoasis/nerd-fonts/releases/tag/v3.5.1) by Ryan L McIntyre and the icon set authors ([MIT license](assets/fonts/SymbolsNerdFont-LICENSE.txt)). Nerd Fonts lists the [license of each icon set](https://github.com/ryanoasis/nerd-fonts/blob/v3.5.1/license-audit.md).

Files and Editor default to [Material Icon Theme 5.41.0](https://www.npmjs.com/package/material-icon-theme/v/5.41.0) by Material Extensions ([MIT](assets/files/MATERIAL-LICENSE)). The [theme](https://github.com/material-extensions/vscode-material-icon-theme#icon-sources) credits [Material Design Icons](https://pictogrammers.com/docs/general/license/) and [Google Material Symbols](https://developers.google.com/fonts/docs/material_symbols), both under [Apache-2.0](LICENSE). Product symbols in this collection identify file types and directories, including tool configuration files. The [website demo](site/src/components/DemoFiles.astro) embeds only the symbols needed in its sample file tree.

Settings offers three more file icon themes under the MIT license:

- [Catppuccin Icons 1.26.0](https://open-vsx.org/extension/Catppuccin/catppuccin-vsc-icons/1.26.0) by Catppuccin and thang-nm ([license](assets/files/CATPPUCCIN-LICENSE)). GladTerm uses Mocha in dark mode and Latte in light mode.
- [Symbols 0.0.26](https://open-vsx.org/extension/miguelsolorio/symbols/0.0.26) by Miguel Solorio ([license](assets/files/SYMBOLS-LICENSE)). Icons that contain bitmaps are left out.
- [Seti UI](https://github.com/jesseweed/seti-ui) by Jesse Weed ([license](assets/files/SETI-LICENSE)). The colors and file rules come from the [Seti theme in VS Code](https://github.com/microsoft/vscode/tree/main/extensions/theme-seti) by Microsoft ([MIT](https://github.com/microsoft/vscode/blob/main/LICENSE.txt)).

[`languages.tsv`](assets/files/languages.tsv) lists the file names of each language in [VS Code's built-in extensions](https://github.com/microsoft/vscode/tree/1f08f96634cf50b6cb6377b259a990298902bbb5/extensions) (MIT). To regenerate the themes and this list, run `python3 scripts/file_icons.py path/to/sources`. The script describes the folders it needs.

Material Icon Theme's Git and HTML5 file icons adapt the [Git Logo by Jason Long](https://git-scm.com/community/logos) and the [HTML5 Logo by W3C](https://www.w3.org/html/logo/), both under [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/). The [Lua logo](https://www.lua.org/images/) is © 1998 Lua.org, with graphic design by Alexandre Nakonechnyj. See the [GitHub](https://brand.github.com/foundations/logo), [Visual Studio Code](https://code.visualstudio.com/brand), [Docker](https://www.docker.com/legal/trademark-guidelines/) and [W3C SVG](https://www.w3.org/2009/08/svg-logos) usage policies when publishing material from the full collection.

The [interface symbols](assets/lucide), including [list-collapse](https://lucide.dev/icons/list-collapse) for Sessions, are unmodified SVGs from [Lucide](https://github.com/lucide-icons/lucide/tree/4efd7845f98665cbc764c055fa90f3ac526ffc90/icons). Android uses vector drawable adaptations of the same paths. GladTerm draws its own three pinned panel symbols in `assets/fixed-*.svg` and the sort arrows in `assets/sort-*.svg`. The [license](assets/lucide/LICENSE) includes ISC terms for Lucide and MIT terms for Feather-derived icons.

### Product names, trademarks and fair use

GladTerm is an independent project. We use third-party names and marks to identify compatible software, file types and the programs users can launch. Where applicable, we rely on nominative fair use for identification and fair use for documentation and testing. No affiliation, sponsorship, endorsement or publisher verification is implied. A logo does not verify the installed executable or authorize input.

Each owner retains its rights. GladTerm's Apache-2.0 license does not cover third-party artwork. The licenses below describe the source collections and do not grant blanket trademark rights. Attribution and this statement do not establish permission to redistribute an image.

The [file icon themes](assets/files) include Docker, GitLab, npm, Rust and GitHub folder symbols. The following inventory covers every built-in launcher SVG, including family marks such as Snowflake for Cortex Code and LangChain for DeepAgents. GitHub's automatic source archives include these assets.

| Program | Local file under `assets/harness/` | Artwork source |
|---|---|---|
| Amp | [`acp/amp-acp.svg`](assets/harness/acp/amp-acp.svg) | [Lobe Icons](https://github.com/lobehub/lobe-icons/blob/c71762f85b4eb965f369de91a1063cd5cebbd623/packages/static-svg/icons/amp-color.svg) |
| Auggie CLI | [`acp/auggie.svg`](assets/harness/acp/auggie.svg) | [ACP Registry](https://github.com/agentclientprotocol/registry/blob/e4ac9cc3820abd999768de9a814d40b8ea8c9aae/auggie/icon.svg) |
| Autohand Code | [`acp/autohand.svg`](assets/harness/acp/autohand.svg) | [ACP Registry](https://github.com/agentclientprotocol/registry/blob/e4ac9cc3820abd999768de9a814d40b8ea8c9aae/autohand/icon.svg) |
| Bob | [`acp/bob.svg`](assets/harness/acp/bob.svg) | [ACP Registry](https://github.com/agentclientprotocol/registry/blob/e4ac9cc3820abd999768de9a814d40b8ea8c9aae/bob/icon.svg) |
| Claude Code | [`claude-code.svg`](assets/harness/claude-code.svg) | [Anthropic extension](https://marketplace.visualstudio.com/items?itemName=anthropic.claude-code) |
| Cline | [`acp/cline.svg`](assets/harness/acp/cline.svg) | [ACP Registry](https://github.com/agentclientprotocol/registry/blob/e4ac9cc3820abd999768de9a814d40b8ea8c9aae/cline/icon.svg) |
| CodeBuddy Code | [`acp/codebuddy-code.svg`](assets/harness/acp/codebuddy-code.svg) | [Lobe Icons](https://github.com/lobehub/lobe-icons/blob/c71762f85b4eb965f369de91a1063cd5cebbd623/packages/static-svg/icons/codebuddy-color.svg) |
| Codex | [`codex.svg`](assets/harness/codex.svg) | [Lobe Icons](https://github.com/lobehub/lobe-icons/blob/c71762f85b4eb965f369de91a1063cd5cebbd623/packages/static-svg/icons/codex-color.svg) (white tile removed, cropped to the glyph) |
| Cortex Code | [`acp/cortex-code.svg`](assets/harness/acp/cortex-code.svg) | [Lobe Icons](https://github.com/lobehub/lobe-icons/blob/c71762f85b4eb965f369de91a1063cd5cebbd623/packages/static-svg/icons/snowflake-color.svg) |
| Corust Agent | [`acp/corust-agent.svg`](assets/harness/acp/corust-agent.svg) | [ACP Registry](https://github.com/agentclientprotocol/registry/blob/e4ac9cc3820abd999768de9a814d40b8ea8c9aae/corust-agent/icon.svg) |
| crow-cli | [`acp/crow-cli.svg`](assets/harness/acp/crow-cli.svg) | [ACP Registry](https://github.com/agentclientprotocol/registry/blob/e4ac9cc3820abd999768de9a814d40b8ea8c9aae/crow-cli/icon.svg) |
| Cursor | [`acp/cursor.svg`](assets/harness/acp/cursor.svg) | [Devicon](https://github.com/devicons/devicon/blob/32fe1d3b3f36ad11f90ab94f7db59738139c2bf6/icons/cursor/cursor-original.svg) |
| DeepAgents | [`acp/deepagents.svg`](assets/harness/acp/deepagents.svg) | [Lobe Icons](https://github.com/lobehub/lobe-icons/blob/c71762f85b4eb965f369de91a1063cd5cebbd623/packages/static-svg/icons/langchain-color.svg) |
| DeepSeek Harness | [`acp/deepseek.svg`](assets/harness/acp/deepseek.svg) | [Lobe Icons](https://github.com/lobehub/lobe-icons/blob/c71762f85b4eb965f369de91a1063cd5cebbd623/packages/static-svg/icons/deepseek-color.svg) |
| Devin | [`acp/devin.svg`](assets/harness/acp/devin.svg) | [Lobe Icons](https://github.com/lobehub/lobe-icons/blob/c71762f85b4eb965f369de91a1063cd5cebbd623/packages/static-svg/icons/devin-color.svg) |
| DimCode | [`acp/dimcode.svg`](assets/harness/acp/dimcode.svg) | [ACP Registry](https://github.com/agentclientprotocol/registry/blob/e4ac9cc3820abd999768de9a814d40b8ea8c9aae/dimcode/icon.svg) |
| Dirac | [`acp/dirac.svg`](assets/harness/acp/dirac.svg) | [ACP Registry](https://github.com/agentclientprotocol/registry/blob/e4ac9cc3820abd999768de9a814d40b8ea8c9aae/dirac/icon.svg) |
| Factory Droid | [`acp/factory-droid.svg`](assets/harness/acp/factory-droid.svg) | [ACP Registry](https://github.com/agentclientprotocol/registry/blob/e4ac9cc3820abd999768de9a814d40b8ea8c9aae/factory-droid/icon.svg) |
| fast-agent | [`acp/fast-agent.svg`](assets/harness/acp/fast-agent.svg) | [ACP Registry](https://github.com/agentclientprotocol/registry/blob/e4ac9cc3820abd999768de9a814d40b8ea8c9aae/fast-agent/icon.svg) |
| Freehand | [`acp/freehand.svg`](assets/harness/acp/freehand.svg) | [Microsoft Freehand](https://github.com/microsoft/FreeHand/blob/f0e2395f46d07c3b55b51c285fd200db9df9979c/src/freehand/web/favicon.svg) |
| Gemini CLI | [`acp/gemini.svg`](assets/harness/acp/gemini.svg) | [Lobe Icons](https://github.com/lobehub/lobe-icons/blob/c71762f85b4eb965f369de91a1063cd5cebbd623/packages/static-svg/icons/geminicli-color.svg) |
| GitHub Copilot | [`acp/github-copilot-cli.svg`](assets/harness/acp/github-copilot-cli.svg) | [Devicon](https://github.com/devicons/devicon/blob/32fe1d3b3f36ad11f90ab94f7db59738139c2bf6/icons/githubcopilot/githubcopilot-original.svg) |
| GitLab Duo | [`acp/gitlab-duo.svg`](assets/harness/acp/gitlab-duo.svg) | [Devicon](https://github.com/devicons/devicon/blob/32fe1d3b3f36ad11f90ab94f7db59738139c2bf6/icons/gitlab/gitlab-original.svg) |
| GLM Agent | [`acp/glm-acp-agent.svg`](assets/harness/acp/glm-acp-agent.svg) | [ACP Registry](https://github.com/agentclientprotocol/registry/blob/e4ac9cc3820abd999768de9a814d40b8ea8c9aae/glm-acp-agent/icon.svg) |
| Google Antigravity | [`acp/antigravity-acp.svg`](assets/harness/acp/antigravity-acp.svg) | [Lobe Icons](https://github.com/lobehub/lobe-icons/blob/c71762f85b4eb965f369de91a1063cd5cebbd623/packages/static-svg/icons/antigravity-color.svg) |
| goose | [`acp/goose.svg`](assets/harness/acp/goose.svg) | [ACP Registry](https://github.com/agentclientprotocol/registry/blob/e4ac9cc3820abd999768de9a814d40b8ea8c9aae/goose/icon.svg) |
| Grok Build | [`acp/grok-build.svg`](assets/harness/acp/grok-build.svg) | [ACP Registry](https://github.com/agentclientprotocol/registry/blob/e4ac9cc3820abd999768de9a814d40b8ea8c9aae/grok-build/icon.svg) |
| Harn | [`acp/harn.svg`](assets/harness/acp/harn.svg) | [ACP Registry](https://github.com/agentclientprotocol/registry/blob/e4ac9cc3820abd999768de9a814d40b8ea8c9aae/harn/icon.svg) |
| Hermes Agent | [`acp/hermes.svg`](assets/harness/acp/hermes.svg) | [Lobe Icons](https://github.com/lobehub/lobe-icons/blob/c71762f85b4eb965f369de91a1063cd5cebbd623/packages/static-svg/icons/hermesagent.svg) |
| Junie | [`acp/junie.svg`](assets/harness/acp/junie.svg) | [Lobe Icons](https://github.com/lobehub/lobe-icons/blob/c71762f85b4eb965f369de91a1063cd5cebbd623/packages/static-svg/icons/junie-color.svg) |
| Kilo | [`acp/kilo.svg`](assets/harness/acp/kilo.svg) | [ACP Registry](https://github.com/agentclientprotocol/registry/blob/e4ac9cc3820abd999768de9a814d40b8ea8c9aae/kilo/icon.svg) |
| Kimchi | [`acp/kimchi.svg`](assets/harness/acp/kimchi.svg) | [ACP Registry](https://github.com/agentclientprotocol/registry/blob/e4ac9cc3820abd999768de9a814d40b8ea8c9aae/kimchi/icon.svg) |
| Kimi Code | [`acp/kimi-code.svg`](assets/harness/acp/kimi-code.svg) | [Lobe Icons](https://github.com/lobehub/lobe-icons/blob/c71762f85b4eb965f369de91a1063cd5cebbd623/packages/static-svg/icons/kimi-color.svg) |
| Kiro CLI | [`acp/kiro.svg`](assets/harness/acp/kiro.svg) | [Lobe Icons](https://github.com/lobehub/lobe-icons/blob/c71762f85b4eb965f369de91a1063cd5cebbd623/packages/static-svg/icons/kiro-color.svg) |
| Letta Code | [`acp/letta.svg`](assets/harness/acp/letta.svg) | [Letta](https://github.com/letta-ai/letta-acp/blob/4b0a5717925dc7ed4f700d799cc8c4f864eb10a9/assets/icon.svg) (Apache-2.0) |
| Maki | [`acp/maki.svg`](assets/harness/acp/maki.svg) | [Maki](https://github.com/tontinton/maki/blob/caab158251fcbf2d42ab9f2217710804e550d8be/site/android-chrome-512x512.png) (MIT, copyright its contributors), traced from the PNG to an SVG |
| MiniMax Code | [`acp/minimax-code.svg`](assets/harness/acp/minimax-code.svg) | [Lobe Icons](https://github.com/lobehub/lobe-icons/blob/c71762f85b4eb965f369de91a1063cd5cebbd623/packages/static-svg/icons/minimax-color.svg) |
| Minion Code | [`acp/minion-code.svg`](assets/harness/acp/minion-code.svg) | [ACP Registry](https://github.com/agentclientprotocol/registry/blob/e4ac9cc3820abd999768de9a814d40b8ea8c9aae/minion-code/icon.svg) |
| Mistral Vibe | [`acp/mistral-vibe.svg`](assets/harness/acp/mistral-vibe.svg) | [Lobe Icons](https://github.com/lobehub/lobe-icons/blob/c71762f85b4eb965f369de91a1063cd5cebbd623/packages/static-svg/icons/mistral-color.svg) |
| Muse Code | [`acp/muse-code.svg`](assets/harness/acp/muse-code.svg) | [Lobe Icons](https://github.com/lobehub/lobe-icons/blob/c71762f85b4eb965f369de91a1063cd5cebbd623/packages/static-svg/icons/muse-color.svg) |
| Nova | [`acp/nova.svg`](assets/harness/acp/nova.svg) | [ACP Registry](https://github.com/agentclientprotocol/registry/blob/e4ac9cc3820abd999768de9a814d40b8ea8c9aae/nova/icon.svg) |
| OpenCode | [`opencode.svg`](assets/harness/opencode.svg) | [OpenCode](https://github.com/anomalyco/opencode/blob/e7032bdbc90a77810f4f6cc6486ea52bac8c7cc3/services/site/public/brand/files/opencode-logo-dark-square.svg) |
| pi ACP | [`acp/pi-acp.svg`](assets/harness/acp/pi-acp.svg) | [ACP Registry](https://github.com/agentclientprotocol/registry/blob/e4ac9cc3820abd999768de9a814d40b8ea8c9aae/pi-acp/icon.svg) |
| Poolside | [`acp/poolside.svg`](assets/harness/acp/poolside.svg) | [Lobe Icons](https://github.com/lobehub/lobe-icons/blob/c71762f85b4eb965f369de91a1063cd5cebbd623/packages/static-svg/icons/poolside-color.svg) |
| Qoder CLI | [`acp/qoder.svg`](assets/harness/acp/qoder.svg) | [Lobe Icons](https://github.com/lobehub/lobe-icons/blob/c71762f85b4eb965f369de91a1063cd5cebbd623/packages/static-svg/icons/qoder-color.svg) |
| Qwen Code | [`acp/qwen-code.svg`](assets/harness/acp/qwen-code.svg) | [Lobe Icons](https://github.com/lobehub/lobe-icons/blob/c71762f85b4eb965f369de91a1063cd5cebbd623/packages/static-svg/icons/qwen-color.svg) |
| siGit Code | [`acp/sigit.svg`](assets/harness/acp/sigit.svg) | [ACP Registry](https://github.com/agentclientprotocol/registry/blob/e4ac9cc3820abd999768de9a814d40b8ea8c9aae/sigit/icon.svg) |
| Stakpak | [`acp/stakpak.svg`](assets/harness/acp/stakpak.svg) | [ACP Registry](https://github.com/agentclientprotocol/registry/blob/e4ac9cc3820abd999768de9a814d40b8ea8c9aae/stakpak/icon.svg) |
| VT Code | [`acp/vtcode.svg`](assets/harness/acp/vtcode.svg) | [ACP Registry](https://github.com/agentclientprotocol/registry/blob/e4ac9cc3820abd999768de9a814d40b8ea8c9aae/vtcode/icon.svg) |

- The [ACP Registry](https://github.com/agentclientprotocol/registry/blob/e4ac9cc3820abd999768de9a814d40b8ea8c9aae/LICENSE) publishes its collection under Apache-2.0. The links above point to the source files used here. The [agent catalog](docs/acp-agents.md) links to the current registry.
- LobeHub provides [Lobe Icons](assets/harness/LOBE-LICENSE) under MIT. Cursor, GitLab and GitHub Copilot come from [Devicon](assets/harness/DEVICON-LICENSE) under MIT. GladTerm adds the XML namespace to the Copilot SVG for standalone use.
- Microsoft Corporation provides the [Freehand favicon](https://microsoft.github.io/FreeHand/favicon.svg) under the [project license](assets/harness/FREEHAND-LICENSE).
- Clawd © Anthropic, PBC comes from `resources/clawd.svg` in the Claude Code extension for VS Code, version 2.1.345 for Linux x64. The same file ships in version 2.1.353. No separate written permission is recorded here.
- The OpenCode square mark comes from [Anomaly's brand kit](https://opencode.ai/brand). The table links to the original SVG in the OpenCode repository ([MIT notice](licenses/OpenCode-MIT.txt)). Anomaly retains the OpenCode trademarks.

Before redistributing the marks, consult the [Claude Code name and logo guidance](https://code.claude.com/docs/en/legal-and-compliance), [OpenAI brand guidelines](https://openai.com/brand/), [GitHub logo guidelines](https://brand.github.com/foundations/logo) and [Microsoft trademark guidelines](https://www.microsoft.com/en-us/legal/intellectualproperty/trademarks/). Obtain any required permission before publishing additional artwork or screenshots.

### Screenshots

Keep screenshots outside the source tree. Before sharing a capture, check for third-party interface elements, text and marks. Their owners retain rights in that material. Use disposable sessions without private paths, credentials, pairing invitations or personal prompts.

## External programs, translations and experiments

- [OpenCC](https://github.com/BYVoid/OpenCC) (Apache-2.0) and its `s2twp.json` Taiwan phrase configuration generate Traditional Chinese strings from the project's Simplified Chinese catalogs. [The generator](scripts/localize.py) runs at development time. It does not install a dictionary in the terminal.
- Linux file previews may invoke [FFmpeg](https://ffmpeg.org/), [Poppler](https://poppler.freedesktop.org/), [ImageMagick](https://imagemagick.org/), [GNU tar](https://www.gnu.org/software/tar/) and [7-Zip](https://www.7-zip.org/) installed separately by the user. The distribution includes none of these executables. [Yazi’s preview plugins](https://github.com/sxyazi/yazi/tree/2e93ed7c780a6dbb134077b75c4e710161e8fbd6/yazi-plugin/preset/plugins) served as a design reference. GladTerm uses its own Rust implementation.
- The optional Python desktop uses [GTK 3](https://www.gtk.org/) (LGPL-2.1-or-later) and [PyGObject](https://pygobject.gnome.org/) (LGPL-2.1-or-later) from the system. The native desktop uses the host's Linux display stack and graphics drivers. Git, OpenSSH, user shells and external AI programs are invoked separately under their own terms. No provider subscription, authentication material, CLI binary or model weights are included.
- The [engine](research/engines/corpus.py) and [replay](research/replay/compare.py) experiments use separately obtained [Alacritty regression recordings](https://github.com/alacritty/alacritty/tree/master/alacritty_terminal/tests/ref). Other experimental downloads, test programs and comparison projects are documented in the corresponding [research directories](research). A benchmark reference does not imply code incorporation.

## Updating notices

Run the following from the root of a Git checkout with Cargo and Python 3.11 or later. Commit the regenerated inventory with lockfile changes. When adding a launcher SVG, stage it and add its file and HTTPS source links to the table above. The check compares that table with tracked artwork.

```bash
git ls-files '*Cargo.lock' | while read -r lock; do
    cargo fetch --locked --manifest-path "${lock%.lock}.toml"
done
python3 scripts/notices.py
python3 scripts/notices.py --check
```

Run `python3 scripts/notices.py --check --verify-artwork` to compare GitHub sources with pinned revisions over HTTPS and Clawd with the digest of the extension resource. This checks provenance. For trademarks, review the owner’s terms separately, including [section 6 of Apache 2.0](https://www.apache.org/licenses/LICENSE-2.0) and the [OpenCode integration guidelines](https://opencode.ai/brand).

For each binary release, inspect the final package, include the required license texts, attribution notices and source availability information, and check permissions for included artwork. This source inventory alone does not establish redistribution permission.
