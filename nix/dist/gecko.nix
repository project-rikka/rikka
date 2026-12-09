{
  lib,
  stdenv,
  callPackage,
  autoPatchelfHook,
  patchelfUnstable,
  wrapGAppsHook3,
  adwaita-icon-theme,
  id,
  src,
}:

let
  runtime = callPackage ../gecko-runtime.nix { };
in
stdenv.mkDerivation {
  pname = "rikka-${id}";
  version = "0";
  inherit src;

  nativeBuildInputs = [
    autoPatchelfHook
    patchelfUnstable
    wrapGAppsHook3
  ];

  buildInputs = [ adwaita-icon-theme ] ++ runtime.linked;

  appendRunpaths = [
    runtime.driverLibraries
  ]
  ++ map (package: "${lib.getLib package}/lib") runtime.dlopened;

  patchelfFlags = [ "--no-clobber-old-sections" ];

  dontWrapGApps = true;

  installPhase = ''
    runHook preInstall
    cp -r . "$out"
    runHook postInstall
  '';

  postFixup = ''
    wrapGApp "$out/rikka-gecko"
  '';

  meta = {
    description = "Gecko as an embeddable engine for Rikka";
    homepage = "https://github.com/project-rikka/rikka/tree/main/engine/gecko";
    license = lib.licenses.mpl20;
    platforms = [ "x86_64-linux" ];
    sourceProvenance = [ lib.sourceTypes.binaryNativeCode ];
  };
}
