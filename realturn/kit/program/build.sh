#!/bin/sh
# Rebuilds the proven program and compares its id with IMAGE_ID. Needs Docker, curl and
# cargo-risczero 3.2.0, and ../setup.sh done. --write replaces turn.bin and IMAGE_ID.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../../../.." && pwd)
cd "$root"
if [ ! -d wasmi-fast ]; then
  mkdir wasmi-fast.part
  for c in wasmi wasmi_core; do
    curl -sSfL https://static.crates.io/crates/$c/$c-2.0.6.crate | tar xz -C wasmi-fast.part
    mv wasmi-fast.part/$c-2.0.6 wasmi-fast.part/$c
  done
  (cd wasmi-fast.part && patch -p1 < "$here/../../fast/wasmi.patch")
  mv wasmi-fast.part wasmi-fast
fi
cargo risczero build --manifest-path libaw-zkbench/realturn/kit/program/Cargo.toml | tee /tmp/turn-program.$$
id=$(sed -n 's/.*ImageID: \([0-9a-f]\{64\}\).*/\1/p' /tmp/turn-program.$$)
rm /tmp/turn-program.$$
if [ "${1:-}" = --write ]; then
  cp "$here/target/riscv32im-risc0-zkvm-elf/docker/turn-program.bin" "$here/turn.bin"
  echo "$id" > "$here/IMAGE_ID"
fi
[ "$id" = "$(cat "$here/IMAGE_ID")" ] && echo "the same program: $id" || { echo "another program: $id" >&2; exit 1; }
