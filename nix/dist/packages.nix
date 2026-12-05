{ pkgs, release }:

let
  inherit (pkgs) lib;

  runtime = pkgs.callPackage ./runtime.nix { };

  portable = pkgs.callPackage ./portable.nix { };

  packagers = {
    gecko = {
      package = ./gecko.nix;
      license = lib.licenses.mpl20;
    };
  };

  tree = {
    package = ./asset.nix;
    license = lib.licenses.free;
  };

  asset =
    artifact:
    let
      packager = packagers.${artifact.id} or tree;
    in
    pkgs.callPackage packager.package {
      inherit (artifact) id;
      src = portable {
        inherit artifact;
        meta.license = packager.license;
      };
    };

  flake = {
    icon-fonts = "${pkgs.callPackage ./icon-fonts.nix { }}/share/rikka/fonts";
    mesa = "${pkgs.mesa}";
    minecraft = "${pkgs.callPackage ./minecraft-runtime.nix { }}/lib/rikka-minecraft";
    windows-host = "${pkgs.callPackage ./windows-host.nix { }}/lib/rikka-windows-host";
  };

  linked = link: if link ? flake then flake.${link.flake} else "${asset link.asset}";

  components = lib.mapAttrs (
    id: entry:
    pkgs.callPackage ./component.nix {
      inherit id entry runtime;
      src = portable {
        artifact = entry.source;
        meta.license = lib.licenses.gpl3Plus;
      };
      links = lib.mapAttrs (_: linked) entry.links;
    }
  ) release.components;

  installer = portable {
    artifact = release.installer;
    meta = {
      description = "The installer that sets up NixOS with Rikka on a disk";
      homepage = "https://github.com/project-rikka/rikka/tree/main/installer";
      license = lib.licenses.gpl3Plus;
      mainProgram = "rikka-installer";
    };
  };
in
components // lib.optionalAttrs (release ? installer) { inherit installer; }
