{ pkgs, release }:

let
  inherit (pkgs) lib;

  runtime = pkgs.callPackage ./runtime.nix { };

  fetched =
    artifact:
    if artifact ? url then
      pkgs.fetchurl { inherit (artifact) url hash; }
    else
      ./. + "/${artifact.file}";

  packagers = {
    "lib/rikka-gecko" = ./gecko.nix;
  };

  locations = lib.foldl' (
    found: entry: found // lib.mapAttrs' (into: id: lib.nameValuePair id into) entry.links
  ) { } (lib.attrValues release.components);

  assets = lib.mapAttrs (
    id: artifact:
    pkgs.callPackage (packagers.${locations.${id} or ""} or ./asset.nix) {
      inherit id;
      src = fetched artifact;
    }
  ) release.assets;

  flake = {
    icon-fonts = "${pkgs.callPackage ./icon-fonts.nix { }}/share/rikka/fonts";
    mesa = "${pkgs.mesa}";
    minecraft = "${pkgs.callPackage ./minecraft-runtime.nix { }}/lib/rikka-minecraft";
  };

  linked = name: flake.${name} or "${assets.${name}}";
in
lib.mapAttrs (
  id: entry:
  pkgs.callPackage ./component.nix {
    inherit id entry runtime;
    src = fetched entry;
    links = lib.mapAttrs (_: linked) entry.links;
  }
) release.components
