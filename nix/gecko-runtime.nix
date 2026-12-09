{
  lib,
  stdenv,
  addDriverRunpath,
  writeText,
  callPackage,
  adwaita-icon-theme,
  alsa-lib,
  atk,
  cairo,
  dbus,
  dconf,
  fontconfig,
  freetype,
  gdk-pixbuf,
  glib,
  gsettings-desktop-schemas,
  gtk3,
  harfbuzz,
  hicolor-icon-theme,
  libdrm,
  libgbm,
  libglvnd,
  libice,
  libkrb5,
  libpulseaudio,
  librsvg,
  libsecret,
  libsm,
  libva,
  libx11,
  libxcb,
  libxcomposite,
  libxcursor,
  libxdamage,
  libxext,
  libxfixes,
  libxi,
  libxrandr,
  libxrender,
  libxscrnsaver,
  pango,
  shared-mime-info,
  systemdLibs,
  vulkan-loader,
  zlib,
}:

let
  linked = [
    alsa-lib
    atk
    cairo
    dbus
    fontconfig
    freetype
    gdk-pixbuf
    glib
    gtk3
    harfbuzz
    libx11
    libxcb
    libxcomposite
    libxcursor
    libxdamage
    libxext
    libxfixes
    libxi
    libxrandr
    libxrender
    pango
    stdenv.cc.cc.lib
    zlib
  ];

  dlopened = [
    (callPackage ./packages/ffmpeg.nix { })
    libdrm
    libgbm
    libglvnd
    libice
    libkrb5
    libpulseaudio
    libsecret
    libsm
    libva
    libxscrnsaver
    (callPackage ./packages/pipewire.nix { })
    systemdLibs
    vulkan-loader
  ];

  driverLibraries = "${addDriverRunpath.driverLink}/lib";

  schemas = package: "${package}/share/gsettings-schemas/${package.name}";

  environment = {
    prefix = {
      XDG_DATA_DIRS = lib.concatStringsSep ":" [
        (schemas gsettings-desktop-schemas)
        (schemas gtk3)
        "${adwaita-icon-theme}/share"
        "${hicolor-icon-theme}/share"
        "${shared-mime-info}/share"
      ];
      GIO_EXTRA_MODULES = "${dconf.lib}/lib/gio/modules";
    };
    set = {
      GDK_PIXBUF_MODULE_FILE = "${librsvg}/${gdk-pixbuf.binaryDir}/loaders.cache";
    };
  };

  description = {
    interpreter = "${stdenv.cc.libc}/lib/ld-linux-x86-64.so.2";
    runpath = lib.concatStringsSep ":" [
      "$ORIGIN"
      (lib.makeLibraryPath (linked ++ dlopened))
      driverLibraries
    ];
    inherit environment;
  };
in
{
  inherit
    linked
    dlopened
    driverLibraries
    description
    ;

  json = writeText "rikka-gecko-runtime.json" (builtins.toJSON description);
}
