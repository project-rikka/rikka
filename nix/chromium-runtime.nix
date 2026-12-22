{
  lib,
  stdenv,
  addDriverRunpath,
  callPackage,
  alsa-lib,
  at-spi2-core,
  cairo,
  cups,
  dbus,
  expat,
  glib,
  libdrm,
  libgbm,
  libglvnd,
  libkrb5,
  libpulseaudio,
  libsecret,
  libva,
  libxkbcommon,
  nspr,
  nss,
  pango,
  pciutils,
  systemdLibs,
  vulkan-loader,
  zlib,
}:

let
  linked = [
    alsa-lib
    at-spi2-core
    cairo
    cups
    dbus
    expat
    glib
    libdrm
    libgbm
    libxkbcommon
    nspr
    nss
    pango
    stdenv.cc.cc.lib
    systemdLibs
    zlib
  ];

  dlopened = [
    libglvnd
    libkrb5
    libpulseaudio
    libsecret
    libva
    pciutils
    (callPackage ./packages/pipewire.nix { })
    vulkan-loader
  ];

  driverLibraries = "${addDriverRunpath.driverLink}/lib";
in
{
  inherit linked dlopened driverLibraries;

  interpreter = "${stdenv.cc.libc}/lib/ld-linux-x86-64.so.2";

  runpath = lib.concatStringsSep ":" [
    "$ORIGIN"
    (lib.makeLibraryPath (linked ++ dlopened))
    driverLibraries
  ];
}
