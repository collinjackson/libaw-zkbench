//! A public Arena game (its storyboard: every turn's start position and what happened in it),
//! replayed from its seed with the two open modules that played it.
pub mod record;

use arena_abi::view_bytes;
use libaw::state::State;
use libaw_turn::real::{play, Dice, Trace};
use serde_json::Value;
use sha2::{Digest, Sha256};

pub fn sha(b: &[u8]) -> String {
    format!("{:x}", Sha256::digest(b))
}

/// Reads a storyboard, gzipped (as the Arena serves it) or not.
pub fn read_game(bytes: &[u8]) -> Result<Value, String> {
    let raw = if bytes.starts_with(&[0x1f, 0x8b]) {
        let mut out = vec![];
        std::io::Read::read_to_end(&mut flate2::read::GzDecoder::new(bytes), &mut out).map_err(|e| e.to_string())?;
        out
    } else {
        bytes.to_vec()
    };
    serde_json::from_slice(&raw).map_err(|e| e.to_string())
}

pub struct Turn {
    /// The recorded position at the start of the turn, and its postcard bytes.
    pub start: State,
    pub position: Vec<u8>,
    /// The dice's state then, from replaying the game up to here.
    pub dice: Dice,
    pub trace: Trace,
}

pub fn recorded_start(game: &Value, k: usize) -> Result<State, String> {
    serde_json::from_value(game["turns"][k]["start"].clone()).map_err(|e| format!("turn {k}: {e}"))
}

/// Replays turns 0..=last with `modules` (seat 1's, then seat 2's) and checks that each turn ends
/// in exactly the position the record has at the start of the next.
pub fn replay(game: &Value, seed: u64, modules: [&[u8]; 2], last: usize) -> Result<Vec<Turn>, String> {
    let n = game["turns"].as_array().map_or(0, Vec::len);
    let mut dice = Dice::old(seed);
    let mut out = vec![];
    for k in 0..=last {
        let start = recorded_start(game, k)?;
        let position = view_bytes(&start);
        let seat = start.players.iter().position(|p| p.id == start.current).ok_or("no seat to move")?;
        let trace = play(&position, dice.clone(), modules[seat], None, sha, || 0)?;
        if k + 1 < n && view_bytes(&recorded_start(game, k + 1)?) != view_bytes(&trace.after) {
            return Err(format!("turn {k}: the replayed turn doesn't end in the position recorded at the start of turn {}", k + 1));
        }
        let before = std::mem::replace(&mut dice, trace.dice.clone());
        out.push(Turn { start, position, dice: before, trace });
    }
    Ok(out)
}
