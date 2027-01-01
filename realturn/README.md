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

So that module, given that position and those dice, run in wasmi with up to 2 billion fuel a
decision, picked those actions, and libaw's rules lead from the first position to the last.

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

## Measured

Turn 18 on Google Cloud, December 30 and 31, 2026. Logs are in `results/logs`.

| Run | Machine | Time | Peak RAM | Proof |
|---|---|---|---|---|
| RISC Zero (`guest/`) | one L4 GPU | 18:08 | 0.9 GB, 11.2 GB on the GPU | 226,770 bytes |
| RISC Zero, hidden module | the same, busy with builds | 20:58 | not recorded | 226,784 bytes |
| RISC Zero, faster interpreter (`fast/`) | one L4 GPU | 10:23 | 1.0 GB, 20.3 GB on the GPU | 226,770 bytes |
| Binary Jolt, 3 chunks and one root (`binary-jolt/`) | c3-highmem-8, no GPU | 5:10 | 14.4 GB | 619,504 bytes |

All 21 of Greedy's turns in this game, with `fast/` on one L4 (December 31, 2026; turn 18 is the run
above): 3.3 hours in all, from 36 s to 24:59 a turn, about 227 KB a proof. Logs are in
`results/logs/game`. The proofs aren't in this repo; `demo/` checks such a set.

Binary Jolt calls its recursion experimental: it "certifies no level" of security. None of its
proofs are zero-knowledge.

## Other directories

- `kit/`: for the author of a private bot: commit to a module, then prove the turns Battle Lab asks for. Its own
  build of the program, pinned to the Arena referee's libaw. **Start there if you have a bot.**
- `receipt/`: what checks such a proof, as a library and an HTTP service.
- `fast/`: the same guest with a patched wasmi (`wasmi.patch`: memory that grows in place, whole-word
  loads of aligned data) and one codegen unit. Another program id, in `fast/IMAGE_ID`. Verify
  `results/turn18-fast.proof` with `--image-id $(cat realturn/fast/IMAGE_ID)`.
- `results/turn18-hidden.proof`: the module as a salted hash. Pass `-` for the module.
- `web/`: the RISC Zero verifier as WebAssembly, built in `results/web`, with a Node test. It and the Binary Jolt one also
  accepted the real proof and refused a flipped bit in headless Chrome 159 (not timed there).
- `demo/`: what a web page needs to check a whole game's turn proofs, as WebAssembly: it replays the
  game from its public seed on libaw, verifies a proof and compares it with its turn
  (`test.mjs`: `node test.mjs VERIFIER.wasm GAME.json CLAIM.json PROOF_DIR`). Build it with
  `cargo build --release --target wasm32-unknown-unknown`. CLAIM is `{"seed", "module", "moves"}`,
  its moves from `realturn ... --moves OUT.json`.
- `native/`: the same turn with Greedy compiled to RISC-V, to measure what the interpreter costs.
- `jit-test/`: whether a guest can run code it wrote to its own memory (it can).
- `binary-jolt/`: the same program as an RV64IM guest for Binary Jolt, and a patch to its driver.
  `verify/` checks the proofs apart from the prover, natively and as WebAssembly (`web-test.mjs`),
  with tampered copies. The WebAssembly has to be `wasm64-unknown-unknown`: a wasm32 build refuses
  valid proofs. `verify/PINS` came from a run of the prover on `build.sh`'s ELF.
- `whiteout/`: a hidden module on Jolt's unmerged pull request #2657. Experimental. The guest runs
  there, but there is no proof: the branch has no parameter schedule for this shape.

`binary-jolt/` expects a clone of a16z/binary-jolt at c11c8ebb, with `driver.patch`, next to
libaw-zkbench. To prove with it (`ADVICE=1 UNALIGNED=1 ./build.sh OUT.elf` builds the guest):

    prove_block build-node-guest --chunk-cap 256 NODE
    prove_program --threads 8 --node-guest NODE --log-t 26 --configuration-mask 19 \
        --advice INPUT --expected OUTPUT.sha256 --max-input 32 --max-output 32 \
        --max-advice 131072 --stack 1048576 --heap 67108864 --output DIR OUT.elf

INPUT is a turn's input with its length in front, as a little-endian u64.
