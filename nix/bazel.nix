{
  callPackage,
  lib,
  stdenv,
  glibc,
  buildEnv,
  dockerTools,
  writeText,
  jq,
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
  env,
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
    paths = [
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

  description = {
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
    icon_fonts = env.shipped.RIKKA_ICON_FONTS;
    icon_listings = env.shipped.RIKKA_ICON_LISTINGS;
    grammars = env.shipped.RIKKA_GRAMMARS;
  };

  toolchain = stdenv.mkDerivation {
    name = "rikka-bazel-toolchain.json";
    dontUnpack = true;
    dontConfigure = true;
    dontBuild = true;
    dontFixup = true;
    nativeBuildInputs = env.nativeBuildInputs ++ [ jq ];
    inherit (env) buildInputs;
    passAsFile = [ "description" ];
    description = builtins.toJSON description;
    installPhase = ''
      jq \
        --arg pkg_config_path "$PKG_CONFIG_PATH" \
        --arg cflags "$NIX_CFLAGS_COMPILE" \
        '. + {
          pkg_config_path: $pkg_config_path,
          cflags: ($cflags | split(" ") | map(select(startswith("-frandom-seed=") | not)) | join(" "))
        }' \
        "$descriptionPath" > "$out"
    '';
  };

  cross = writeText "rikka-bazel-cross.json" (
    builtins.toJSON {
      rust_cross = "${env.crossToolchain}";
      musl = compiler env.musl // {
        target = env.muslTarget;
      };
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
    }
  );

  languages = writeText "rikka-bazel-languages.json" (
    builtins.toJSON {
      language_path = "${languageTools}/bin";
      go = "${env.bindings.go}/share/go";
      java_home = "${env.bindings.jdk}/lib/openjdk";
      python = "${env.bindings.python}/bin/python3";
      dotnet = "${env.bindings.dotnet}/share/dotnet";
      node = "${env.website.node}/bin/node";
      website_modules = "${env.website.modules}/node_modules";
    }
  );

  local = writeText "rikka-bazel-local.json" (
    builtins.toJSON {
      minecraft_library_path = lib.makeLibraryPath env.minecraftLibraries;
      minecraft_runtime = env.shipped.RIKKA_MINECRAFT;
      hrtf = env.shipped.RIKKA_HRTF;
      rust_analyzer = "${env.analyzerToolchain}";
    }
  );

  gecko = callPackage ./gecko-toolchain.nix { };

  graphics = writeText "rikka-bazel-graphics.json" (
    builtins.toJSON {
      mesa = env.shipped.RIKKA_MESA;
      lavapipe = "${env.shipped.RIKKA_MESA}/share/vulkan/icd.d/lvp_icd.x86_64.json";
      gecko_runtime = "${gecko.runtime}";
    }
  );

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
      ln -s ${glibc}/lib/ld-linux-x86-64.so.2 lib64/ld-linux-x86-64.so.2
    '';
  };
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

  environment = {
    RIKKA_BAZEL_TOOLCHAIN = "${toolchain}";
    RIKKA_BAZEL_CROSS = "${cross}";
    RIKKA_BAZEL_LANGUAGES = "${languages}";
    RIKKA_BAZEL_LOCAL = "${local}";
    RIKKA_BAZEL_GRAPHICS = "${graphics}";
    RIKKA_BAZEL_GECKO = "${gecko}";
    RIKKA_RBE_IMAGE = "${registry}:${image.imageTag}";
    RIKKA_RBE_CROSS_IMAGE = "${registry}:${crossImage.imageTag}";
    RIKKA_RBE_LANGUAGES_IMAGE = "${registry}:${languagesImage.imageTag}";
    RIKKA_RBE_GRAPHICS_IMAGE = "${registry}:${graphicsImage.imageTag}";
    RIKKA_RBE_GECKO_IMAGE = "${registry}:${geckoImage.imageTag}";
  };
}
