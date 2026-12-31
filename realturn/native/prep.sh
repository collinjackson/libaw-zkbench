#!/bin/sh
# Copies awbw-sim-greedy (c0cee5e, MIT) and libaw-arena's bot SDK (9aa63a4) in as plain Rust, with
# the SDK's `ask` answered by a function instead of a WebAssembly import. For measuring only.
#   prep.sh AWBW_SIM_GREEDY LIBAW_ARENA
set -e
out=$(cd "$(dirname "$0")" && pwd)/guest/src; mkdir -p "$out/greedy"
git -C "$1" show c0cee5e1da024dc4442e46a0a0e984fa336302bd:src/lib.rs |
    sed 's/^fn pick(/pub fn pick(/; s/arena_bot::/crate::sdk::/g; s/crate::sdk::bot!(pick);//; s/^#\[cfg(target_arch = "wasm32")\]$//; s/^#\[cfg(test)\]$//; s/^mod tests;$//' > "$out/greedy/mod.rs"
git -C "$1" show c0cee5e1da024dc4442e46a0a0e984fa336302bd:src/tables.rs > "$out/greedy/tables.rs"
git -C "$2" show 9aa63a4dde86cb5f46e51754ffa886aeb7de0b61:bots/sdk/src/lib.rs | awk '
    /^#\[link/ {skip=1} skip && /^}/ {skip=0; next} skip {next}
    /^pub fn raw/ {print "pub fn raw(kind: i32, arg: i32) -> Vec<u8> {\n    crate::ask(kind, arg)\n}"; skip2=1; next}
    skip2 && /^}/ {skip2=0; next} skip2 {next} {print}' | sed '/^\/\/\/ Exports .arena_pick/d; /^#\[no_mangle\]$/d; /^#\[macro_export\]$/,$d' > "$out/sdk.rs"
