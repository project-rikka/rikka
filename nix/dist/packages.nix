{ pkgs, release }:

let
  inherit (pkgs) lib;

  runtime = pkgs.callPackage ./runtime.nix { };

  portable = pkgs.callPackage ./portable.nix { };

  packagers = {
    chromium = {
      package = ./chromium.nix;
      license = lib.licenses.bsd3;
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
    poppler = "${pkgs.poppler-utils}/bin";
    wine = "${pkgs.callPackage ./wine-host.nix { }}/lib/rikka-wine";
  };

  linked = link: if link ? flake then flake.${link.flake} else "${asset link.asset}";

in
lib.mapAttrs (
  id: entry:
  pkgs.callPackage ./component.nix {
    inherit id entry runtime;
    src = portable {
      artifact = entry.source;
      meta.license = lib.licenses.gpl3Plus;
    };
    links = lib.mapAttrs (_: linked) entry.links;
  }
) release.components
