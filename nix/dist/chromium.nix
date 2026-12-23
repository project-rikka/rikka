{
  lib,
  stdenv,
  callPackage,
  autoPatchelfHook,
  patchelfUnstable,
  id,
  src,
}:

let
  runtime = callPackage ../chromium-runtime.nix { };
in
stdenv.mkDerivation {
  pname = "rikka-${id}";
  version = "0";
  inherit src;

  nativeBuildInputs = [
    autoPatchelfHook
    patchelfUnstable
  ];

  buildInputs = runtime.linked;

  appendRunpaths = [
    runtime.driverLibraries
  ]
  ++ map (package: "${lib.getLib package}/lib") runtime.dlopened;

  patchelfFlags = [ "--no-clobber-old-sections" ];

  installPhase = ''
    runHook preInstall
    cp -r . "$out"
    runHook postInstall
  '';

  meta = {
    description = "Chromium as an embeddable engine for Rikka";
    homepage = "https://github.com/project-rikka/rikka-chromium";
    license = lib.licenses.bsd3;
    platforms = [ "x86_64-linux" ];
    sourceProvenance = [ lib.sourceTypes.binaryNativeCode ];
  };
}
