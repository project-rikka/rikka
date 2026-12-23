#!/usr/bin/env bash
# Unpacks the released engine into `launcher/engine`, points its ELF files at the store's loader and
# libraries, and puts `launcher/chrome` beside it, so development runs and tests start the very
# build that ships.
set -euo pipefail

archive=$1 patchelf=$2 interpreter=$3 runpath=$4 bash=$5
out="$PWD/launcher"
mkdir -p "$out/engine"
tar --extract --zstd --file "$archive" --directory "$out/engine" --strip-components 1
chmod -R u+w "$out/engine"

elf_magic=7f454c46
find "$out/engine" -type f -print0 | while IFS= read -r -d '' file; do
    [ "$(head -c 4 "$file" | od -An -tx1 | tr -d ' \n')" = "$elf_magic" ] || continue
    if "$patchelf" --print-interpreter "$file" >/dev/null 2>&1; then
        "$patchelf" --no-clobber-old-sections --set-interpreter "$interpreter" --set-rpath "$runpath" "$file"
    else
        "$patchelf" --no-clobber-old-sections --set-rpath "$runpath" "$file"
    fi
done

cat >"$out/chrome" <<EOF
#!$bash
# Chromium refuses to start as root with its sandbox, and test executors run as root.
[ "\$EUID" != 0 ] || set -- --no-sandbox "\$@"
exec "\${0%/*}/engine/chrome" "\$@"
EOF
chmod +x "$out/chrome"
