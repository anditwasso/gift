# SPDX-FileCopyrightText: 2026 Jy Yang
# SPDX-License-Identifier: MPL-2.0
let
  rustToolchainConfig = builtins.fromTOML (builtins.readFile ./rust-toolchain.toml);
  rustToolchainChannel = rustToolchainConfig.toolchain.channel;
in
{
  description = "Gift 0.1.0 reproducible dual-toolchain development environment (Rust ${rustToolchainChannel} + Lean 4.36.0)";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-24.11";
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs = { self, nixpkgs, rust-overlay }:
    let
      supportedSystems = [
        "x86_64-linux"
        "aarch64-linux"
        "x86_64-darwin"
        "aarch64-darwin"
      ];

      forAllSystems = f:
        nixpkgs.lib.genAttrs supportedSystems (system:
          let
            pkgs = import nixpkgs {
              inherit system;
              overlays = [ rust-overlay.overlays.default ];
            };
          in
          f { inherit pkgs system; }
        );
    in
    {
      devShells = forAllSystems ({ pkgs, system }:
        let
          rustToolchain = pkgs.rust-bin.fromRustupToolchainFile ./rust-toolchain.toml;
        in
        {
          default = pkgs.mkShell {
            name = "gift-0.1.0-dev";

            packages = [
              rustToolchain
              pkgs.elan
              pkgs.just
              pkgs.python312
              pkgs.cargo-deny
              pkgs.cargo-audit
              pkgs.reuse
              pkgs.pkg-config
              pkgs.git
            ] ++ pkgs.lib.optionals pkgs.stdenv.isDarwin [
              pkgs.libiconv
            ];

            env = {
              GIFT_VERSION = "0.1.0";
              RUST_BACKTRACE = "1";
              CARGO_TERM_COLOR = "always";
              ELAN_TOOLCHAIN = "leanprover/lean4:v4.36.0";
            };

            shellHook = ''
              export PATH="$HOME/.elan/bin:$PATH"
              echo "Gift 0.1.0 reproducible devShell (${system})"
              echo "  Rust toolchain : rust-toolchain.toml (${rustToolchainChannel} + rustfmt + clippy + wasm32-unknown-unknown)"
              echo "  Lean toolchain : proofs/lean4/lean-toolchain (leanprover/lean4:v4.36.0 via elan)"
              echo "  Tools          : just, python3, cargo-deny, cargo-audit, reuse"
              echo "  Quick start    : just gates"
            '';
          };
        }
      );
    };
}
