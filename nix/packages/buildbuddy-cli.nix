{
  stdenvNoCC,
  fetchurl,
}:

stdenvNoCC.mkDerivation (finalAttrs: {
  pname = "buildbuddy-cli";
  version = "5.0.512";

  src = fetchurl {
    url = "https://github.com/buildbuddy-io/bazel/releases/download/${finalAttrs.version}/bazel-${finalAttrs.version}-linux-x86_64";
    hash = "sha256-1uQ+M8opxjwNFr1Cv+1txA3IP1SqFJtBvIeTvbUZKjw=";
  };

  dontUnpack = true;
  dontConfigure = true;
  dontBuild = true;
  dontStrip = true;

  installPhase = ''
    runHook preInstall
    install -Dm755 "$src" "$out/bin/bb"
    runHook postInstall
  '';

  meta.mainProgram = "bb";
})
