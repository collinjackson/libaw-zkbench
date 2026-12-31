#!/bin/sh
# Adds the guest and the test to a checkout of a16z/jolt at the pinned commit. Usage: setup.sh JOLT
# Layout: JOLT, libaw-zkbench, libaw-arena and libaw side by side.
set -e
here=$(cd "$(dirname "$0")" && pwd); cd "$1"
[ "$(git rev-parse HEAD)" = 513c3ebf4e7a5e4f6ff832bcf446b55a6516b21f ]
mkdir -p examples/real-turn; cp -R "$here/guest" examples/real-turn/
cp "$here/real_turn_zk.rs" crates/jolt-prover/tests/
sed -i.bak 's|^  "examples/sha2-chain/guest",|&\n  "examples/real-turn/guest",|' Cargo.toml
printf '\n[patch."https://github.com/collinjackson/libaw"]\nlibaw = { path = "../libaw/crates/engine" }\n' >> Cargo.toml
