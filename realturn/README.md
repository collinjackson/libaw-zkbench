# A proof of one turn of a real Arena game

`awbw-sim-greedy` (an open-source bot, 66 KB of WebAssembly) played seat 1 of public Arena game
9000001841. This directory proves its day-10 turn with [RISC Zero](https://risczero.com) 3.2.0:
17 actions, 4 of them attacks and 7 captures. The proof is `results/turn18.proof`.

## What it proves

The program with image id `IMAGE_ID` (source: `guest/` and `crates/turn/src/real.rs`) ran to the
end and output this journal:

- the SHA-256 of the bot's module (or a salted hash, with a hidden module);
- the SHA-256 of the position at the start of the turn, of the view the bot first saw, and of the
  position after the turn (a position is libaw's `State` in postcard);
- the state of the game's dice before and after;
- every action, and the number of strikes.

So that module, given that position and those dice under the Arena's fuel limits, picked those
actions, and libaw's rules lead from the first position to the last.

## What it doesn't prove

- That the game was played, or that the position and dice are the game's. `verify-turn` checks
  that against the public record, and gets the dice by replaying the game from its public seed.
  For an open bot that replay already settles everything, faster than any proof. The proof is
  for when the module can't be shown.
- That libaw's rules are AWBW's (its replay checker covers that), or that the interpreter is
  wasmtime, which the Arena runs. The guest runs wasmi, with its own fuel count. Both pick the
  same action at all 604 decisions of this game (`crates/realturn/tests/referee.rs`).
- Who wrote the bot, or that its author played it.
- Anything if RISC Zero is broken. Versions up to 3.1.0 had three bugs that let anyone forge a
  proof ([GHSA-2hwm-f3w3-mqh4](https://github.com/risc0/risc0/security/advisories/GHSA-2hwm-f3w3-mqh4)
  and the two it names), fixed in 3.2.0.
- With a hidden module: that its secrecy is proven. RISC Zero's
  [security model](https://dev.risczero.com/api/security-model) targets zero-knowledge but says
  there is no written proof of it. Whoever runs the prover sees the module.

## Verify it

Needs Rust, no GPU and no prover. Check out `libaw`, `libaw-arena` and `libaw-zkbench` side by
side (commits in `results/VERSIONS`), then:

    cd libaw-zkbench/realturn/verifier && cargo build --release && cd ../..
    curl -L -o greedy.wasm https://github.com/collinjackson/awbw-sim-greedy/releases/download/v2-teams/awbw-sim-greedy.wasm
    realturn/verifier/target/release/verify-turn realturn/results/turn18.proof \
        realturn/results/game-9000001841.json 18 17848705880036143372 greedy.wasm \
        ../libaw-arena/seasons/0/modules/a23d82974854b4a937eda16153766666642b1e8cb134c7192c0f160dd1aeaa94.wasm --tamper

`--tamper` also changes an action, the module, the position, the proof and the program id, and
checks that each is refused. The seed is in libaw-arena's `seasons/0/results.json`.

To check that `IMAGE_ID` is this source, build the guest (Docker) from the directory that holds
the three checkouts: `cargo risczero build --manifest-path libaw-zkbench/realturn/guest/Cargo.toml`
(cargo-risczero 3.2.0).

## Prove it

    cd realturn/prover && cargo build --release --features cuda   # or without, on the CPU
    target/release/real-turn-prover prove ../real-turn.bin INPUT.bin OUT.proof

`realturn GAME SEED SEAT1.wasm SEAT2.wasm --input K INPUT.bin` (`crates/realturn`) writes turn K's
input. The prover links LGPL-3.0 `malachite`; the verifier and guest don't.

## Other directories

- `native/`: the same turn with Greedy compiled to RISC-V, to measure what the interpreter costs.
- `jit-test/`: whether a guest can run code it wrote to its own memory (it can).
- `binary-jolt/`: the same program as an RV64IM guest for Binary Jolt, and a patch to its driver.
- `whiteout/`: a hidden module on Jolt's unmerged Whiteout branch. Experimental.
