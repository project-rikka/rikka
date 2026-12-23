{
  lib,
  stdenv,
  rustPlatform,
  pkg-config,
  zstd,
  toolchain,
}:

let
  source = ../../tools/cargo-rikka;
in
stdenv.mkDerivation {
  pname = "cargo-rikka";
  version = (lib.importTOML (source + "/Cargo.toml")).package.version;

  src = lib.fileset.toSource {
    root = source;
    fileset = lib.fileset.unions [
      (source + "/Cargo.toml")
      (source + "/Cargo.lock")
      (source + "/build.rs")
      (source + "/protos")
      (source + "/src")
      (source + "/tests")
    ];
  };

  cargoDeps = rustPlatform.importCargoLock { lockFile = source + "/Cargo.lock"; };

  nativeBuildInputs = [
    toolchain
    rustPlatform.cargoSetupHook
    pkg-config
  ];

  buildInputs = [ zstd ];

  env.RUSTFLAGS = "-Zunstable-options -Clinker-features=-lld -Clink-self-contained=-linker";

  buildPhase = ''
    runHook preBuild
    cargo build --release --offline --jobs "$NIX_BUILD_CORES"
    runHook postBuild
  '';

  installPhase = ''
    runHook preInstall
    install -D target/release/cargo-rikka "$out/bin/cargo-rikka"
    runHook postInstall
  '';

  meta = {
    description = "Builds, checks and tests Rikka";
    mainProgram = "cargo-rikka";
  };
}
