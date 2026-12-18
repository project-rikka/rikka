{
  lib,
  mkShell,
  callPackage,
  runCommandLocal,
  bashNonInteractive,
  rikka-bazel,
  bazel-buildtools,
  cachix,
  rikka-fonts-conf,
}:

# `default` is this machine's shell: its `bazel` runs every command on BuildBuddy. `bazel` holds the
# real Bazel, for BuildBuddy's runners, GitHub Actions and an explicit local build; `tools/bazel`
# runs Bazel only where RIKKA_BAZEL says it is local.
let
  env = callPackage ./env.nix { };

  bb = callPackage ./packages/bb { };

  # The toolchain's rustfmt alone, for formatting edited files.
  rustfmt = runCommandLocal "rikka-rustfmt" { } ''
    mkdir -p $out/bin
    ln -s ${env.toolchain}/bin/rustfmt $out/bin/rustfmt
  '';

  shell =
    { packages, environment }:
    mkShell {
      packages = [
        bazel-buildtools
        cachix
        rustfmt
      ]
      ++ packages
      ++ env.runtimeTools
      ++ env.websiteTools;

      env = {
        FONTCONFIG_FILE = "${rikka-fonts-conf}";
      }
      // environment;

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
    };
in
{
  default = shell {
    packages = [ (callPackage ./packages/remote-bazel.nix { inherit bb; }) ];
    environment.RIKKA_BAZEL = "remote";
  };

  bazel = shell {
    packages = [ rikka-bazel ];
    environment = {
      RIKKA_BAZEL = "local";
      BAZEL_SH = lib.getExe bashNonInteractive;
    };
  };
}
