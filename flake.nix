{
  description = "GladTerm Linux desktop and CLI";
  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-26.11";

  outputs =
    { nixpkgs, ... }:
    let
      release = builtins.fromJSON (builtins.readFile ./packaging/linux.json);
      systems = [
        "x86_64-linux"
        "aarch64-linux"
      ];
    in
    {
      packages = nixpkgs.lib.genAttrs systems (
        system:
        let
          pkgs = nixpkgs.legacyPackages.${system};
          arch = pkgs.stdenv.hostPlatform.parsed.cpu.name;
        in
        {
          default = pkgs.stdenvNoCC.mkDerivation {
            pname = "gladterm";
            inherit (release) version;

            src = pkgs.fetchurl {
              url = "https://github.com/gladoffice/gladterm/releases/download/v${release.version}/gladterm-${release.version}-linux-${arch}.tar.gz";
              sha256 = release.sha256.${arch};
            };

            nativeBuildInputs = [
              pkgs.autoPatchelfHook
              pkgs.makeWrapper
            ];
            buildInputs = with pkgs; [
              stdenv.cc.cc.lib
              libxcb
              libxkbcommon
            ];
            # GPUI opens these libraries at runtime. Keep the shell's library path intact.
            runtimeDependencies = with pkgs; [
              (lib.getLib fontconfig)
              libglvnd
              vulkan-loader
              wayland
            ];

            installPhase = ''
              runHook preInstall
              # Keep the daemon, UI, adapters and shell integration beside the real CLI.
              HOME="$TMPDIR/home" XDG_DATA_HOME="$TMPDIR/home/.local/share" bash scripts/install.sh
              mkdir -p "$out"/{bin,libexec,share/applications}
              lib="$out/libexec/gladterm"
              mv "$TMPDIR/home/.local/lib/gladterm" "$lib"
              chmod 755 "$lib"
              rm -f "$lib/installed.sha256"
              ln -s "$lib/gladterm" "$out/bin/gladterm"
              sed -i "s|^Exec=\".*\"|Exec=$out/bin/gladterm|" "$lib/gladterm.desktop"
              mv "$lib/gladterm.desktop" "$out/share/applications/"
              install -Dm644 "$lib/gladterm.svg" "$out/share/icons/hicolor/scalable/apps/gladterm.svg"
              runHook postInstall
            '';

            # Outside NixOS the host Vulkan manifests often name libraries that
            # the Nix dynamic linker cannot find. Only the UI needs this fallback.
            # The service knows a window by a program name that begins with
            # gladterm-ui. wrapProgram would put a dot before it.
            postFixup = ''
              ui="$out/libexec/gladterm/gladterm-ui"
              mv "$ui" "$ui-unwrapped"
              makeWrapper "$ui-unwrapped" "$ui" --inherit-argv0 --run '
                if [[ ! -d /run/opengl-driver && -z "$VK_ADD_DRIVER_FILES" ]]; then
                  export VK_ADD_DRIVER_FILES=${pkgs.mesa}/share/vulkan/icd.d
                fi'
            '';

            meta = {
              description = "GPU-accelerated terminal with persistent sessions and split panes";
              homepage = "https://gladterm.com/";
              license = pkgs.lib.licenses.asl20;
              sourceProvenance = [ pkgs.lib.sourceTypes.binaryNativeCode ];
              platforms = systems;
              mainProgram = "gladterm";
            };
          };
        }
      );
    };
}
