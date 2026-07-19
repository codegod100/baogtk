{
  description = "BaoGTK — simple GTK4 OpenBao client";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
  };

  outputs =
    { self, nixpkgs }:
    let
      systems = [
        "x86_64-linux"
        "aarch64-linux"
        "x86_64-darwin"
        "aarch64-darwin"
      ];
      forAllSystems = nixpkgs.lib.genAttrs systems;
    in
    {
      packages = forAllSystems (
        system:
        let
          pkgs = nixpkgs.legacyPackages.${system};
        in
        {
          default = self.packages.${system}.baogtk;
          baogtk = pkgs.rustPlatform.buildRustPackage {
            pname = "baogtk";
            version = "0.1.0";
            src = ./.;

            cargoLock.lockFile = ./Cargo.lock;

            nativeBuildInputs = with pkgs; [
              pkg-config
              wrapGAppsHook4
            ];

            buildInputs = with pkgs; [
              gtk4
              libadwaita
              # Symbolic toolbar icons (view-refresh, application-exit, …)
              adwaita-icon-theme
              hicolor-icon-theme
            ];

            postInstall = ''
              install -Dm644 data/share/applications/org.openbao.baogtk.desktop \
                $out/share/applications/org.openbao.baogtk.desktop
              for size in 16 24 32 48 64 128 256 512; do
                install -Dm644 data/share/icons/hicolor/''${size}x''${size}/apps/org.openbao.baogtk.png \
                  $out/share/icons/hicolor/''${size}x''${size}/apps/org.openbao.baogtk.png
              done
              # Bundled symbolic actions — self-contained on NixOS without Adwaita
              for icon in data/share/icons/hicolor/scalable/actions/*.svg; do
                install -Dm644 "$icon" \
                  "$out/share/icons/hicolor/scalable/actions/$(basename "$icon")"
              done
            '';

            meta = with pkgs.lib; {
              description = "Simple GTK4 client for OpenBao";
              homepage = "https://openbao.org/";
              license = licenses.mit;
              mainProgram = "baogtk";
              platforms = platforms.linux ++ platforms.darwin;
            };
          };
        }
      );

      apps = forAllSystems (system: {
        default = {
          type = "app";
          program = "${self.packages.${system}.baogtk}/bin/baogtk";
        };
      });

      devShells = forAllSystems (
        system:
        let
          pkgs = nixpkgs.legacyPackages.${system};
        in
        {
          default = pkgs.mkShell {
            packages = with pkgs; [
              rustc
              cargo
              rustfmt
              clippy
              rust-analyzer
              pkg-config
              gtk4
              libadwaita
              adwaita-icon-theme
              hicolor-icon-theme
            ];

            # Ensures the binary can find GSettings schemas, icons, etc. when
            # run from the shell (and when building via the package output).
            nativeBuildInputs = with pkgs; [
              wrapGAppsHook4
            ];

            RUST_BACKTRACE = "1";
            RUST_SRC_PATH = "${pkgs.rustPlatform.rustLibSrc}";

            shellHook = ''
              # Local app icon + desktop file, then Adwaita/hicolor from the shell.
              # wrapGAppsHook does not rewrite bare `cargo run`.
              export XDG_DATA_DIRS="$PWD/data/share:${pkgs.adwaita-icon-theme}/share:${pkgs.hicolor-icon-theme}/share''${XDG_DATA_DIRS:+:$XDG_DATA_DIRS}"
              echo "BaoGTK dev shell"
              echo "  cargo run          # build & launch"
              echo "  cargo build --release"
              echo "  nix run            # build package & run"
            '';
          };
        }
      );

      formatter = forAllSystems (system: nixpkgs.legacyPackages.${system}.nixfmt-rfc-style);
    };
}
