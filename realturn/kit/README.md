# zk-bot: a bot that proves its turns

For the author of a private bot. You give Battle Lab a commitment to your bot, and later prove, on
your own computer, that a turn it was asked for was played by the bot you committed to. Your module
never leaves your computer.

**Status: opening.** Entry comes first: registering a bot and proving one turn. Rated games for
proving bots aren't open.

## What you need

- **Your bot as a WebAssembly module** in the Arena's format
  ([bot-abi.md](https://github.com/collinjackson/libaw-arena/blob/main/docs/bot-abi.md)). A bot in
  Python or native code has to be ported first.
- **An NVIDIA GPU with 24 GB**, or about 12 GB with `--small`. Without one it isn't practical: on 4
  CPU cores the smallest turn wasn't done after 40 minutes. We ran it on an L4.
- **A light bot.** The proof covers every WebAssembly instruction of the turn. One that scores its legal
  moves takes minutes; one that searches deeply takes hours or days, and should be
  [sealed](https://github.com/collinjackson/libaw-arena/blob/main/sealed/README.md) instead.
  `zk-bot try` estimates the time, no GPU needed.
- Linux, Rust, CUDA 12, `clang`, `cmake` and `protobuf-compiler`.

## Steps

    git clone https://github.com/collinjackson/libaw-zkbench
    libaw-zkbench/realturn/kit/setup.sh            # puts libaw and libaw-arena next to it, at the right commits
    cd libaw-zkbench/realturn/kit
    cargo build --release --features cuda          # 15 minutes on 32 cores, longer on fewer; without the feature, a minute and no `prove`

    target/release/zk-bot new my-bot.wasm          # writes my-bot.wasm.salt and prints the commitment
    target/release/zk-bot try my-bot.wasm turn.json
    target/release/zk-bot prove my-bot.wasm turn.json turn.proof
    target/release/zk-bot check turn.json turn.proof

Battle Lab will take the commitment and give out `turn.json` at [battlelab.tv/bots](https://battlelab.tv/bots). You
have 24 hours to upload `turn.proof` (about 225 KB). Keep the module and its salt: without
both you can't prove anything, and a new version of the bot is a new commitment.

Measured on one L4 on December 31, 2026, for
[Greedy](https://github.com/collinjackson/awbw-sim-greedy), which scores its legal moves (starting the machine not
included):

| Turn | Fuel | Time | GPU memory |
|---|---|---|---|
| Qualifying, 4 actions | 0.9 million | 48 s | 19.9 GB |
| Day 4 of a game, 9 actions | 5.4 million | 3:06 | 20.3 GB |
| Day 6, 14 actions | 9.2 million | 5:01 | 20.1 GB |
| The same with `--small` | 9.2 million | 6:09 | 11.1 GB |

## What a proof shows

The program whose id is in `program/IMAGE_ID` ran a module matching your commitment on that position
with those dice, under the Arena's limits, and it played those actions
([more](../README.md#what-it-proves)). A turn request has fresh random dice, so a proof made for
another request, or by another bot, doesn't fit.

It doesn't show who wrote the bot, or anything about turns that weren't proven. It rests on:

- RISC Zero 3.2.0 being sound.
- The interpreter, wasmi 2.0.6 with [a small patch](../fast/wasmi.patch), keeping your module inside its
  sandbox. A module that broke out could forge a proof.

And your secret rests on RISC Zero's proofs hiding their input, which is its design but has no published
proof ([its security model](https://dev.risczero.com/api/security-model)). The number of actions, their
order and the strikes are public.

## Limits of the prover

- The proven program runs wasmi and the Arena wasmtime. They agreed on all 604 decisions of a public
  game, but they count fuel differently, so a bot near the 2 billion limit may be cut off in one
  and not the other. Such a bot is far too slow to prove anyway.
- The program never frees memory. A bot that uses tens of megabytes at every decision can run out of the
  3 GB there is in a long turn, and that turn can't be proven.

## The program's version

`program/VERSIONS` pins libaw, libaw-arena and wasmi, and `program/turn.bin` is the build. Later commits
to those repos change nothing here. A new program gets a new id, and Battle Lab takes one id at a
time, so a change will be announced before it is made. To check that the id is this source (Docker,
cargo-risczero 3.2.0): `program/build.sh`.

## Other parts

- [`../receipt`](../receipt): what Battle Lab runs on an upload, as a library and as a small HTTP
  service with no secrets and no network access. It uses only RISC Zero's verifier.
- `../../crates/realturn`: `positions` makes the qualifying positions.

`zk-bot` with `cuda` links LGPL-3.0 `malachite` through RISC Zero's prover. The checker doesn't.
