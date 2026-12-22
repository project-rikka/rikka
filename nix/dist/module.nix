{
  offered,
  packages,
  autologin,
}:

{
  config,
  lib,
  pkgs,
  ...
}:

let
  cfg = config.rikka;

  cache = import ./cache.nix;

  optional = lib.filterAttrs (_: entry: entry.offer != "required") offered;

  chosen = lib.attrNames (
    lib.filterAttrs (id: entry: entry.offer == "required" || cfg.apps.${id}.enable) offered
  );

  branding = pkgs.callPackage ./branding.nix { };

  installed = map (id: packages.${id}) chosen;

  unoffered = lib.attrNames (removeAttrs cfg.apps ([ "_module" ] ++ lib.attrNames optional));

  base = packages.base;

  pamHelper = pkgs.stdenv.mkDerivation {
    pname = "rikka-pam-helper";
    inherit (base) version;
    src = base;
    nativeBuildInputs = [ pkgs.autoPatchelfHook ];
    buildInputs = [
      pkgs.pam
      pkgs.stdenv.cc.cc.lib
    ];
    dontConfigure = true;
    dontBuild = true;
    installPhase = ''
      runHook preInstall
      install -Dm755 bin/rikka-pam-helper "$out/bin/rikka-pam-helper"
      runHook postInstall
    '';
  };

  console = "getty@tty1.service";

  overNixosDefault = lib.mkOverride 900;

  absolutePath = lib.types.strMatching "(/(\\.?[^./][^/]*|\\.\\.[^/]+))+";

  session = lib.escapeShellArgs (
    [ "rikka-compositor" ]
    ++ lib.optionals (cfg.autologin.kiosk != null) (
      [
        "--profile=simple"
        "--"
      ]
      ++ cfg.autologin.kiosk
    )
  );

  otherDisplayManagers = lib.attrNames (
    lib.filterAttrs (
      name: service:
      name != autologin
      && service.enable
      && (name == "display-manager" || lib.elem "display-manager.service" service.aliases)
    ) config.systemd.services
  );
