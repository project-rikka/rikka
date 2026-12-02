{
  lib,
  fetchurl,
}:

let
  locked = (builtins.fromTOML (builtins.readFile ../../third_party/rust/Cargo.lock)).package;
in
name:
let
  found = builtins.filter (package: package.name == name) locked;
  package = builtins.head found;
in
assert lib.assertMsg (
  builtins.length found == 1
) "expected exactly one ${name} in Cargo.lock, found ${toString (builtins.length found)}";
{
  inherit (package) version;
  src = fetchurl {
    name = "${name}-${package.version}.tar.gz";
    url = "https://static.crates.io/crates/${name}/${name}-${package.version}.crate";
    sha256 = package.checksum;
  };
}
