#!/usr/bin/env bash
# Copies the portable engine and points its ELF files at the store's loader and libraries, so
# development runs and tests start the very build that ships.
set -euo pipefail

patchelf=$1
interpreter=$2
runpath=$3
engine=$4
out=$5

cp -R "$engine/." "$out"
chmod -R u+w "$out"

elf_magic=7f454c46
find "$out" -type f -print0 | while IFS= read -r -d '' file; do
    [ "$(head -c 4 "$file" | od -An -tx1 | tr -d ' \n')" = "$elf_magic" ] || continue
    if "$patchelf" --print-interpreter "$file" > /dev/null 2>&1; then
        "$patchelf" --no-clobber-old-sections --set-interpreter "$interpreter" --set-rpath "$runpath" "$file"
    else
        "$patchelf" --no-clobber-old-sections --set-rpath "$runpath" "$file"
    fi
done
