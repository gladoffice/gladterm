# GladTerm notices and third-party credits

Copyright 2026 GladTerm contributors. Original GladTerm code and documentation are available under the [Apache License, Version 2.0](LICENSE). Third-party works retain their own licenses and copyright notices. Product names and trademarks belong to their respective owners.

## Dependency inventory

The Linux preview archive contains `THIRD-PARTY-LICENSES.txt` with license texts and versioned source links for the Rust build. The [Linux packaging script](scripts/package-linux.sh) enables the desktop's `distribution` feature. The [icon renderer](native-ui/src/icons.rs) uses Lucide symbols for agent launchers. The [Files panel](native-ui/src/views/distribution_icons.rs) uses Lucide file categories. The archive excludes the launcher artwork in `assets/harness`, the Material file theme and screenshots. Default development builds and Daily copies installed from them contain third-party artwork.

The [license collector](scripts/license_texts.py) reads downloaded Cargo sources and uses [supplementary texts](licenses/rust) for crates without a top-level license file. In particular, [SeaHash 4.1.0](https://crates.io/crates/seahash/4.1.0) declares MIT but omits a separate license text. Its [supplement](licenses/rust/seahash-4.1.0.txt) identifies the manifest authors and supplies standard MIT terms. Confirm the attribution with upstream before public distribution.

[All locked Rust packages](docs/rust-dependencies.md) lists the exact version, source, declared license and consuming lockfiles for each external crate. It includes the service, control library, desktop, plugin API, mobile core and research workspaces. A lockfile also includes packages specific to other platforms or build options. Review the actual linked and bundled components for each release.

| Role | Source and license |
|---|---|
| Terminal emulation and PTYs | [Alacritty terminal library](https://crates.io/crates/alacritty_terminal/0.26.0) (Apache-2.0), [rustix-openpty](https://crates.io/crates/rustix-openpty/0.2.0) (Apache-2.0 with LLVM exception, Apache-2.0 or MIT). The operating system provides the PTY and the user selects the shell. |
| Desktop and accessibility | Zed Industries and contributors’ [GPUI](https://crates.io/crates/gpui/0.3.0) and platform crates (Apache-2.0), [AccessKit](https://github.com/AccessKit/accesskit) (MIT or Apache-2.0). [option-ext](https://crates.io/crates/option-ext/0.2.0) declares MPL-2.0. |
| Tasks, transport and data | [Tokio](https://tokio.rs/) and [tokio-tungstenite](https://crates.io/crates/tokio-tungstenite) (MIT), [Serde](https://serde.rs/) and [socket2](https://crates.io/crates/socket2) (MIT or Apache-2.0). |
| Scripts | [mlua](https://github.com/mlua-rs/mlua) (MIT), [lua-src](https://crates.io/crates/lua-src) (MIT) and embedded [Lua 5.4](https://www.lua.org/license.html) (MIT, copyright Lua.org, PUC-Rio). Preserve the Lua copyright and license in binaries that include it. |
| Chat and file editors | [pulldown-cmark](https://github.com/pulldown-cmark/pulldown-cmark), [Tree-sitter](https://tree-sitter.github.io/tree-sitter/) and the Rust, Python, JavaScript and JSON grammars (MIT). The file editor also uses [syntect](https://github.com/trishume/syntect) (MIT) with [two-face](https://crates.io/crates/two-face) (MIT or Apache-2.0). The [syntax definitions curated by bat](https://github.com/sharkdp/bat/tree/master/assets/syntaxes) retain their own licenses. The [Linux packager](scripts/package-linux.sh) appends [the bundled grammar notices](native-ui/examples/syntax_notices.rs) to THIRD-PARTY-LICENSES.txt. Unicode libraries and data have individual declarations in the inventory. |
| Optional terminal engine | [Ghostty](https://github.com/ghostty-org/ghostty/blob/main/LICENSE) (MIT) supplies libghostty-vt for the optional feature. The [build script](scripts/build-ghostty.sh) obtains the source separately. |
| Mobile bindings | Mozilla and contributors’ [UniFFI](https://github.com/mozilla/uniffi-rs) (MPL-2.0), including generated bindings. Source versions appear in [mobile/core/Cargo.lock](mobile/core/Cargo.lock). |

### Mobile projects and build files

- Android pairing uses [JourneyApps ZXing Android Embedded](https://github.com/journeyapps/zxing-android-embedded) and [ZXing Core](https://github.com/zxing/zxing), both Apache-2.0.
- The [Android app manifest of dependencies](mobile/android/app/build.gradle.kts) selects [AndroidX](https://developer.android.com/jetpack/androidx) Activity, Compose and Material 3 (Apache-2.0), [Kotlin](https://github.com/JetBrains/kotlin) and [coroutines](https://github.com/Kotlin/kotlinx.coroutines) (Apache-2.0), and [JNA](https://github.com/java-native-access/jna/blob/master/LICENSE) (Apache-2.0 or LGPL-2.1-or-later). Review the native components inside the resolved AAR files before distributing an APK.
- [gradlew](mobile/android/gradlew), [gradlew.bat](mobile/android/gradlew.bat) and the [wrapper JAR](mobile/android/gradle/wrapper/gradle-wrapper.jar) come from [Gradle](https://github.com/gradle/gradle/blob/master/LICENSE), Apache-2.0. The launchers retain the 2015 original authors’ headers. The JAR carries its license in `META-INF/LICENSE`. The [wrapper properties](mobile/android/gradle/wrapper/gradle-wrapper.properties) pin the distribution.
- The [iOS build](mobile/ios/prepare.sh) uses [XcodeGen](https://github.com/yonaskolb/XcodeGen) (MIT), [librsvg](https://gitlab.gnome.org/GNOME/librsvg) (LGPL-2.1-or-later) and the Apple SDK under Apple's terms. SwiftUI and other Apple system frameworks come from the platform.

## Editor and terminal palettes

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

The [GladTerm logo](assets/gladterm.svg), its [Android rendition](mobile/android/app/src/main/res/drawable/gladterm.xml), the [plus](assets/plus.svg), [search](assets/search.svg), [terminal](assets/terminal.svg) and [chat](assets/chat.svg) symbols and [filled status dot](assets/circle-fill.svg) are project artwork.

The GPUI desktop embeds unmodified fonts under the SIL Open Font License 1.1. The installer places each copyright and license file beside the executable.

- [Cascadia Code 2407.24](https://github.com/microsoft/cascadia-code/releases/tag/v2407.24) by Microsoft Corporation ([license](assets/fonts/CascadiaCode-OFL.txt)).
- [Geist and Geist Mono 1.10.0](https://github.com/vercel/geist-font/releases/tag/v1.10.0) by the Geist Project Authors ([license](assets/fonts/Geist-OFL.txt)).
- [IBM Plex Sans](https://github.com/IBM/plex/tree/ba3013d72a8419a22c758cc51c44e04ac7ea565b/packages/plex-sans/fonts/complete/ttf) by IBM Corp. ([license](assets/fonts/IBMPlexSans-OFL.txt)).
- [Inter 4.1](https://github.com/rsms/inter/releases/tag/v4.1) by the Inter Project Authors ([license](assets/fonts/Inter-OFL.txt)).
- [JetBrains Mono 2.304](https://github.com/JetBrains/JetBrainsMono/releases/tag/v2.304) by the JetBrains Mono Project Authors ([license](assets/fonts/JetBrainsMono-OFL.txt)).
- [Source Han Sans 2.005R Regular collection](https://github.com/adobe-fonts/source-han-sans/blob/2.005R/OTC/SourceHanSans-Regular.ttc) by Adobe ([license](assets/fonts/SourceHanSans-OFL.txt)).

The development Files panel uses [Material Icon Theme 5.41.0](https://www.npmjs.com/package/material-icon-theme/v/5.41.0) by Material Extensions ([MIT](assets/files/MATERIAL-LICENSE)). The [theme](https://github.com/material-extensions/vscode-material-icon-theme#icon-sources) credits [Material Design Icons](https://pictogrammers.com/docs/general/license/) and [Google Material Symbols](https://developers.google.com/fonts/docs/material_symbols), both under [Apache-2.0](LICENSE). To regenerate the SVG table and file associations, extract the [npm archive](https://registry.npmjs.org/material-icon-theme/-/material-icon-theme-5.41.0.tgz) and run `python3 scripts/file_icons.py path/to/package`. The generator keeps only referenced artwork, normalizes lookup keys and combines the expanded and collapsed folder associations with file rules. Product symbols identify file types and directories.

The [interface symbols](assets/lucide), including [list-collapse](https://lucide.dev/icons/list-collapse) for Sessions, are unmodified SVGs from [Lucide](https://github.com/lucide-icons/lucide/tree/4efd7845f98665cbc764c055fa90f3ac526ffc90/icons). Android uses vector drawable adaptations of the same paths. GladTerm draws its own three pinned panel symbols in `assets/fixed-*.svg`. The [license](assets/lucide/LICENSE) includes ISC terms for Lucide and MIT terms for Feather-derived icons.

GladTerm is an independent terminal. Product marks in the desktop app identify the corresponding program or launch command. Their presence does not indicate sponsorship, endorsement, a verified publisher or permission to send input.

| File | Owner and source |
|---|---|
| [ACP agent icons](assets/harness/acp) | 23 unmodified SVGs from the [ACP Registry source tree](https://github.com/agentclientprotocol/registry/tree/e4ac9cc3820abd999768de9a814d40b8ea8c9aae). Each local `ID.svg` corresponds to `ID/icon.svg` in that revision. The [registry license](https://github.com/agentclientprotocol/registry/blob/e4ac9cc3820abd999768de9a814d40b8ea8c9aae/LICENSE) is Apache-2.0. See the [catalog](docs/acp-agents.md) for individual source links. Product marks belong to their respective owners. |
| [Lobe Icons for ACP](assets/harness/acp) | Unmodified color SVGs by LobeHub ([MIT](assets/harness/LOBE-LICENSE)). Local IDs link to the source files for [`amp-acp`](https://github.com/lobehub/lobe-icons/blob/c71762f85b4eb965f369de91a1063cd5cebbd623/packages/static-svg/icons/amp-color.svg), [`antigravity-acp`](https://github.com/lobehub/lobe-icons/blob/c71762f85b4eb965f369de91a1063cd5cebbd623/packages/static-svg/icons/antigravity-color.svg), [`codebuddy-code`](https://github.com/lobehub/lobe-icons/blob/c71762f85b4eb965f369de91a1063cd5cebbd623/packages/static-svg/icons/codebuddy-color.svg), [`cortex-code`](https://github.com/lobehub/lobe-icons/blob/c71762f85b4eb965f369de91a1063cd5cebbd623/packages/static-svg/icons/snowflake-color.svg), [`deepagents`](https://github.com/lobehub/lobe-icons/blob/c71762f85b4eb965f369de91a1063cd5cebbd623/packages/static-svg/icons/langchain-color.svg), [`devin`](https://github.com/lobehub/lobe-icons/blob/c71762f85b4eb965f369de91a1063cd5cebbd623/packages/static-svg/icons/devin-color.svg), [`gemini`](https://github.com/lobehub/lobe-icons/blob/c71762f85b4eb965f369de91a1063cd5cebbd623/packages/static-svg/icons/geminicli-color.svg), [`junie`](https://github.com/lobehub/lobe-icons/blob/c71762f85b4eb965f369de91a1063cd5cebbd623/packages/static-svg/icons/junie-color.svg), [`kimi-code`](https://github.com/lobehub/lobe-icons/blob/c71762f85b4eb965f369de91a1063cd5cebbd623/packages/static-svg/icons/kimi-color.svg), [`kiro`](https://github.com/lobehub/lobe-icons/blob/c71762f85b4eb965f369de91a1063cd5cebbd623/packages/static-svg/icons/kiro-color.svg), [`minimax-code`](https://github.com/lobehub/lobe-icons/blob/c71762f85b4eb965f369de91a1063cd5cebbd623/packages/static-svg/icons/minimax-color.svg), [`mistral-vibe`](https://github.com/lobehub/lobe-icons/blob/c71762f85b4eb965f369de91a1063cd5cebbd623/packages/static-svg/icons/mistral-color.svg), [`muse-code`](https://github.com/lobehub/lobe-icons/blob/c71762f85b4eb965f369de91a1063cd5cebbd623/packages/static-svg/icons/muse-color.svg), [`poolside`](https://github.com/lobehub/lobe-icons/blob/c71762f85b4eb965f369de91a1063cd5cebbd623/packages/static-svg/icons/poolside-color.svg), [`qoder`](https://github.com/lobehub/lobe-icons/blob/c71762f85b4eb965f369de91a1063cd5cebbd623/packages/static-svg/icons/qoder-color.svg), [`qwen-code`](https://github.com/lobehub/lobe-icons/blob/c71762f85b4eb965f369de91a1063cd5cebbd623/packages/static-svg/icons/qwen-color.svg). |
| [Devicon for ACP](assets/harness/acp) | [Devicon](https://github.com/devicons/devicon) ([MIT](assets/harness/DEVICON-LICENSE)). Local IDs link to the source files for [`gitlab-duo`](https://github.com/devicons/devicon/blob/32fe1d3b3f36ad11f90ab94f7db59738139c2bf6/icons/gitlab/gitlab-original.svg), [`github-copilot-cli`](https://github.com/devicons/devicon/blob/32fe1d3b3f36ad11f90ab94f7db59738139c2bf6/icons/githubcopilot/githubcopilot-original.svg), [`cursor`](https://github.com/devicons/devicon/blob/32fe1d3b3f36ad11f90ab94f7db59738139c2bf6/icons/cursor/cursor-original.svg). The GitHub Copilot file adds the SVG namespace for standalone use. |
| [OpenCode](assets/harness/opencode.svg) | OpenCode by Anomaly. Unmodified [dark square SVG](https://opencode.ai/brand/files/opencode-logo-dark-square.svg) from the [official brand kit](https://opencode.ai/brand). |
| [Freehand](assets/harness/acp/freehand.svg) | Microsoft Corporation. Unmodified [website icon](https://microsoft.github.io/FreeHand/favicon.svg) from the [Freehand source](https://github.com/microsoft/FreeHand/blob/f0e2395f46d07c3b55b51c285fd200db9df9979c/src/freehand/web/favicon.svg) ([MIT](assets/harness/FREEHAND-LICENSE)). |
| [DeepSeek Harness](assets/harness/acp/deepseek.svg) | DeepSeek. Unmodified [DeepSeek color SVG](https://github.com/lobehub/lobe-icons/blob/c71762f85b4eb965f369de91a1063cd5cebbd623/packages/static-svg/icons/deepseek-color.svg) from Lobe Icons by LobeHub ([MIT](assets/harness/LOBE-LICENSE)). |
| [Codex](assets/harness/codex.svg) | Codex is an OpenAI product. Unmodified [Codex color SVG](https://github.com/lobehub/lobe-icons/blob/c71762f85b4eb965f369de91a1063cd5cebbd623/packages/static-svg/icons/codex-color.svg) from Lobe Icons by LobeHub ([MIT](assets/harness/LOBE-LICENSE)). |
| [Claude Code](assets/harness/claude-code.svg) | © Anthropic, PBC. Clawd, the pixel mascot shipped in Anthropic’s [Claude Code extension for VS Code](https://marketplace.visualstudio.com/items?itemName=anthropic.claude-code), version 2.1.345 for Linux x64, `resources/clawd.svg`. |

The owners retain their rights in these assets and marks. Any source code license for GladTerm excludes this artwork. Attribution alone grants no permission to redistribute it. Before publishing a build or screenshots, review the [OpenAI brand guidelines](https://openai.com/brand/), [Anthropic trademark guidelines](https://assets.claude.com/f7874b435aabdaee5f836e888b4439b9b56a934b.pdf) and [Claude Code name and logo guidance](https://code.claude.com/docs/en/legal-and-compliance). Obtain any required permission or use plain product names.

[Documentation images](docs/images) and screenshots in [display](research/display), [GUI](research/gui) and [IME](research/ime) come from project demonstrations and tests. They can show third-party programs, text, interface artwork and marks, including Claude Code, Codex and OpenCode. The [desktop tests](native-ui/tests) exercise these programs and capture examples. The [mobile previews](mobile) include session and terminal views. The owners retain rights in that material. Review screenshots and source assets before public distribution.

## External programs, translations and experiments

- [OpenCC](https://github.com/BYVoid/OpenCC) (Apache-2.0) and its `s2twp.json` Taiwan phrase configuration generate Traditional Chinese strings from the project's Simplified Chinese catalogs. [The generator](scripts/localize.py) runs at development time. It does not install a dictionary in the terminal.
- Linux file previews may invoke [FFmpeg](https://ffmpeg.org/), [Poppler](https://poppler.freedesktop.org/), [ImageMagick](https://imagemagick.org/), [GNU tar](https://www.gnu.org/software/tar/) and [7-Zip](https://www.7-zip.org/) installed separately by the user. The distribution includes none of these executables. [Yazi’s preview plugins](https://github.com/sxyazi/yazi/tree/2e93ed7c780a6dbb134077b75c4e710161e8fbd6/yazi-plugin/preset/plugins) served as a design reference. GladTerm uses its own Rust implementation.
- The optional Python desktop uses [GTK 3](https://www.gtk.org/) (LGPL-2.1-or-later) and [PyGObject](https://pygobject.gnome.org/) (LGPL-2.1-or-later) from the system. The native desktop uses the host's Linux display stack and graphics drivers. Git, OpenSSH, user shells and external AI programs are invoked separately under their own terms. No provider subscription, authentication material, CLI binary or model weights are included.
- The [engine](research/engines/corpus.py) and [replay](research/replay/compare.py) experiments use separately obtained [Alacritty regression recordings](https://github.com/alacritty/alacritty/tree/master/alacritty_terminal/tests/ref). Other experimental downloads, test programs and comparison projects are documented in the corresponding [research directories](research). A benchmark reference does not imply code incorporation.

## Updating notices

Run the following from the root of a Git checkout with Cargo and Python 3.11 or later. Commit the regenerated inventory with lockfile changes.

```bash
git ls-files '*Cargo.lock' | while read -r lock; do
    cargo fetch --locked --manifest-path "${lock%.lock}.toml"
done
python3 scripts/notices.py
python3 scripts/notices.py --check
```

For each binary release, inspect the final package, include the required license texts, attribution notices and source availability information, and check permissions for included artwork. This source inventory alone does not establish redistribution permission.
