{
  lib,
  callPackage,
  closureInfo,
  glibc,
  patchelf,
  runCommand,
}:

let
  ffmpeg = callPackage ../packages/ffmpeg.nix { };

  iconFonts = callPackage ./icon-fonts.nix { };

  runtime = callPackage ./minecraft-runtime.nix { };

  runtimeLibraries = "${runtime}/lib/rikka-minecraft/lib";

  closure = closureInfo { rootPaths = [ (lib.getLib ffmpeg) ]; };
in
runCommand "rikka-client-natives"
  {
    nativeBuildInputs = [ patchelf ];
  }
  ''
    natives="$out/natives"
    mkdir -p "$natives/lib" "$natives/share/rikka" "$natives/licenses/ffmpeg"
    ln -s ${runtimeLibraries} "$out/runtime"

    provided() {
      [ -e "${lib.getLib glibc}/lib/$1" ] || [ -e "${runtimeLibraries}/$1" ]
    }

    located() {
      while IFS= read -r path; do
        if [ -e "$path/lib/$1" ]; then
          echo "$path/lib/$1"
          return 0
        fi
      done < ${closure}/store-paths
      return 1
    }

    queue=()
    for file in ${lib.getLib ffmpeg}/lib/lib*.so.*; do
      [ -L "$file" ] && continue
      queue+=("$(patchelf --print-soname "$file")")
    done

    declare -A seen
    while [ "''${#queue[@]}" -gt 0 ]; do
      soname="''${queue[0]}"
      queue=("''${queue[@]:1}")
      [ -n "''${seen[$soname]:-}" ] && continue
      seen[$soname]=1
      provided "$soname" && continue
      source=$(located "$soname") || { echo "no package in FFmpeg's closure provides $soname" >&2; exit 1; }
      cp -L "$source" "$natives/lib/$soname"
      chmod u+w "$natives/lib/$soname"
      patchelf --set-rpath '$ORIGIN' "$natives/lib/$soname"
      echo "$soname $(readlink -f "$source")" >> "$natives/licenses/vendored.txt"
      while IFS= read -r needed; do
        queue+=("$needed")
      done < <(patchelf --print-needed "$natives/lib/$soname")
    done
    sort -o "$natives/licenses/vendored.txt" "$natives/licenses/vendored.txt"

    cp ${ffmpeg.src}/LICENSE.md ${ffmpeg.src}/COPYING.* "$natives/licenses/ffmpeg/"
    cp -r ${iconFonts}/share/rikka/fonts "$natives/share/rikka/fonts"
  ''
