{
  lib,
  stdenv,
  addDriverRunpath,
  autoPatchelfHook,
  patchelfUnstable,
  wrapGAppsHook3,
  zstd,
  adwaita-icon-theme,
  alsa-lib,
  atk,
  cairo,
  dbus,
  ffmpeg_9-full,
  fontconfig,
  freetype,
  gdk-pixbuf,
  glib,
  gtk3,
  harfbuzz,
  libdrm,
  libgbm,
  libglvnd,
  libice,
  libkrb5,
  libpulseaudio,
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
  onnxruntime,
  pango,
  pipewire,
  systemdLibs,
  vulkan-loader,
  zlib,
  id,
  src,
}:

stdenv.mkDerivation {
  pname = "rikka-${id}";
  version = "0";
  inherit src;

  nativeBuildInputs = [
    autoPatchelfHook
    patchelfUnstable
    wrapGAppsHook3
    zstd
  ];

  buildInputs = [
    adwaita-icon-theme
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
    onnxruntime.protobuf
    pango
    stdenv.cc.cc.lib
    zlib
  ];

  appendRunpaths = [
    "${addDriverRunpath.driverLink}/lib"
  ]
  ++ map (package: "${lib.getLib package}/lib") [
    ffmpeg_9-full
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
    pipewire
    systemdLibs
    vulkan-loader
  ];

  patchelfFlags = [ "--no-clobber-old-sections" ];

  dontWrapGApps = true;

  installPhase = ''
    runHook preInstall
    cp -r . "$out"
    runHook postInstall
  '';

  postFixup = ''
    wrapGApp "$out/rikka-gecko"
  '';

  meta = {
    description = "Gecko as an embeddable engine for Rikka";
    homepage = "https://github.com/project-rikka/rikka/tree/main/engine/gecko";
    license = lib.licenses.mpl20;
    platforms = [ "x86_64-linux" ];
    sourceProvenance = [ lib.sourceTypes.binaryNativeCode ];
  };
}
