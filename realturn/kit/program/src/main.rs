// The proven program: one turn of a real Arena game (crates/turn/src/real.rs), played by a bot's
// WebAssembly module read from the input. The journal is real::Journal as JSON.
use libaw_turn::real::{decode, play, Dice};
use risc0_zkvm::guest::env;
use risc0_zkvm::sha::{Impl, Sha256};
use std::io::Read;

fn sha(b: &[u8]) -> String {
    Impl::hash_bytes(b).to_string()
}

fn main() {
    let mut buf = Vec::new();
    env::stdin().read_to_end(&mut buf).unwrap();
    let d = decode(&buf).expect("a malformed input");
    assert!(matches!(d.dice, Dice::ChaCha(_)), "older dice: for the older program");
    let t = play(d.position, d.dice, d.module, d.salt.as_ref(), sha, env::cycle_count).unwrap();
    env::commit_slice(&serde_json::to_vec(&t.journal).unwrap());
    env::log(&format!("costs {}", serde_json::to_string(&t.costs).unwrap()));
}