in
{
  imports = [ ./settings.nix ];

  options.rikka = {
    enable = lib.mkEnableOption "the Rikka desktop";

    fallbackPortal = lib.mkOption {
      type = lib.types.bool;
      default = true;
      internal = true;
      description = ''
        Adds xdg-desktop-portal-gtk for the portal interfaces Rikka does not serve itself.
      '';
    };

    apps = lib.mkOption {
      type = lib.types.submodule {
        freeformType = lib.types.attrsOf lib.types.anything;
        options = lib.mapAttrs (_: entry: {
          enable = lib.mkEnableOption "${entry.name}: ${entry.summary}";
        }) optional;
      };
      default = { };
      description = ''
        Rikka's optional apps to install. Settings for apps Rikka no longer offers
        separately are ignored with a warning.
      '';
    };

    autologin.user = lib.mkOption {
      type = lib.types.nullOr lib.types.str;
      default = null;
      example = "alice";
      description = "Starts Rikka on tty1 as this user at boot, without a greeter.";
    };

    autologin.kiosk = lib.mkOption {
      type = lib.types.nullOr (lib.types.nonEmptyListOf lib.types.str);
      default = null;
      example = [ "rikka-terminal" ];
      description = ''
        Starts only this program, with its arguments, in a simple session (the wallpaper and
        one workspace, without the taskbar or a lock screen) in place of the desktop. The
        session ends when the program exits. The live medium's installer runs this way.
      '';
    };

    fetch.enable = lib.mkOption {
      type = lib.types.bool;
      default = true;
      example = false;
      description = ''
        Installs fastfetch, which shows RikkaOS and Rikka's picture. A personal
        {file}`~/.config/fastfetch/config.jsonc` replaces the system's.
      '';
    };

    configuration = {
      flake = lib.mkOption {
        type = lib.types.nullOr absolutePath;
        default = "/etc/nixos";
        example = "/home/alice/nixos";
        description = ''
          The flake this system is built from. Rikka's Settings, Packages and system updates
          edit the modules in {option}`rikka.configuration.modules` and rebuild this flake as
          root. `null` turns those features off.
        '';
      };

      modules = lib.mkOption {
        type = lib.types.nullOr absolutePath;
        default = if cfg.configuration.flake == null then null else "${cfg.configuration.flake}/rikka";
        defaultText = lib.literalExpression ''
          if config.rikka.configuration.flake == null then null else "''${config.rikka.configuration.flake}/rikka"
        '';
        example = "/home/alice/nixos/hosts/laptop/rikka";
        description = ''
          The directory inside the flake holding the modules Rikka writes, which this
          configuration imports. `nix flake init -t github:project-rikka/rikka#modules`
          run inside it creates them.
        '';
      };
    };
  };

  config = lib.mkIf cfg.enable (
    lib.mkMerge [
      {
        assertions = [
          {
            assertion =
              cfg.configuration.flake == null
              || (
                cfg.configuration.modules != null
                && lib.hasPrefix "${cfg.configuration.flake}/" cfg.configuration.modules
              );
            message = "rikka.configuration.modules (${toString cfg.configuration.modules}) must be inside rikka.configuration.flake (${cfg.configuration.flake}).";
          }
          {
            assertion = cfg.autologin.kiosk == null || cfg.autologin.user != null;
            message = "rikka.autologin.kiosk starts its program in the session rikka.autologin.user logs in to; set rikka.autologin.user.";
          }
        ];

        warnings = map (
          id:
          if offered ? ${id} then
            "rikka.apps.${id} does nothing: Rikka always installs ${offered.${id}.name}."
          else
            "rikka.apps.${id} does nothing: Rikka no longer includes this app."
        ) unoffered;

        system.nixos = {
          distroName = lib.mkDefault branding.name;
          distroId = lib.mkDefault branding.id;
        };

        environment.systemPackages = [
          (lib.hiPrio pamHelper)
        ]
        ++ installed
        ++ (with pkgs; [
          adwaita-icon-theme
          git
          hwdata
          xdg-user-dirs
          xdg-utils
          xkeyboard-config
        ]);

        environment.pathsToLink = [
          "/share/hwdata"
          "/share/keymaps"
          "/share/thumbnailers"
          "/share/xdg-terminal-exec"
        ];

        environment.etc."rikka/catalog.json".text = builtins.toJSON {
          components = lib.mapAttrs (id: entry: {
            inherit (entry)
              name
              summary
              offer
              version
              ;
            installed = lib.elem id chosen;
          }) offered;
        };

        environment.etc."rikka/configuration.json" = lib.mkIf (cfg.configuration.flake != null) {
          text = builtins.toJSON {
            inherit (cfg.configuration) flake modules;
          };
        };

        systemd.packages = installed ++ [ pkgs.xdg-user-dirs ];

        systemd.user.services.xdg-user-dirs.wantedBy = [ "graphical-session-pre.target" ];

        xdg.portal = {
          enable = true;
          extraPortals =
            lib.filter (package: package.passthru.portal) installed
            ++ lib.optional cfg.fallbackPortal pkgs.xdg-desktop-portal-gtk;
          configPackages = [ base ];
        };

        security.wrappers.rikka-compositor = {
          source = lib.getExe' base "rikka-compositor";
          owner = "root";
          group = "root";
          capabilities = "cap_sys_nice+ep";
        };

        nix.settings = {
          substituters = [ cache.substituter ];
          trusted-public-keys = [ cache.publicKey ];
        };

        security.pam.services = lib.genAttrs (lib.concatMap (id: offered.${id}.pam) chosen) (_: { });

        security.polkit.enable = true;
        security.rtkit.enable = lib.mkDefault true;

        services.displayManager.sessionPackages = [ base ];

        hardware.graphics.enable = lib.mkDefault true;
        boot.kernelModules = [
          "i2c-dev"
        ]
        ++ lib.optional (
          lib.elem "wine" chosen && lib.versionAtLeast config.boot.kernelPackages.kernel.version "6.14"
        ) "ntsync";
        security.pam.loginLimits = lib.optionals (lib.elem "wine" chosen) [
          {
            domain = "@users";
            type = "-";
            item = "nice";
            value = "-20";
          }
        ];
        boot.kernelParams = [ "nouveau.atomic=1" ];
        services.udev.packages = [
          (pkgs.writeTextDir "lib/udev/rules.d/70-rikka-ddc.rules" ''
            SUBSYSTEM=="i2c-dev", KERNEL=="i2c-[0-9]*", ATTRS{class}=="0x03*", TAG+="uaccess"
          '')
        ];
        programs.xwayland.enable = lib.mkDefault true;
        programs.dconf.enable = lib.mkDefault true;
        xdg.icons.fallbackCursorThemes = lib.mkDefault [ "Adwaita" ];

        services.pipewire = {
          enable = lib.mkDefault true;
          alsa.enable = lib.mkDefault true;
          pulse.enable = lib.mkDefault true;
        };
        hardware.bluetooth.enable = lib.mkDefault true;
        services.udisks2.enable = lib.mkDefault true;
        services.accounts-daemon.enable = lib.mkDefault true;
        services.upower.enable = lib.mkDefault true;
        services.switcherooControl.enable = lib.mkDefault true;
        services.power-profiles-daemon.enable = lib.mkDefault (
          !config.services.tlp.enable && !config.services.auto-cpufreq.enable
        );
        networking.networkmanager.plugins = lib.mkIf config.networking.networkmanager.enable [
          pkgs.networkmanager-openvpn
        ];

        fonts.packages = (import ../packages/fonts.nix pkgs).desktop;
        fonts.fontconfig.defaultFonts = {
          sansSerif = lib.mkDefault [ "Inter" ];
          monospace = lib.mkDefault [ "JetBrains Mono" ];
        };
      }

      (lib.mkIf (lib.elem "remote" chosen) {
        security.wrappers.rikka-remote = {
          source = lib.getExe' packages.remote "rikka-remote";
          owner = "root";
          group = "root";
          capabilities = "cap_sys_nice+ep";
        };

        systemd.user.services.rikka-remote = {
          overrideStrategy = "asDropin";
          enableDefaultPath = false;
          serviceConfig.ExecStart = [
            ""
            "${config.security.wrapperDir}/rikka-remote"
          ];
        };
      })

      (lib.mkIf cfg.fetch.enable {
        environment.systemPackages = [ pkgs.fastfetch ];
        environment.etc."xdg/fastfetch/config.jsonc".source = branding.fastfetch;
      })

      (lib.mkIf (cfg.autologin.user != null) {
        assertions = [
          {
            assertion = config.users.mutableUsers || lib.hasAttr cfg.autologin.user config.users.users;
            message = "rikka.autologin.user names ${cfg.autologin.user}, who is not in users.users, and users.mutableUsers is off.";
          }
          {
            assertion = otherDisplayManagers == [ ];
            message = "rikka.autologin.user starts Rikka on tty1 in place of a display manager, but systemd.services.${lib.head otherDisplayManagers} runs another one. Turn that display manager off, or unset rikka.autologin.user and choose the Rikka session in it.";
          }
        ];

        services.displayManager.enable = true;
        services.xserver.displayManager.lightdm.enable = overNixosDefault false;

        security.pam.services.${autologin}.startSession = true;

        systemd.services.${autologin} = {
          description = "Rikka on tty1";
          aliases = [ "display-manager.service" ];
          wantedBy = [ "graphical.target" ];
          wants = [
            "dbus.socket"
            "systemd-user-sessions.service"
          ];
          after = [
            "systemd-user-sessions.service"
            "systemd-logind.service"
            console
          ];
          conflicts = [ console ];
          onSuccess = [ console ];
          onFailure = [ console ];
          restartIfChanged = false;
          unitConfig.ConditionPathExists = "/dev/tty1";
          environment = {
            XDG_SESSION_TYPE = "wayland";
            XDG_SESSION_CLASS = "user";
            XDG_SESSION_DESKTOP = "rikka";
          };
          script = "exec \"$SHELL\" -l -c ${lib.escapeShellArg "exec ${session}"}";
          serviceConfig = {
            User = cfg.autologin.user;
            PAMName = autologin;
            TTYPath = "/dev/tty1";
            TTYReset = true;
            TTYVHangup = true;
            TTYVTDisallocate = true;
            StandardInput = "tty-fail";
            StandardOutput = "journal";
            StandardError = "journal";
            SyslogIdentifier = autologin;
            UtmpIdentifier = "tty1";
            UtmpMode = "user";
            IgnoreSIGPIPE = false;
          };
        };
      })
    ]
  );
}
