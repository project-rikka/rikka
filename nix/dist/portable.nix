{ lib, requireFile }:

let
  cache = import ./cache.nix;
in
{ artifact, meta }:
requireFile {
  inherit (artifact) name hash;
  hashMode = "recursive";
  message = ''
    ${artifact.name} is published only in Rikka's binary cache. Build with it as a substituter:

      --option extra-substituters ${cache.substituter} --option extra-trusted-public-keys ${cache.publicKey}
  '';
  meta = {
    platforms = [ "x86_64-linux" ];
    sourceProvenance = [ lib.sourceTypes.binaryNativeCode ];
  }
  // meta;
}
