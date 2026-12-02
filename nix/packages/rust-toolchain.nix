{
  lib,
  runCommand,
  patchelf,
  aggregate,
}:

let
  components = aggregate.paths;
in
runCommand "rikka-rust-${aggregate.version}"
  {
    nativeBuildInputs = [ patchelf ];
    disallowedReferences = [ aggregate ] ++ components;
    inherit (aggregate) version;
  }
  ''
    cp -rL ${aggregate} $out
    chmod -R u+w $out
    rm -rf $out/nix-support $out/share/doc $out/share/man $out/etc $out/libexec
    rm -rf $out/lib/rustlib/*/bin
    rm -f $out/bin/rust-gdb* $out/bin/rust-lldb

    owned="${lib.concatStringsSep " " ([ "${aggregate}" ] ++ components)}"
    find $out -type f | while read -r file; do
      rpath=$(patchelf --print-rpath "$file" 2>/dev/null) || continue
      kept="$out/lib"
      for entry in ''${rpath//:/ }; do
        foreign=1
        for prefix in $owned; do
          case $entry in "$prefix"*) foreign= ;; esac
        done
        if [ -n "$foreign" ]; then
          kept="$kept:$entry"
        fi
      done
      patchelf --set-rpath "$kept" "$file"
    done
  ''
