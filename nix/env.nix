{
  lib,
  addDriverRunpath,
  callPackage,
  pkgsCross,
  rust-bin,
  stdenv,
  symlinkJoin,
  writeText,
  mold-unwrapped,
  pkg-config,
  wayland-scanner,
  mesa,
  shader-slang,
  dbus,
  gitMinimal,
  libsecret,
  nixfmt,
  shared-mime-info,
  xwayland,
  go,
  jdk25,
  python3,
  dotnet-sdk_10,
  nodejs,
  importNpmLock,
}:

let
  muslPkgs = pkgsCross.musl64;

  windowsPkgs = pkgsCross.mingw-ucrt-x86_64;

  runtime = callPackage ./dist/runtime.nix { };
in
rec {
  inherit (runtime) dlopened;

  runpath = lib.concatStringsSep ":" [
    (lib.makeLibraryPath (dlopened ++ [ stdenv.cc.cc.lib ]))
    "${addDriverRunpath.driverLink}/lib"
    (lib.makeLibraryPath (lib.subtractLists dlopened buildInputs))
  ];

  mold = mold-unwrapped;

  muslTarget = muslPkgs.stdenv.hostPlatform.rust.rustcTarget;

  musl = muslPkgs.stdenv.cc;

  windowsTarget = "x86_64-pc-windows-gnullvm";

  windows = callPackage ./packages/llvm-mingw.nix { };

  windowsSpirvToolsOptimizer =
    let
      exports = writeText "SPIRV-Tools-opt.def" ''
        EXPORTS
        spvBinaryDestroy
        spvOptimizerCreate
        spvOptimizerDestroy
        spvOptimizerOptionsCreate
        spvOptimizerOptionsDestroy
        spvOptimizerOptionsSetRunValidator
        spvOptimizerRegisterPassesFromFlags
        spvOptimizerRun
      '';
      archives = "${windowsPkgs.spirv-tools.lib}/lib";
    in
    windowsPkgs.runCommandCC "SPIRV-Tools-opt" { } ''
      mkdir -p $out/bin
      $CXX -shared -static -s -o $out/bin/SPIRV-Tools-opt.dll ${exports} \
        ${archives}/libSPIRV-Tools-opt.a ${archives}/libSPIRV-Tools.a
    '';

  windowsRuntime = callPackage ./dist/windows-runtime.nix {
    inherit (windowsPkgs) spirv-tools;
    spirv-tools-optimizer = windowsSpirvToolsOptimizer;
  };

  windowsOpus = windowsPkgs.libopus.overrideAttrs (previous: {
    mesonFlags = previous.mesonFlags ++ [ (lib.mesonOption "default_library" "static") ];
  });

  rustPinned = (lib.importTOML ../rust-toolchain.toml).toolchain;

  rustRelease = rust-bin.nightly.${lib.removePrefix "nightly-" rustPinned.channel};

  rustAggregate =
    extensions:
    (rust-bin.fromRustupToolchainFile ../rust-toolchain.toml).override {
      extensions = rustPinned.components ++ extensions;
    };

  toolchain = callPackage ./packages/rust-toolchain.nix { aggregate = rustAggregate [ ]; };

  crossToolchain = symlinkJoin {
    name = "rikka-rust-cross-${toolchain.version}";
    paths = [
      toolchain
    ]
    ++ map (target: rustRelease._components.${target}.rust-std) [
      muslTarget
      windowsTarget
    ];
  };

  analyzerToolchain = rustAggregate [
    "rust-analyzer"
    "rust-src"
  ];

  rustBindings = callPackage ./packages/pipewire-bindings.nix { };

  nativeBuildInputs = [
    pkg-config
    wayland-scanner
  ];

  buildInputs = runtime.linked;

  slangc = lib.getExe' shader-slang "slangc";

  iconFonts = callPackage ./dist/icon-fonts.nix { };

  grammars = callPackage ./packages/grammars.nix { };

  discordKrisp = callPackage ./packages/discord-krisp.nix { };

  hrtf = callPackage ./packages/hrtf.nix { };

  minecraftRuntime = callPackage ./dist/minecraft-runtime.nix { };

  shipped = {
    RIKKA_ICON_FONTS = "${iconFonts}/share/rikka/fonts";
    RIKKA_ICON_LISTINGS = "${iconFonts}/share/rikka/listings";
    RIKKA_GRAMMARS = "${grammars}/lib/rikka/grammars";
    RIKKA_HRTF = "${hrtf}/share/rikka/hrtf";
    RIKKA_MESA = "${mesa}";
    RIKKA_MINECRAFT = "${minecraftRuntime}/lib/rikka-minecraft";
  };

  runtimeTools = [
    dbus
    gitMinimal
    libsecret
    nixfmt
    shared-mime-info
    (xwayland.override { libdecor = null; })
  ];

  bindings = {
    inherit go;
    jdk = jdk25;
    python = python3.withPackages (packages: [ packages.mypy ]);
    dotnet = dotnet-sdk_10;
  };

  bindingTools = builtins.attrValues bindings;

  website = {
    node = nodejs;
    modules = importNpmLock.buildNodeModules {
      package = lib.importJSON ../website/package.json;
      packageLock = lib.importJSON ../website/package-lock.json;
      inherit nodejs;
    };
  };

  websiteTools = [ website.node ];

  minecraftLibraries = minecraftRuntime.libraries;
}
