{
  nixpkgs,
  system,
  self,
}:

let
  inherit (nixpkgs) lib;

  release = lib.importJSON ./release.json;

  pkgs = nixpkgs.legacyPackages.${system};

  components = import ./packages.nix { inherit pkgs release; };

  autologin = "rikka-autologin";

  module = import ./module.nix {
    inherit offered autologin;
    packages = components;
  };

  offered = lib.filterAttrs (_: entry: entry.offer != "live") release.components;

  flakeLock = lib.importJSON ../../flake.lock;

  underRikka =
    node:
    node
    // lib.optionalAttrs (node ? inputs) {
      inputs = lib.mapAttrs (
        _: input: if builtins.isList input then [ "rikka" ] ++ input else input
      ) node.inputs;
    };

  repository = {
    type = "github";
    owner = "project-rikka";
    repo = "rikka";
  };

  installLock =
    if self ? rev then
      builtins.toJSON {
        version = 7;
        root = "root";
        nodes = lib.mapAttrs (_: underRikka) (removeAttrs flakeLock.nodes [ "root" ]) // {
          root.inputs = {
            rikka = "rikka";
            nixpkgs = [
              "rikka"
              "nixpkgs"
            ];
          };
          rikka = {
            inherit (flakeLock.nodes.root) inputs;
            locked = repository // {
              inherit (self) rev narHash lastModified;
            };
            original = repository;
          };
        };
      }
    else
      null;

  live = lib.optionalAttrs (components ? installer) {
    iso =
      (lib.nixosSystem {
        modules = [
          module
          (import ./live.nix {
            inherit autologin;
            inherit (release.components.installer) version;
            installer = components.installer;
            lock = installLock;
            sources = lib.optionals (installLock != null) (
              [ self.outPath ] ++ lib.mapAttrsToList (_: input: input.outPath) self.inputs
            );
          })
        ];
      }).config.system.build.isoImage;
  };

  packages = components // live;
in
{
  inherit packages;

  clientNatives = pkgs.callPackage ./client-natives.nix { };

  catalog = builtins.mapAttrs (_: entry: {
    inherit (entry)
      name
      summary
      offer
      version
      ;
  }) offered;

  nixosModules.default = module;

  templates = {
    default = {
      path = ./templates/configuration;
      description = "A NixOS flake with the Rikka desktop and the modules Rikka writes";
      welcomeText = ''
        # Rikka

        `flake.nix` builds `./configuration.nix` with Rikka, and `rikka/` holds the
        modules Rikka's Settings and Packages write. Set `rikka.enable = true;` in
        `configuration.nix`, then run `sudo nixos-rebuild switch --flake /etc/nixos`.
      '';
    };

    modules = {
      path = ./templates/configuration/rikka;
      description = "The modules Rikka's Settings and Packages write, for an existing flake";
      welcomeText = ''
        # Rikka's modules

        Import this directory from your NixOS configuration. When it is not
        `/etc/nixos/rikka`, set `rikka.configuration.flake` and
        `rikka.configuration.modules` to where your flake and this directory are.
      '';
    };
  };

  checks = {
    linked = pkgs.runCommand "rikka-linked" { nativeBuildInputs = [ pkgs.patchelf ]; } ''
      unresolved=0
      while IFS= read -r -d "" program; do
        patchelf --print-interpreter "$program" > /dev/null 2>&1 || continue
        if ${pkgs.glibc.bin}/bin/ldd -r "$program" 2>&1 | grep -E "not found|undefined symbol"; then
          echo "unresolved: $program"
          unresolved=1
        fi
      done < <(find ${toString (builtins.attrValues components)} -type f -executable -print0)
      [ "$unresolved" = 0 ]
      touch "$out"
    '';

    module =
      (lib.nixosSystem {
        modules = [
          module
          ./templates/configuration/rikka
          {
            nixpkgs.hostPlatform = system;
            boot.loader.systemd-boot.enable = true;
            fileSystems."/" = {
              device = "/dev/disk/by-label/nixos";
              fsType = "ext4";
            };
            users.users.rikka.isNormalUser = true;
            rikka = {
              enable = true;
              autologin.user = "rikka";
              apps = builtins.mapAttrs (_: _: { enable = true; }) (
                lib.filterAttrs (_: entry: entry.offer != "required") offered
              );
              settings."rikka.windows".layout = "tiling";
              locked."rikka.windows" = [ "layout" ];
              users.rikka.settings."rikka.displays"."example-display".scale = 1.5;
            };
            system.stateVersion = lib.trivial.release;
          }
        ];
      }).config.system.build.toplevel;
  };
}
