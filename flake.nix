{
  description = " ";

  inputs = {
    nixpkgs.url = "https://flakehub.com/f/NixOS/nixpkgs/0.1";
    flake-parts.url = "github:hercules-ci/flake-parts";
    fenix = {
      url = "https://flakehub.com/f/nix-community/fenix/0.1";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs =
    inputs:
    inputs.flake-parts.lib.mkFlake { inherit inputs; } {
      systems = [
        "x86_64-linux"
        "aarch64-linux"
        "aarch64-darwin"
      ];

      flake.overlays.default = final: prev: {
        # rustfmt comes from nightly; everything else from rust-toolchain.toml.
        # Changing its channel changes the sha256 below.
        rustToolchain =
          with inputs.fenix.packages.${prev.stdenv.hostPlatform.system};
          combine [
            (fromToolchainFile {
              file = ./rust-toolchain.toml;
              sha256 = "sha256-+xUr6Al1wZSqX8aEsq7DpuFOK4Ve/i+qTl+K5uWQ9GM=";
            })
            latest.rustfmt
          ];
      };

      perSystem =
        { system, pkgs, ... }:
        {
          _module.args.pkgs = import inputs.nixpkgs {
            inherit system;
            overlays = [ inputs.self.overlays.default ];
          };

          devShells.default = pkgs.mkShell {
            packages = with pkgs; [
              rustToolchain
              rust-analyzer
              just
              cargo-llvm-cov
              openssl
              pkg-config
              cargo-deny
              cargo-edit
              cargo-nextest
              cargo-zigbuild
              cargo-shear
              tokio-console
              gnuplot
              pprof
              typos
              git-cliff
              goreleaser
              zig_0_13
              curl
              prek
            ];

            env = {
              # Required by rust-analyzer
              RUST_SRC_PATH = "${pkgs.rustToolchain}/lib/rustlib/src/rust/library";
            };
          };
        };
    };
}
