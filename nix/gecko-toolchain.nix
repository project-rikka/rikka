{
  lib,
  buildPackages,
  pkgsBuildBuild,
  pkgsCross,
  overrideCC,
  runCommand,
  addDriverRunpath,
  jq,
  rustc,
  cargo,
  rust-cbindgen,
  nodejs,
  perl,
  python3,
  pkg-config,
  nasm,
  gnum4,
  gnupatch,
  gnutar,
  xz,
  unzip,
  zip,
  which,
  file,
  alsa-lib,
  bzip2,
  dbus,
  dbus-glib,
  fontconfig,
  freetype,
  glib,
  gtk3,
  libdrm,
  libGL,
  libkrb5,
  libpulseaudio,
  libx11,
  libxcursor,
  libxdamage,
  libxext,
  libxft,
  libxi,
  libxkbcommon,
  libxrender,
  libxt,
  libxtst,
  pango,
  xorgproto,
  zlib,
  callPackage,
  libgbm,
  libglvnd,
  libice,
  libsecret,
  libsm,
  libva,
  libxscrnsaver,
  pipewire,
  systemdLibs,
  vulkan-loader,
  adwaita-icon-theme,
  dconf,
  gdk-pixbuf,
  gsettings-desktop-schemas,
  hicolor-icon-theme,
  librsvg,
  shared-mime-info,
  gccForLibs,
  writeText,
}:

let
  withoutBootBintools =
    llvmPackages:
    llvmPackages.override {
      bootBintoolsNoLibc = null;
      bootBintools = null;
    };

  llvmPackages = withoutBootBintools rustc.llvmPackages;

  llvmPackagesBuildBuild = withoutBootBintools pkgsBuildBuild.rustc.llvmPackages;

  stdenv = overrideCC llvmPackages.stdenv (
    llvmPackages.stdenv.cc.override {
      bintools = buildPackages.rustc.llvmPackages.bintools;
    }
  );

  wasm = pkgsCross.wasm32-wasip1;

  wasiSysroot = runCommand "rikka-gecko-wasi-sysroot" { } ''
    mkdir -p "$out/lib/wasm32-wasip1"
    for library in ${wasm.llvmPackages.libcxx}/lib/*; do
      ln -s "$library" "$out/lib/wasm32-wasip1"
    done
  '';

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
    pipewire
    systemdLibs
    vulkan-loader
  ];

  schemas = package: "${package}/share/gsettings-schemas/${package.name}";

  interpreter = "/lib64/ld-linux-x86-64.so.2";

  linked = [
    alsa-lib
    bzip2
    dbus
    dbus-glib
    fontconfig
    freetype
    glib
    gtk3
    libGL
    libdrm
    libkrb5
    libpulseaudio
    libx11
    libxcursor
    libxdamage
    libxext
    libxft
    libxi
    libxkbcommon
    libxrender
    libxt
    libxtst
    pango
    xorgproto
    zlib
  ];

  runtimeEnvironment = {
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
    libclang = "${lib.getLib llvmPackagesBuildBuild.libclang}/lib";
    wasi_sysroot = "${wasiSysroot}";
    linkage = {
      session = {
        LDFLAGS = "-Wl,-rpath,${
          lib.concatStringsSep ":" [
            (lib.makeLibraryPath dlopened)
            "${addDriverRunpath.driverLink}/lib"
          ]
        }";
      };
      portable = {
        LDFLAGS = "-Wl,--dynamic-linker=${interpreter}";
        "NIX_DONT_SET_RPATH_${stdenv.cc.suffixSalt}" = "1";
        LD_LIBRARY_PATH = lib.makeLibraryPath [
          gccForLibs.lib
          gccForLibs.libgcc
        ];
      };
    };
    runtime_environment = runtimeEnvironment;
  };

  captured = lib.concatStringsSep "|" [
    "PATH"
    "PKG_CONFIG_PATH.*"
    "NIX_CFLAGS_COMPILE.*"
    "NIX_CFLAGS_LINK.*"
    "NIX_LDFLAGS.*"
    "NIX_(CC|BINTOOLS|PKG_CONFIG)_WRAPPER_TARGET_.*"
    "NIX_HARDENING_ENABLE"
    "NIX_ENFORCE_NO_NATIVE"
    "CC"
    "CXX"
    "AR"
    "NM"
    "RANLIB"
    "OBJCOPY"
    "OBJDUMP"
    "READELF"
    "STRIP"
    "HOST_CC"
    "HOST_CXX"
    "WASM_CC"
    "WASM_CXX"
    "MACH_BUILD_PYTHON_NATIVE_PACKAGE_SOURCE"
    "MOZ_NOSPAM"
  ];
in
stdenv.mkDerivation {
  name = "rikka-gecko-toolchain.json";

  dontUnpack = true;
  dontConfigure = true;
  dontBuild = true;
  dontFixup = true;

  nativeBuildInputs = [
    cargo
    file
    gnum4
    gnupatch
    gnutar
    llvmPackagesBuildBuild.bintools
    nasm
    nodejs
    perl
    pkg-config
    python3
    rust-cbindgen
    rustc
    unzip
    which
    xz
    zip
  ];

  buildInputs = linked;

  passthru.runtimeEnvironment = runtimeEnvironment;

  passthru.runtime = writeText "rikka-gecko-runtime.json" (
    builtins.toJSON {
      library_path = lib.makeLibraryPath (
        map lib.getLib linked
        ++ lib.remove pipewire dlopened
        ++ [
          gccForLibs.lib
          gccForLibs.libgcc
        ]
      );
      environment = runtimeEnvironment;
    }
  );

  hardeningDisable = [ "format" ];

  env = {
    HOST_CC = "${llvmPackagesBuildBuild.stdenv.cc}/bin/cc";
    HOST_CXX = "${llvmPackagesBuildBuild.stdenv.cc}/bin/c++";
    WASM_CC = "${wasm.stdenv.cc}/bin/${wasm.stdenv.cc.targetPrefix}cc";
    WASM_CXX = "${wasm.stdenv.cc}/bin/${wasm.stdenv.cc.targetPrefix}c++";
    MACH_BUILD_PYTHON_NATIVE_PACKAGE_SOURCE = "system";
    MOZ_NOSPAM = "1";
  };

  passAsFile = [ "description" ];
  description = builtins.toJSON description;

  installPhase = ''
    NIX_LDFLAGS="''${NIX_LDFLAGS//"-rpath $out/lib"/}"
    for name in $(compgen -v | grep -E '^(${captured})$'); do
      export "$name"
    done
    ${lib.getExe jq} -n \
      --slurpfile description "$descriptionPath" \
      --arg captured '^(${captured})$' \
      '$description[0] + {
        environment: (
          env
          | with_entries(select(.key | test($captured)))
          | with_entries(
              if (.key | startswith("NIX_CFLAGS_COMPILE"))
              then .value |= (split(" ") | map(select(startswith("-frandom-seed=") | not)) | join(" "))
              else .
              end
            )
        )
      }' > "$out"
  '';
}
