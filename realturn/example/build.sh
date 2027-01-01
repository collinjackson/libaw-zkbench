#!/bin/sh
# Builds the bot to example-bot.wasm. What you commit to is the file, so keep the one you commit to: another machine or
# compiler may build other bytes from the same source.
set -eu
cd "$(dirname "$0")"
home="${CARGO_HOME:-$HOME/.cargo}"
parent=$(cd ../../.. && pwd)
RUSTFLAGS="--remap-path-prefix=$parent=/src --remap-path-prefix=$home=/cargo" cargo build --quiet --release --locked --target wasm32-unknown-unknown
cp target/wasm32-unknown-unknown/release/example_bot.wasm example-bot.wasm
ls -l example-bot.wasm
