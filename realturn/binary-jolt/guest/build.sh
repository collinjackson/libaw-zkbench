#!/usr/bin/env bash
# Builds the guest ELF: build.sh OUT.elf (Rust 1.99.1 with rust-src, as Binary Jolt pins).
set -euo pipefail
here=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
cd "$here"
RUSTC_BOOTSTRAP=1 RUSTFLAGS="-C panic=abort -C target-feature=+m,-a,-c,-zca,-zaamo,-zalrsc,-f,-d,-zicsr -C passes=lower-atomic -C relocation-model=static -C code-model=medium -C link-arg=-T$here/link.ld -C link-arg=--no-relax -C link-arg=--nmagic" \
    cargo +1.99.1 build --release --target riscv64imac-unknown-none-elf \
    -Zbuild-std=core,alloc -Zbuild-std-features=compiler-builtins-mem
cp target/riscv64imac-unknown-none-elf/release/real-turn-rv64 "$1"
