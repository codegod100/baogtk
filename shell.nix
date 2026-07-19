# Compatibility shim for `nix-shell` without flakes.
# Prefer: nix develop
(import (
  let
    lock = builtins.fromJSON (builtins.readFile ./flake.lock);
    node = lock.nodes.nixpkgs;
  in
  fetchTarball {
    url = "https://github.com/NixOS/nixpkgs/archive/${node.locked.rev}.tar.gz";
    sha256 = node.locked.narHash;
  }
) { }).callPackage (
  {
    mkShell,
    rustc,
    cargo,
    rustfmt,
    clippy,
    rust-analyzer,
    pkg-config,
    gtk4,
    libadwaita,
    wrapGAppsHook4,
    rustPlatform,
  }:
  mkShell {
    packages = [
      rustc
      cargo
      rustfmt
      clippy
      rust-analyzer
      pkg-config
      gtk4
      libadwaita
    ];
    nativeBuildInputs = [ wrapGAppsHook4 ];
    RUST_BACKTRACE = "1";
    RUST_SRC_PATH = "${rustPlatform.rustLibSrc}";
  }
) { }
