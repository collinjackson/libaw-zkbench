//! The real-turn program (libaw-zkbench/crates/turn/src/real.rs) as a Jolt guest, with the bot's
//! module (and its salt) as private input. Output: SHA-256 of the journal's JSON, which names the
//! module only by its salted hash.
#![cfg_attr(feature = "guest", no_std)]
extern crate alloc;

use alloc::{string::String, vec::Vec};
use core::fmt::Write;
use sha2::{Digest, Sha256};

fn sha(b: &[u8]) -> String {
    let mut s = String::with_capacity(64);
    for x in Sha256::digest(b) {
        let _ = write!(s, "{x:02x}");
    }
    s
}

/// `public` is the dice (u64, little-endian) and the position; `hidden` is the salt and the module.
#[jolt::provable(
    stack_size = 1048576,
    heap_size = 67108864,
    max_input_size = 65536,
    max_untrusted_advice_size = 131072,
    max_trace_length = 67108864
)]
fn real_turn(public: &[u8], hidden: jolt::PrivateInput<&[u8]>) -> [u8; 32] {
    let (dice, position) = public.split_at(8);
    let (salt, module) = hidden.split_at(32);
    let dice = u64::from_le_bytes(dice.try_into().unwrap());
    let salt: [u8; 32] = salt.try_into().unwrap();
    let t = libaw_turn::real::play(position, dice, module, Some(&salt), sha, || 0).unwrap();
    let journal: Vec<u8> = serde_json::to_vec(&t.journal).unwrap();
    Sha256::digest(&journal).into()
}
