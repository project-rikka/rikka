{ ffmpeg_9-full }:

(ffmpeg_9-full.override {
  buildAvdevice = false;
  buildAvfilter = false;
  buildFfmpeg = false;
  buildFfplay = false;
  buildFfprobe = false;
  buildQtFaststart = false;
  withHtmlDoc = false;
  withManPages = false;
  withPodDoc = false;
  withTxtDoc = false;

  withAss = false;
  withBs2b = false;
  withCairo = false;
  withFlite = false;
  withFontconfig = false;
  withFreetype = false;
  withFrei0r = false;
  withFribidi = false;
  withHarfbuzz = false;
  withLadspa = false;
  withMysofa = false;
  withOpenColorIO = false;
  withOpencl = false;
  withPlacebo = false;
  withQrencode = false;
  withQuirc = false;
  withRubberband = false;
  withVidStab = false;
  withVmaf = false;
  withWhisper = false;
  withZimg = false;
  withZmq = false;

  withAlsa = false;
  withCaca = false;
  withCdio = false;
  withDc1394 = false;
  withJack = false;
  withOpenal = false;
  withOpengl = false;
  withPulse = false;
  withSdl2 = false;
  withXcb = false;
  withXcbShape = false;
  withXcbShm = false;
  withXcbxfixes = false;
  withXlib = false;

  withAvisynth = false;
  withChromaprint = false;
  withRist = false;
  withSamba = false;
  withSrt = false;
  withSsh = false;
  withSvg = false;
}).overrideAttrs
  {
    doCheck = false;
  }
