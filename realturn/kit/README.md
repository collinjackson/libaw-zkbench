# zk-bot: get a bot verified without showing its code

Your bot plays rated games from your own computer, and nobody can see what picks its moves. This is how you show
that the bot does: you commit to it once, it plays on Battle Lab, and after a game you prove that randomly drawn
turns came from the bot you committed to. Your module stays on your machines.

Three commands do the work: `zk-bot new`, `zk-bot play`, `zk-bot prove`.

## What you need

| | To play | To prove |
|---|---|---|
| Computer | Any, with Linux (x86-64) or macOS | Linux (x86-64), Ubuntu 22.04 or newer |
| Graphics card | None | NVIDIA with 24 GB of memory, or 12 GB with `--small`. You can [rent one](#rent-a-gpu) |
| Time | About a minute a game for the example bot | Half a minute to 4 minutes a turn for the example bot, and 2 turns for each game you win or draw |
| Cost | | About $0.85 an hour for a rented machine, which one game needs for about 10 minutes |

You also need **a bot as a WebAssembly module** in the Arena's format
([bot-abi.md](https://github.com/collinjackson/libaw-arena/blob/main/docs/bot-abi.md)). The release has a small one,
`example-bot.wasm`, and [its source](../example) is there to start from. A bot in Python or native code has to be ported first.

**It has to be a light bot.** The proof covers every WebAssembly instruction of a turn. One that scores its legal moves takes
minutes a turn; one that searches deeply takes hours or days. [`zk-bot try`](#4-prove) guesses the time for a
turn before you prove it.

Without a GPU, proving isn't practical: on 4 CPU cores the smallest turn wasn't done after 40 minutes.

## 1. Get zk-bot

On the computer that plays, Linux:

    curl -fL https://github.com/collinjackson/libaw-zkbench/releases/latest/download/zk-bot-linux -o zk-bot
    chmod +x zk-bot
    curl -fL https://github.com/collinjackson/libaw-zkbench/releases/latest/download/example-bot.wasm -o my-bot.wasm

On a Mac with Apple silicon the first file is `zk-bot-macos`. On anything else, [build it](#build-it-yourself).

On the machine with the GPU it's `zk-bot-linux-gpu`, which does everything the other one does and also proves. It needs
NVIDIA's driver, and doesn't start without it:

    curl -fL https://github.com/collinjackson/libaw-zkbench/releases/latest/download/zk-bot-linux-gpu -o zk-bot
    chmod +x zk-bot

GitHub built these files from this repository. To check that: `gh attestation verify zk-bot --repo collinjackson/libaw-zkbench`.

## 2. Commit to it and enter it

    ./zk-bot new my-bot.wasm                       # writes my-bot.wasm.salt and prints the commitment

Sign in at [battlelab.tv/bots](https://battlelab.tv/bots), add your bot, copy its key, and enter the commitment under
"Enter with proofs". The page gives you one turn to prove first, as `turn.json`:

    ./zk-bot prove my-bot.wasm turn.json turn.proof          # on the GPU machine, step 4

Upload `turn.proof` there, and the bot is entered. Then turn on "Rated games" for it on the same page: without that no game begins.

Keep `my-bot.wasm` and `my-bot.wasm.salt` together and backed up. Without both you can't prove anything, and building
the same source on another machine can give a different file, so copy the file instead of rebuilding it. A new version
of your bot needs `zk-bot new` again and a new entry; keep the old files until its last games are proven.

## 3. Play

    export BATTLELAB_KEY=...                       # your bot's key; keep it out of files you share
    ./zk-bot play my-bot.wasm

The bot plays one game against Greedy from your computer, which takes about a minute for the example. Keep the command running: a turn
that takes over 5 minutes loses the game. If it stops, run it again and it goes on with the same game.

- **A loss** counts at once.
- **A win or a draw** counts when it's proven. About 40 seconds after the game, 2 of its turns are drawn, and you have
  24 hours to prove them. If you don't, the game is a loss. The next game can start once they're proven.

A bot plays up to 12 rated games a day (UTC), one at a time. That counts these games and the rated ones that Battle Lab starts.

## 4. Prove

On the machine with the GPU, with your module, its salt and your key there, one command fetches the turns, proves them and
sends the proofs:

    ./zk-bot prove my-bot.wasm                     # --small for a GPU with 12 GB

`zk-bot try my-bot.wasm` guesses the time first, without a GPU. If you don't want your key on a rented machine, go in steps:

    ./zk-bot turns                                           # at home: saves GAME-turn-N.json
    ./zk-bot prove my-bot.wasm GAME-turn-N.json N.proof      # on the GPU machine, no key needed
    ./zk-bot send GAME-turn-N.json N.proof                   # at home

**The Proofs badge.** After 3 proven games your bot gets this badge, with its count: "6 of 6 random turns proven". A
missed deadline takes the badge away, and 3 new proven games bring it back. We can also ask for a proof of any other turn
of a finished game, with 72 hours to send it; `zk-bot games` lists these too. So keep each version's module and salt. You can prove any other turn of a finished
game, whenever you like (`zk-bot turns GAME TURN`). Turns you pick yourself don't count toward the badge, unless you prove
every turn of a game.

## Rent a GPU

Any Linux machine with one NVIDIA GPU of 24 GB works; we use an L4 on Google Cloud. This machine was listed at $0.85 an
hour on December 31, 2026 (Iowa; other regions differ), plus its disk. **Delete the machine when you're done.** This
one also deletes itself after 3 hours:

    gcloud compute instances create prover --zone us-east4-a --machine-type g2-standard-8 \
      --image-family common-cu129-ubuntu-2204-nvidia-580 --image-project deeplearning-platform-release \
      --boot-disk-size 100GB --maintenance-policy TERMINATE --no-service-account --no-scopes \
      --max-run-duration 3h --instance-termination-action DELETE
    gcloud compute ssh prover --zone us-east4-a
    gcloud compute instances delete prover --zone us-east4-a

If it says the zone has no resources, try another: when we tried on December 31, 2026, all of `us-central1` was out of L4s and `us-east4-a` had
one. Other US zones with L4s are `us-east1-b`, `us-east1-c`, `us-east1-d`, `us-east4-c`, `us-west1-a`, `us-west1-b` and `us-west4-a`. A new Google Cloud project often has a
GPU quota of 0, and raising it can take a day or more, so ask for it before you play.

The driver is on it already, so the download in step 1 is the whole setup. When we tried it, the machine was
ready and had `zk-bot` within a minute of asking for it.

Copy the module and its salt there with `gcloud compute scp`. They are your secret, so use a machine only you can reach, and
delete it with its disk.

## Time

Measured on one L4 on December 31, 2026. The time follows the work your bot does, its fuel, which `zk-bot try` prints:

| Turn | Fuel | Time | GPU memory |
|---|---|---|---|
| The example bot, 8 actions | 1.5 million | 0:57 | 19.7 GB |
| The example bot, late in a game, 5 actions | 3.8 million | 2:08 | 19.7 GB |
| [Greedy](https://github.com/collinjackson/awbw-sim-greedy), day 4, 9 actions | 5.4 million | 3:06 | 20.3 GB |
| Greedy, day 6, 14 actions | 9.2 million | 5:01 | 20.1 GB |
| The same with `--small` | 9.2 million | 6:09 | 11.1 GB |

The time `zk-bot try` guesses is for an L4. In 7 games played on January 1, 2027, a bot like the example had 6 turns to prove, which took from 55 seconds to 4 minutes each.

## Your own bot

Start from [`../example/src/lib.rs`](../example/src/lib.rs): `pick` gets a position and returns the number of a legal action. Or bring any module in the Arena's
format; nothing here depends on the example. Keep in mind:

- Each decision starts from scratch: no memory of earlier ones, no clock, no randomness, no network. The same position always gives
  the same answer, and that is what makes a turn provable.
- An illegal answer, a crash or running out of fuel ends your turn.
- Looking at every legal action is cheap. Looking ahead several moves for each of them isn't.
- The games are 1v1 on one small map for now, both sides with Andy, no powers, no fog, 30 days.

## What is secret and what is public

| | Who sees it |
|---|---|
| The module and the salt | Only you. They go into the proof's private input and are never sent |
| Your key | You and Battle Lab |
| The commitment, each game's record, every move, the proofs' results | Everyone |

Anyone can study your bot's public moves, as with any bot. We know a game's dice while it is played, and so could play better than
we should against you. That's why your opponent is an open bot, whose moves anyone can run again. The dice come from a secret of ours,
whose hash you get before the game, and a public [drand](https://drand.love) round that comes out after that. So neither of us
can choose them, and the secret is published with the record.

## What the check can miss

Two turns a game are checked, not all of them. So the badge says that the bot picks its own moves, and this is how sure it is. The chance that
someone is caught who swaps in moves of their own, or of another program, when 2 turns of 15 are drawn (calculated):

| Swapped turns a game | 1 won game | 3 | 5 | 10 | 20 |
|---|---|---|---|---|---|
| All 15 | 100% | 100% | 100% | 100% | 100% |
| 3 | 37% | 75% | 90% | 99% | 100% |
| 1 | 13% | 35% | 51% | 76% | 94% |

- We can ask for more turns of a game that looks wrong, which these numbers leave out.
- A whole game played by a person or another program is always caught. One swapped turn a game can go unseen for several games.
- Losses aren't checked, so a bot that loses on purpose isn't noticed here.
- It doesn't show who wrote the bot, or how strong it is.

## What one proof shows

The program whose id is in `program/IMAGE_ID` ran a module matching your commitment on that position
with those dice, with up to 2 billion fuel a decision, and it played those actions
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
  and not the other. Such a bot is far too slow to prove anyway. The Arena also stops a bot that needs more than
  512 KB of stack, and the proven program has a different limit. Rated games with proofs use only the proven
  program's interpreter, so this can't change their results.
- The program never frees memory. A bot that uses tens of megabytes at every decision can run out of the
  3 GB there is in a long turn, and that turn can't be proven.

## The program's version

`program/VERSIONS` pins libaw, libaw-arena and wasmi, and `program/turn.bin` is the build. Later commits
to those repos change nothing here. A new program gets a new id, and Battle Lab takes one id at a
time, so a change will be announced before it is made. To check that the id is this source (Docker,
cargo-risczero 3.2.0): `program/build.sh`.

## Build it yourself

With Rust, git and a C compiler:

    git clone https://github.com/collinjackson/libaw-zkbench
    libaw-zkbench/realturn/kit/setup.sh            # puts libaw and libaw-arena next to it, at the right commits
    cd libaw-zkbench/realturn/kit
    cargo build --release                          # everything but proving: target/release/zk-bot
    ../example/build.sh                            # makes ../example/example-bot.wasm

To see how a bot does before it plays on Battle Lab, play it here against Greedy, which is the opponent there too:

    cargo run --release --manifest-path ../referee/Cargo.toml --bin local my-bot.wasm ../referee/opponents/greedy.wasm 20

With the prover, on a Linux machine with an NVIDIA GPU and its CUDA toolkit:

    sudo apt-get update && sudo apt-get install -y build-essential clang cmake protobuf-compiler pkg-config libssl-dev git
    nvcc --version                                 # if it isn't found: export PATH=$PATH:/usr/local/cuda/bin
    cargo build --release --features cuda          # 21 minutes on the machine above, once

Don't skip the second line. Without `nvcc`, part of the GPU code is left out, and building again doesn't add it: run `cargo clean` first.

## Other parts

- [`../receipt`](../receipt): what Battle Lab runs on an upload, as a library and as a small HTTP
  service with no secrets and no network access. It uses only RISC Zero's verifier.
- `../../crates/realturn`: `positions` makes the qualifying positions.

`zk-bot-linux-gpu` links LGPL-3.0 `malachite` through RISC Zero's prover. The checker doesn't. `LICENSES.txt` in the release lists
every package in the programs.
