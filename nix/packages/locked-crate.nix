{
  lib,
  fetchurl,
}:

let
  locked = (lib.importTOML ../../Cargo.lock).package;

  find =
    name:
    let
      found = builtins.filter (package: package.name == name) locked;
    in
    assert lib.assertMsg (
      builtins.length found == 1
    ) "expected exactly one ${name} in Cargo.lock, found ${toString (builtins.length found)}";
    builtins.head found;
in
name:
{
  package ? find name,
}:
{
  inherit (package) version;
  src = fetchurl {
    name = "${name}-${package.version}.tar.gz";
    url = "https://static.crates.io/crates/${name}/${name}-${package.version}.crate";
    sha256 = package.checksum;
  };
}
