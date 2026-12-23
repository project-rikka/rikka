{
  stdenv,
  callPackage,
  pkg-config,
  rust-bindgen,
  pipewire,
}:

let
  crate = callPackage ./locked-crate.nix { };
  spa = crate "libspa-sys" { };
  pw = crate "pipewire-sys" { };
in
stdenv.mkDerivation {
  pname = "rikka-pipewire-bindings";
  version = "${spa.version}-${pw.version}";

  srcs = [
    spa.src
    pw.src
  ];
  sourceRoot = ".";

  nativeBuildInputs = [
    pkg-config
    rust-bindgen
  ];
  buildInputs = [ pipewire ];

  buildPhase = ''
    runHook preBuild
    spa=libspa-sys-${spa.version}
    pw=pipewire-sys-${pw.version}
    read -ra includes < <(pkg-config --cflags-only-I libspa-0.2 libpipewire-0.3)
    mkdir -p fallback out/libspa-sys out/pipewire-sys

    bindgen $spa/wrapper.h \
      --experimental \
      --allowlist-function 'spa_.*' \
      --allowlist-type 'spa_.*' \
      --allowlist-var 'SPA_.*' \
      --blocklist-var 'SPA_AUDIO_LAYOUT_.*' \
      --blocklist-function spa_meta_bitmap_is_valid \
      --blocklist-function spa_meta_cursor_is_valid \
      --no-prepend-enum-name \
      --with-derive-eq \
      --clang-macro-fallback \
      --clang-macro-fallback-build-dir fallback \
      --wrap-static-fns \
      --wrap-static-fns-suffix _libspa_rs \
      --wrap-static-fns-path static_fns \
      --output out/libspa-sys/bindings.rs \
      -- "''${includes[@]}"

    objects=()
    for source in $spa/src/type-info.c $spa/src/command.c $spa/src/node-command.c $spa/src/meta.c static_fns.c; do
      object=$(basename $source .c).o
      $CC -c -O2 -fPIC -ffunction-sections -fdata-sections -DFEATURE_0_3_65=1 \
        -I$spa "''${includes[@]}" $source -o $object
      objects+=($object)
    done
    $AR rcs out/libspa-sys/liblibspa-rs-reexports.a "''${objects[@]}"
    printf '%s\n' static=libspa-rs-reexports pipewire-0.3 > out/libspa-sys/links

    bindgen $pw/wrapper.h \
      --allowlist-function 'pw_.*' \
      --allowlist-type 'pw_.*' \
      --allowlist-var 'pw_.*' \
      --allowlist-var 'PW_.*' \
      --blocklist-function 'spa_.*' \
      --blocklist-type 'spa_.*' \
      --blocklist-item 'spa_.*' \
      --raw-line 'use spa_sys::*;' \
      --clang-macro-fallback \
      --clang-macro-fallback-build-dir fallback \
      --output out/pipewire-sys/bindings.rs \
      -- "''${includes[@]}"
    printf '%s\n' pipewire-0.3 > out/pipewire-sys/links
    runHook postBuild
  '';

  installPhase = ''
    runHook preInstall
    cp -r out $out
    runHook postInstall
  '';

  dontFixup = true;
}
