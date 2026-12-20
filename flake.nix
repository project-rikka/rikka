{
  description = "Rikka: a Wayland session with a modern UI";

  nixConfig = {
    extra-substituters = [ "https://rikka.cachix.org" ];
    extra-trusted-public-keys = [
      "rikka.cachix.org-1:2xcLHbndKr7Wgm8QhuEwRiZ6mmsfVmbPF0j+dpM22ys="
    ];
  };

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

    nixpkgs-gecko.url = "github:NixOS/nixpkgs/nixos-unstable";

    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs =
    {
      self,
      nixpkgs,
      nixpkgs-gecko,
      rust-overlay,
    }:
    let
      system = "x86_64-linux";

      pkgs = import nixpkgs {
        inherit system;
        overlays = [ self.overlays.default ];
      };

      bazel = pkgs.callPackage ./nix/bazel.nix {
        env = pkgs.callPackage ./nix/env.nix { };
        geckoPkgs = import nixpkgs-gecko { inherit system; };
      };

      distribution = import ./nix/dist { inherit nixpkgs system self; };
    in
    {
      overlays.default = nixpkgs.lib.composeExtensions rust-overlay.overlays.default (
        final: _prev: {
          rikka-fonts = (import ./nix/packages/fonts.nix final).all;

          rikka-fonts-conf = final.makeFontsConf { fontDirectories = final.rikka-fonts; };

          rikka-bazel = final.callPackage ./nix/packages/bazel.nix { };
        }
      );

      devShells.${system} = pkgs.callPackages ./nix/shell.nix { };

      packages.${system} = distribution.packages // {
        client-natives = distribution.clientNatives;
        rbe-image = bazel.image;
        rbe-cross-image = bazel.crossImage;
        rbe-languages-image = bazel.languagesImage;
        rbe-graphics-image = bazel.graphicsImage;
        rbe-gecko-image = bazel.geckoImage;
        bazel-toolchain = bazel.toolchain;
        inherit (pkgs) rikka-bazel;
      };

      legacyPackages.${system}.bazel = { inherit (bazel) description bundles shipped; };

      inherit (distribution) catalog nixosModules templates;

      checks.${system} = distribution.checks;

      formatter.${system} = pkgs.nixfmt-tree;
    };
}
