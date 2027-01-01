//! Is this file a proof that the bot with this commitment played this turn? The bytes come from
//! anyone. Nothing here runs the bot, and nothing here knows it.
use risc0_zkvm::{sha::Digestible, sha::Digest, InnerReceipt, MaybePruned, Receipt};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The turn prover's program id, from the reproducible build of ../kit/program.
pub const PROGRAM: &str = include_str!("../../kit/program/IMAGE_ID");
pub const FORMAT: &str = "libaw-turn-proof-v2";
/// A receipt is about 227,000 bytes, whatever the turn.
pub const MAX_BYTES: usize = 512 << 10;

/// What the proof must show. Hashes are SHA-256 in lowercase hex.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Expect {
    /// SHA-256 of the 32-byte salt followed by the module.
    pub commitment: String,
    /// SHA-256 of the position before the turn (libaw's `State` in postcard).
    pub position: String,
    /// The dice's state before the turn: the seed's 64 hex digits, then how many words of its stream were read before, 16 digits.
    pub dice: String,
    pub seat: u32,
    pub day: u32,
    /// A qualifying turn: no strikes, and at least one action besides ending the turn.
    #[serde(default)]
    pub qualify: bool,
    /// A turn of a recorded game: the actions played, and the position after them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actions: Option<Vec<Value>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position_after: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Journal {
    pub format: String,
    pub module: Module,
    pub position_before: String,
    pub view: String,
    pub position_after: String,
    pub dice_before: String,
    pub dice_after: String,
    pub seat: u32,
    pub day: u32,
    pub actions: Vec<Value>,
    pub strikes: u32,
}
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Module {
    Sha256(String),
    SaltedSha256(String),
}

/// Why a receipt is refused, in the order the checks run.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Refusal {
    TooBig,
    /// Not a succinct RISC Zero 3.2 receipt.
    NotAReceipt,
    /// A receipt of another program, or of another version of this one.
    WrongProgram,
    /// The proof doesn't hold: made up, or changed.
    NotProven,
    /// A true proof of another turn than the one asked for.
    WrongTurn,
    /// A true proof of this turn by another module (or the right one with another salt).
    WrongCommitment,
    /// The bot made an illegal pick, crashed or ran out of fuel.
    Strikes,
    /// The bot only ended its turn.
    DidNothing,
    /// The proven actions aren't the ones played in the game.
    WrongActions,
}

pub fn program(id: &str) -> Option<Digest> {
    let id = id.trim();
    if id.len() != 64 || !id.is_ascii() {
        return None;
    }
    let b: Option<Vec<u8>> = (0..64).step_by(2).map(|i| u8::from_str_radix(&id[i..i + 2], 16).ok()).collect();
    Some(Digest::from(<[u8; 32]>::try_from(b?).ok()?))
}

fn receipt(bytes: &[u8]) -> Option<Receipt> {
    use bincode::Options;
    // The kind comes first. Only succinct receipts go on: a composite one can nest others without
    // end, and a fake one proves nothing.
    if bytes.get(..4)? != 1u32.to_le_bytes() {
        return None;
    }
    let r: Receipt = bincode::DefaultOptions::new().with_fixint_encoding().with_limit(MAX_BYTES as u64).deserialize(bytes).ok()?;
    matches!(r.inner, InnerReceipt::Succinct(_)).then_some(r)
}

/// The journal of a true proof by the program `id`.
pub fn proven(bytes: &[u8], id: Digest) -> Result<Journal, Refusal> {
    if bytes.len() > MAX_BYTES {
        return Err(Refusal::TooBig);
    }
    let r = receipt(bytes).ok_or(Refusal::NotAReceipt)?;
    // Only for a clearer answer; `verify` is what checks the program.
    if let Ok(MaybePruned::Value(c)) = r.claim() {
        if c.pre.digest() != id {
            return Err(Refusal::WrongProgram);
        }
    }
    r.verify(id).map_err(|_| Refusal::NotProven)?;
    let j: Journal = serde_json::from_slice(&r.journal.bytes).map_err(|_| Refusal::WrongProgram)?;
    if j.format != FORMAT {
        return Err(Refusal::WrongProgram);
    }
    Ok(j)
}

pub fn compare(j: &Journal, e: &Expect) -> Result<(), Refusal> {
    if (&j.position_before, &j.dice_before, j.seat, j.day) != (&e.position, &e.dice, e.seat, e.day) {
        return Err(Refusal::WrongTurn);
    }
    if j.module != Module::SaltedSha256(e.commitment.clone()) {
        return Err(Refusal::WrongCommitment);
    }
    if e.qualify && j.strikes != 0 {
        return Err(Refusal::Strikes);
    }
    if e.qualify && j.actions.len() < 2 {
        return Err(Refusal::DidNothing);
    }
    if e.actions.as_ref().is_some_and(|a| *a != j.actions) || e.position_after.as_ref().is_some_and(|p| *p != j.position_after) {
        return Err(Refusal::WrongActions);
    }
    Ok(())
}

pub fn check(bytes: &[u8], e: &Expect) -> Result<Journal, Refusal> {
    let j = proven(bytes, program(PROGRAM).expect("IMAGE_ID"))?;
    compare(&j, e)?;
    Ok(j)
}
