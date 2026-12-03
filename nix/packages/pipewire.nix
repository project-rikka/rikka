{
  lib,
  callPackage,
  pipewire,
}:

let
  serverOnly = [
    "ffmpeg"
    "gstreamer"
    "gstreamer-device-provider"
    "libcamera"
  ];

  serverInputs = [
    "gst-plugins-base"
    "gstreamer"
    "libcamera"
  ];
in
(pipewire.override {
  ffmpeg-headless = callPackage ./ffmpeg.nix { };
  bluezSupport = false;
  raopSupport = false;
  rocSupport = false;
  x11Support = false;
  zeroconfSupport = false;
}).overrideAttrs
  (previous: {
    buildInputs = lib.filter (input: !lib.elem (lib.getName input) serverInputs) previous.buildInputs;
    mesonFlags =
      lib.filter (
        flag: !lib.any (option: lib.hasPrefix "-D${option}=" flag) serverOnly
      ) previous.mesonFlags
      ++ map (option: lib.mesonEnable option false) serverOnly;
  })
