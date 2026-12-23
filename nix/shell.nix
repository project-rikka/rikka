{
  lib,
  llvmPackages,
  mkShell,
  callPackage,
  cachix,
  curl,
  rikka-fonts-conf,
  rikka-build,
}:

let
  env = callPackage ./env.nix { };

  scratch = ''
    rikka_scratch="/tmp/rikka-dev-$(id -u)"
    mkdir -m 700 -p "$rikka_scratch" 2>/dev/null || true
    if [ -d "$rikka_scratch" ] && [ ! -L "$rikka_scratch" ] && [ -O "$rikka_scratch" ] && [ -w "$rikka_scratch" ]; then
      export TMPDIR="$rikka_scratch" TMP="$rikka_scratch" TEMP="$rikka_scratch" TEMPDIR="$rikka_scratch"
    else
      echo "rikka: $rikka_scratch is not a private writable directory; TMPDIR left unchanged" >&2
    fi
    unset rikka_scratch
  '';

  development = {
    packages = [
      env.toolchain
      rikka-build.cargo-rikka
      cachix
      curl
    ]
    ++ env.runtimeTools
    ++ env.websiteTools;

    env = {
      FONTCONFIG_FILE = "${rikka-fonts-conf}";
      RIKKA_TOOLCHAIN = "${rikka-build.descriptionFile}";
    };

    shellHook = scratch;
  };
in
{
  default = mkShell development;

  cargo = mkShell (
    development
    // {
      nativeBuildInputs = env.nativeBuildInputs;

      inherit (env) buildInputs;

      env = development.env // {
        LIBCLANG_PATH = "${lib.getLib llvmPackages.libclang}/lib";
        RIKKA_ICON_FONTS = env.shipped.icon-fonts;
        RIKKA_ICON_LISTINGS = env.shipped.icon-listings;
        RIKKA_SLANGC = env.slangc;
        RUSTFLAGS = lib.concatStringsSep " " [
          "-Zunstable-options"
          "-Clinker-features=-lld"
          "-Clink-self-contained=-linker"
          "-Clink-arg=-fuse-ld=mold"
          "-Clink-arg=-B${env.mold}/bin"
          "-Clink-arg=-Wl,-rpath,${env.runpath}"
        ];
      };
    }
  );
}
