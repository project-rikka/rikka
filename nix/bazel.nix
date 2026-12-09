{
  callPackage,
  lib,
  stdenv,
  buildEnv,
  dockerTools,
  writeText,
  runCommandLocal,
  bashNonInteractive,
  coreutils,
  diffutils,
  findutils,
  gawk,
  gnugrep,
  gnumake,
  gnused,
  gnutar,
  gzip,
  bzip2,
  xz,
  zstd,
  rikka-fonts-conf,
  shared-mime-info,
  cacert,
  patchelfUnstable,
  env,
  geckoPkgs,
}:

let
  registry = "ghcr.io/project-rikka/rikka-rbe";

  coreTools = [
    bashNonInteractive
    coreutils
    diffutils
    findutils
    gawk
    gnugrep
    gnumake
    gnused
    gnutar
    gzip
    bzip2
    xz
    zstd
    stdenv.cc
    env.toolchain
  ]
  ++ env.nativeBuildInputs
  ++ env.runtimeTools;

  toolEnv =
    name: paths:
    buildEnv {
      inherit name paths;
      pathsToLink = [ "/bin" ];
    };

  tools = toolEnv "rikka-bazel-tools" coreTools;

  languageTools = toolEnv "rikka-bazel-language-tools" (
    coreTools ++ env.bindingTools ++ env.websiteTools
  );

  geckoTools = buildEnv {
    name = "rikka-bazel-gecko-tools";
    paths = with geckoPkgs; [
      bashNonInteractive
      coreutils
      stdenv.cc.cc.lib
    ];
    pathsToLink = [
      "/bin"
      "/lib"
    ];
  };

  compiler =
    cc:
    let
      bintools = cc.bintools;
    in
    {
      cc = "${cc}/bin/${cc.targetPrefix}gcc";
      cpp = "${cc}/bin/${cc.targetPrefix}cpp";
      ar = "${bintools}/bin/${cc.targetPrefix}ar";
      nm = "${bintools}/bin/${cc.targetPrefix}nm";
      objcopy = "${bintools}/bin/${cc.targetPrefix}objcopy";
      objdump = "${bintools}/bin/${cc.targetPrefix}objdump";
      strip = "${bintools}/bin/${cc.targetPrefix}strip";
      ld = "${bintools}/bin/${cc.targetPrefix}ld";
    };

  developmentEntry =
    package:
    let
      development = lib.getDev package;
    in
    {
      key = development.outPath;
      package = development;
    };

  developmentClosure =
    packages:
    map (entry: entry.package) (
      builtins.genericClosure {
        startSet = map developmentEntry packages;
        operator =
          entry:
          map developmentEntry (lib.filter lib.isDerivation (entry.package.propagatedBuildInputs or [ ]));
      }
    );

  core = {
    bash = lib.getExe bashNonInteractive;
    path = "${tools}/bin";
    rust = "${env.toolchain}";
    rust_bindings = "${env.rustBindings}";
    mold = "${env.mold}/bin";
    gnu = compiler stdenv.cc;
    runpath = env.runpath;
    library_path = lib.makeLibraryPath env.buildInputs;
    slangc = env.slangc;
    fontconfig_file = "${rikka-fonts-conf}";
    xdg_data_dirs = "${shared-mime-info}/share";
    ssl_cert_file = "${cacert}/etc/ssl/certs/ca-bundle.crt";
    discord_krisp = "${env.discordKrisp}/lib/discord_krisp";
    icon_fonts = env.shipped.icon-fonts;
    icon_listings = env.shipped.icon-listings;
    inherit (env.shipped) grammars;
    pkg_config_path = lib.concatMapStringsSep ":" (
      package: "${package}/lib/pkgconfig:${package}/share/pkgconfig"
    ) (developmentClosure (env.nativeBuildInputs ++ env.buildInputs));
    cflags = lib.concatMapStringsSep " " (package: "-isystem ${package}/include") (
      developmentClosure env.buildInputs
    );
  };

  toolchain = writeText "rikka-bazel-toolchain.json" (builtins.toJSON core);

  crossDescription = {
    rust_cross = "${env.crossToolchain}";
    windows =
      let
        prefix = "${env.windows}/bin/x86_64-w64-mingw32-";
      in
      {
        target = env.windowsTarget;
        cc = "${prefix}clang";
        cpp = "${prefix}clang";
        ar = "${prefix}ar";
        nm = "${prefix}nm";
        objcopy = "${prefix}objcopy";
        objdump = "${prefix}objdump";
        strip = "${prefix}strip";
        ld = "${prefix}ld";
        dlltool = "${prefix}dlltool";
        windres = "${prefix}windres";
        sysroot = "${env.windows}/x86_64-w64-mingw32";
        opus = "${env.windowsOpus}/lib";
      };
    windows_runtime = "${env.windowsRuntime}";
  };

  cross = writeText "rikka-bazel-cross.json" (builtins.toJSON crossDescription);

  languagesDescription = {
    language_path = "${languageTools}/bin";
    go = "${env.bindings.go}/share/go";
    java_home = "${env.bindings.jdk}/lib/openjdk";
    python = "${env.bindings.python}/bin/python3";
    dotnet = "${env.bindings.dotnet}/share/dotnet";
    node = "${env.website.node}/bin/node";
    website_modules = "${env.website.modules}/node_modules";
  };

  languages = writeText "rikka-bazel-languages.json" (builtins.toJSON languagesDescription);

  minecraftDescription = {
    minecraft_library_path = lib.makeLibraryPath env.minecraftLibraries;
    minecraft_runtime = env.shipped.minecraft;
  };

  minecraft = writeText "rikka-bazel-minecraft.json" (builtins.toJSON minecraftDescription);

  gecko = geckoPkgs.callPackage ./gecko-toolchain.nix { };

  geckoRuntime = callPackage ./gecko-runtime.nix { };

  graphicsDescription = {
    inherit (env.shipped) mesa;
    lavapipe = "${env.shipped.mesa}/share/vulkan/icd.d/lvp_icd.x86_64.json";
    gecko_runtime = "${geckoRuntime.json}";
    patchelf = lib.getExe patchelfUnstable;
  };

  graphics = writeText "rikka-bazel-graphics.json" (builtins.toJSON graphicsDescription);

  rbeImage =
    {
      paths,
      environment,
      root ? "",
    }:
    dockerTools.streamLayeredImage {
      name = registry;
      contents = [
        paths
        dockerTools.fakeNss
      ];
      extraCommands = ''
        mkdir -m 1777 tmp
        mkdir -p usr/bin
        ln -s ../../bin/env usr/bin/env
      ''
      + root;
      config.Labels."org.opencontainers.image.source" = "https://github.com/project-rikka/rikka";
      config.Env = [ "PATH=/bin" ] ++ environment;
      maxLayers = 120;
    };

  image = rbeImage {
    paths = tools;
    environment = [ "RIKKA_BAZEL_TOOLCHAIN=${toolchain}" ];
  };

  crossImage = rbeImage {
    paths = tools;
    environment = [
      "RIKKA_BAZEL_TOOLCHAIN=${toolchain}"
      "RIKKA_BAZEL_CROSS=${cross}"
    ];
  };

  languagesImage = rbeImage {
    paths = languageTools;
    environment = [
      "RIKKA_BAZEL_TOOLCHAIN=${toolchain}"
      "RIKKA_BAZEL_LANGUAGES=${languages}"
    ];
  };

  graphicsImage = rbeImage {
    paths = tools;
    environment = [
      "RIKKA_BAZEL_TOOLCHAIN=${toolchain}"
      "RIKKA_BAZEL_GRAPHICS=${graphics}"
    ];
  };

  geckoImage = rbeImage {
    paths = geckoTools;
    environment = [ "RIKKA_BAZEL_GECKO=${gecko}" ];
    root = ''
      mkdir -p lib64
      ln -s ${geckoPkgs.glibc}/lib/ld-linux-x86-64.so.2 lib64/ld-linux-x86-64.so.2
    '';
  };
  reference = image: "${registry}:${image.imageTag}";

  pointer = name: target: runCommandLocal "rikka-shipped-${name}" { } "ln -s ${target} $out";
in
{
  inherit
    toolchain
    image
    crossImage
    languagesImage
    graphicsImage
    geckoImage
    ;

  description =
    core
    // crossDescription
    // languagesDescription
    // minecraftDescription
    // graphicsDescription
    // {
      rust_analyzer = "${env.analyzerToolchain}";
      inherit (env.shipped) hrtf;
      gecko_toolchain = "${gecko}";
      gecko_python = gecko.python;
      gecko_interpreter = geckoRuntime.description.interpreter;
      gecko_runpath = geckoRuntime.description.runpath;
      gecko_runtime_environment = geckoRuntime.description.environment;
      image = reference image;
      cross_image = reference crossImage;
      languages_image = reference languagesImage;
      graphics_image = reference graphicsImage;
      gecko_image = reference geckoImage;
    };

  bundles = {
    host = writeText "rikka-bazel-host.json" (
      builtins.toJSON [
        core.bash
        core.rust
      ]
    );
    core = toolchain;
    inherit
      cross
      languages
      minecraft
      graphics
      gecko
      ;
    analyzer = env.analyzerToolchain;
  };

  shipped = lib.mapAttrs pointer (env.shipped // { gecko-runtime = geckoRuntime.json; });
}
