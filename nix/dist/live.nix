{
  autologin,
  version,
  installer,
  lock,
  sources,
}:

{
  lib,
  pkgs,
  modulesPath,
  ...
}:

let
  branding = pkgs.callPackage ./branding.nix { };

  user = "nixos";

  overImageMedia = lib.mkOverride 50;

  unsupported = pkgs.writeShellApplication {
    name = "rikka-live-unsupported";
    runtimeInputs = [
      pkgs.coreutils
      pkgs.systemd
    ];
    text = ''
      result=$(systemctl show --property=Result --value ${autologin}.service)
      [ "$result" = success ] && exit 0
      clear
      cat ${branding.logo}
      printf '\n\033[1m%s\033[0m\n' "RikkaOS can't start its desktop on this computer."
      printf '%s\n\n' "RikkaOS はこのコンピュータでデスクトップを起動できません。"
      printf '%s\n' "It needs an x86_64 computer that starts with UEFI and a graphics card with"
      printf '%s\n' "Vulkan 1.3 and kernel modesetting: Intel, AMD, or NVIDIA Turing (GTX 16 / RTX 20)"
      printf '%s\n\n' "or newer. Virtual machines are not supported."
      printf '%s\n' "What the desktop reported:"
      journalctl --boot --identifier=${autologin} --output=cat --all --lines=8 --no-pager || true
      printf '\n%s\n' "Turn the computer off with: sudo poweroff"
    '';
  };
in
{
  imports = [ "${modulesPath}/installer/cd-dvd/installation-cd-base.nix" ];

  nixpkgs.hostPlatform = "x86_64-linux";

  boot.kernelPackages = pkgs.linuxPackages_latest;
  boot.supportedFilesystems.zfs = lib.mkForce false;
  boot.kernelParams = [
    "quiet"
    "loglevel=3"
    "rd.udev.log_level=3"
    "udev.log_level=3"
  ];
  boot.loader.timeout = lib.mkForce 3;

  system.nixos.label = version;
  image.baseName = lib.mkForce "rikkaos-${version}-x86_64";

  isoImage = {
    volumeID = "RIKKAOS_${lib.replaceStrings [ "." ] [ "_" ] version}";
    makeBiosBootable = false;
    makeEfiBootable = true;
    makeUsbBootable = true;
    grubTheme = null;
    efiSplashImage = branding.splash;
    squashfsCompression = "xz -Xdict-size 100% -Xbcj x86";
  };

  documentation.enable = overImageMedia false;
  documentation.nixos.enable = overImageMedia false;
  services.openssh.enable = lib.mkForce false;
  services.speechd.enable = false;
  networking.networkmanager.plugins = lib.mkForce [ ];

  rikka = {
    enable = true;
    fallbackPortal = false;
    autologin = {
      inherit user;
      kiosk = [ "rikka-installer" ];
    };
    configuration.flake = null;
  };

  environment.systemPackages = [
    installer
    unsupported
  ];

  environment.etc."rikka/live/flake.lock" = lib.mkIf (lock != null) { text = lock; };

  system.extraDependencies = sources;

  environment.loginShellInit = ''
    if [ "$(tty)" = /dev/tty1 ] && [ "$USER" = ${user} ]; then
      rikka-live-unsupported
    fi
  '';
}
