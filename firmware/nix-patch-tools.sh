#!/usr/bin/env bash
# Patch ONLY explicitly named, downloaded tool directories, never /nix/store.
# Run inside devenv; its LD_LIBRARY_PATH supplies libstdc++ and libz.
set -euo pipefail
if (($# == 0)); then echo 'Usage: nix-patch-tools.sh downloaded-tool-directory ...' >&2; exit 1; fi
loader=$(cat "$NIX_CC/nix-support/dynamic-linker")
for directory in "$@"; do
    case $(realpath "$directory") in /nix/store/*) echo 'Refusing to modify /nix/store' >&2; exit 1;; esac
    while IFS= read -r -d '' executable; do
        if patchelf --print-interpreter "$executable" >/dev/null 2>&1; then
            patchelf --set-interpreter "$loader" "$executable"
        fi
    done < <(find "$directory" -type f -perm -u+x -print0)
done
