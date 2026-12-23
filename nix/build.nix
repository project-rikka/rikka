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
  bubblewrap,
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

  chromiumRuntime = callPackage ./chromium-runtime.nix { };

  graphicsDescription = {
    inherit (env.shipped) mesa;
    lavapipe = "${env.shipped.mesa}/share/vulkan/icd.d/lvp_icd.x86_64.json";
    chromium_interpreter = chromiumRuntime.interpreter;
    chromium_runpath = chromiumRuntime.runpath;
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

  graphicsImage = rbeImage {
    paths = tools;
    environment = [
      "RIKKA_BAZEL_TOOLCHAIN=${toolchain}"
      "RIKKA_BAZEL_GRAPHICS=${graphics}"
    ];
  };

  sandbox = {
    bwrap = lib.getExe bubblewrap;
    accounts = "${runCommandLocal "rikka-build-accounts" { } ''
      cp -rL ${dockerTools.fakeNss}/etc $out
      chmod u+w $out
      echo "127.0.0.1 localhost" > $out/hosts
      echo "::1 localhost" >> $out/hosts
    ''}";
  };

  bundle = name: paths: writeText "rikka-build-${name}.json" (builtins.toJSON paths);

  reference = image: "${registry}:${image.imageTag}";

  pointer = name: target: runCommandLocal "rikka-shipped-${name}" { } "ln -s ${target} $out";
in
rec {
  cargo-rikka = callPackage ./packages/cargo-rikka.nix { inherit (env) toolchain; };

  inherit
    toolchain
    image
    crossImage
    graphicsImage
    ;

  description =
    core
    // crossDescription
    // graphicsDescription
    // {
      inherit (env.shipped) hrtf;
      inherit (sandbox) bwrap accounts;
      image = reference image;
      cross_image = reference crossImage;
      graphics_image = reference graphicsImage;
    };

  descriptionFile = writeText "rikka-build.json" (
    builtins.unsafeDiscardStringContext (builtins.toJSON description)
  );

  bundles = {
    host = bundle "host" [
      core.bash
      core.rust
    ];
    core = toolchain;
    inherit cross graphics;
    sandbox = bundle "sandbox" sandbox;
    hrtf = bundle "hrtf" env.shipped.hrtf;
    programs = bundle "programs" {
      inherit (env.shipped)
        grammars
        hrtf
        icon-fonts
        mesa
        ;
    };
  };

  shipped = lib.mapAttrs pointer (
    env.shipped
    // {
      chromium-runtime = writeText "rikka-chromium-runtime" chromiumRuntime.runpath;
    }
  );
}
