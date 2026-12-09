{
  lib,
  mkShell,
  callPackage,
  bashNonInteractive,
  bazel_9,
  bazel-buildtools,
  cachix,
  rikka-fonts-conf,
}:

let
  env = callPackage ./env.nix { };
in
mkShell {
  packages = [
    env.analyzerToolchain
    bazel_9
    bazel-buildtools
    cachix
  ]
  ++ env.runtimeTools
  ++ env.websiteTools;

  env = {
    FONTCONFIG_FILE = "${rikka-fonts-conf}";
    BAZEL_SH = lib.getExe bashNonInteractive;
  };

  shellHook = ''
    rikka_scratch="/tmp/rikka-dev-$(id -u)"
    mkdir -m 700 -p "$rikka_scratch" 2>/dev/null || true
    if [ -d "$rikka_scratch" ] && [ ! -L "$rikka_scratch" ] && [ -O "$rikka_scratch" ] && [ -w "$rikka_scratch" ]; then
      export TMPDIR="$rikka_scratch" TMP="$rikka_scratch" TEMP="$rikka_scratch" TEMPDIR="$rikka_scratch"
    else
      echo "rikka: $rikka_scratch is not a private writable directory; TMPDIR left unchanged" >&2
    fi
    unset rikka_scratch
  '';
}
