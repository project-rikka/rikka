{
  lib,
  addDriverRunpath,
  alsa-lib,
  callPackage,
  fontconfig,
  libdrm,
  libgbm,
  libinput,
  libopus,
  libx11,
  libxkbcommon,
  mesa,
  pam,
  seatd,
  shader-slang,
  systemdLibs,
  vulkan-loader,
  wayland,
  zxing-cpp,
}:

let
  ffmpeg = callPackage ../packages/ffmpeg.nix { };

  pipewire = callPackage ../packages/pipewire.nix { };

  shippedMesaBackends = builtins.unsafeDiscardStringContext "${mesa}/lib/gbm";

  gbm = libgbm.overrideAttrs (previous: {
    mesonFlags = lib.filter (flag: !lib.hasPrefix "-Dgbm-backends-path=" flag) previous.mesonFlags ++ [
      (lib.mesonOption "gbm-backends-path" "${shippedMesaBackends}:${addDriverRunpath.driverLink}/lib/gbm")
    ];
  });
in
{
  linked = [
    alsa-lib
    fontconfig
    libdrm
    gbm
    libinput
    libopus
    libx11
    libxkbcommon
    pam
    pipewire
    seatd
    systemdLibs
    wayland
    zxing-cpp
  ];

  dlopened = [
    ffmpeg.lib
    shader-slang
    vulkan-loader
    wayland
    libxkbcommon
  ];
}
