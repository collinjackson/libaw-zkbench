//! The page's side of the turn proofs, as WebAssembly without imports. The page writes a call's
//! bytes into `buffer(len)`; each call returns the length of its JSON answer, which is at `answer_at()`.
//!
//! - `load(game_len)`: the game's storyboard, then `{"seed": "...", "module": "sha256", "moves":
//!   [[action, ...], ...]}` (every turn of both seats). Replays the game from its seed.
//! - `check(turn)`: a receipt (bincode). Verifies it, then compares its journal with that turn.
//! - `cheat(receipt_len)`: a receipt, then another journal, which takes the place of the receipt's own.
//!   Verifies that, as a cheater's proof would be.
use libaw_turn::real::{Journal, FORMAT};
use realturn::record::{journal_matches, walk, Expected};
use risc0_zkvm::{sha::Digest, Receipt};
use serde_json::{json, Value};
use std::cell::RefCell;

/// The program that was proven: ../fast/guest.
const IMAGE_ID: &str = include_str!("../../fast/IMAGE_ID");

thread_local! {
    static INPUT: RefCell<Vec<u8>> = const { RefCell::new(vec![]) };
    static ANSWER: RefCell<Vec<u8>> = const { RefCell::new(vec![]) };
    static GAME: RefCell<Option<(String, Vec<Expected>)>> = const { RefCell::new(None) };
}

fn verified(r: &Receipt) -> Result<Journal, String> {
    let h = IMAGE_ID.trim();
    let id: Option<Vec<u8>> = (0..64).step_by(2).map(|i| u8::from_str_radix(h.get(i..i + 2)?, 16).ok()).collect();
    let id = <[u8; 32]>::try_from(id.ok_or("bad image id")?).map_err(|_| "bad image id")?;
    r.verify(Digest::from(id)).map_err(|e| e.to_string())?;
    let j: Journal = serde_json::from_slice(&r.journal.bytes).map_err(|e| e.to_string())?;
    if j.format == FORMAT { Ok(j) } else { Err("unknown journal format".to_string()) }
}

fn answer(f: impl FnOnce(&[u8]) -> Value) -> usize {
    let v = INPUT.with_borrow(|b| f(b));
    ANSWER.with_borrow_mut(|a| {
        *a = v.to_string().into_bytes();
        a.len()
    })
}

#[no_mangle]
pub extern "C" fn buffer(len: usize) -> *mut u8 {
    INPUT.with_borrow_mut(|b| {
        *b = vec![0; len];
        b.as_mut_ptr()
    })
}

#[no_mangle]
pub extern "C" fn answer_at() -> *const u8 {
    ANSWER.with_borrow(|a| a.as_ptr())
}

#[no_mangle]
pub extern "C" fn load(game_len: usize) -> usize {
    answer(|b| {
        let go = || -> Result<Value, String> {
            let (game, claim) = (b.get(..game_len).ok_or("short")?, &b[game_len..]);
            let game: Value = serde_json::from_slice(game).map_err(|e| e.to_string())?;
            let claim: Value = serde_json::from_slice(claim).map_err(|e| e.to_string())?;
            let seed = claim["seed"].as_str().and_then(|s| s.parse().ok()).ok_or("no seed")?;
            let moves: Vec<Vec<Value>> = serde_json::from_value(claim["moves"].clone()).map_err(|e| e.to_string())?;
            let turns = walk(&game, seed, &moves)?;
            let n = turns.len();
            GAME.set(Some((claim["module"].as_str().ok_or("no module")?.to_string(), turns)));
            Ok(json!({ "ok": true, "turns": n }))
        };
        go().unwrap_or_else(|e| json!({ "ok": false, "error": e }))
    })
}

#[no_mangle]
pub extern "C" fn check(turn: usize) -> usize {
    answer(|b| {
        let r: Receipt = match bincode::deserialize(b) {
            Ok(r) => r,
            Err(e) => return json!({ "ok": false, "stage": "proof", "error": e.to_string() }),
        };
        let j = match verified(&r) {
            Ok(j) => j,
            Err(e) => return json!({ "ok": false, "stage": "proof", "error": e }),
        };
        let raw = String::from_utf8_lossy(&r.journal.bytes);   // as proven, so a page can edit it and nothing else
        let same = GAME.with_borrow(|g| {
            let (module, turns) = g.as_ref().ok_or("no game")?;
            journal_matches(&j, turns.get(turn).ok_or("no such turn")?, module)
        });
        match same {
            Ok(()) => json!({ "ok": true, "journal": raw }),
            Err(e) => json!({ "ok": false, "stage": "record", "error": e, "journal": raw }),
        }
    })
}

#[no_mangle]
pub extern "C" fn cheat(receipt_len: usize) -> usize {
    answer(|b| {
        let Some(Ok(mut r)) = b.get(..receipt_len).map(bincode::deserialize::<Receipt>) else {
            return json!({ "ok": false, "stage": "input", "error": "not a receipt" });
        };
        r.journal.bytes = b[receipt_len..].to_vec();
        match verified(&r) {
            Ok(_) => json!({ "ok": true }),
            Err(e) => json!({ "ok": false, "stage": "proof", "error": e }),
        }
    })
}
