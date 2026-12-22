{
  lib,
  stdenv,
  addDriverRunpath,
  callPackage,
  alsa-lib,
  at-spi2-core,
  cups,
  dbus,
  expat,
  glib,
  libgbm,
  libglvnd,
  libkrb5,
  libpulseaudio,
  libva,
  nspr,
  nss,
  pciutils,
  systemdLibs,
}:

let
  linked = [
    alsa-lib
    at-spi2-core
    cups
    dbus
    expat
    glib
    libgbm
    nspr
    nss
    stdenv.cc.cc.lib
    systemdLibs
  ];

  dlopened = [
    libglvnd
    libkrb5
    libpulseaudio
    libva
    pciutils
    (callPackage ./packages/pipewire.nix { })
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
