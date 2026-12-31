//! One turn of a real Arena game, as the referee ran it: what the `real-turn` guest proves.
//!
//! Input: a claim (`Input`, below) and a bot's WebAssembly module. The program plays the turn of
//! the seat to move exactly as the Arena's referee does (libaw-arena crates/arena/src/bot.rs and
//! rerun.rs): the bot sees only its seat's view, picks from the legal list on a fresh instance and
//! a fixed fuel budget for each decision, and each action is applied with the game's dice. The
//! rules are constants here, so the program's image id covers them.
//!
//! Output (`Journal`): hashes of the module, of the position before and after and of the view the
//! bot first saw, the dice before and after, and every action. Nothing else leaves the program:
//! with a private module (`salt` given) the journal has a salted commitment in place of its hash.
use crate::{legal_for_mover, Bot, Costs};
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use arena_abi::view_bytes;
use libaw::actions::Action;
use libaw::awbw::action_to_contract;
use libaw::state::State;
use libaw::{fog, sim};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const FORMAT: &str = "libaw-turn-proof-v1";
pub const FUEL_PER_ACTION: u64 = 2_000_000_000;
pub const MAX_ACTIONS: u32 = 400;

/// The dice of the Arena's rated games (xorshift64*; libaw-arena docs/observations.md).
/// The state before the game's first roll is its seed, with 0 taken as 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dice(pub u64);
impl Dice {
    pub fn new(seed: u64) -> Dice {
        Dice(seed.max(1))
    }
    pub fn roll(&mut self, lo: i32, hi: i32) -> i32 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        lo + (self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) % ((hi - lo + 1).max(1) as u64)) as i32
    }
}

#[derive(Serialize, Deserialize, Debug, PartialEq, Eq, Clone)]
#[serde(rename_all = "snake_case")]
pub enum ModuleId {
    /// SHA-256 of the module's bytes.
    Sha256(String),
    /// SHA-256 of salt (32 bytes) then the module's bytes.
    SaltedSha256(String),
}

#[derive(Serialize, Deserialize, Debug, PartialEq, Eq, Clone)]
pub struct Journal {
    pub format: String,
    pub module: ModuleId,
    /// SHA-256 of the position at the start of the turn: libaw's `State` in postcard.
    pub position_before: String,
    /// SHA-256 of the seat's view of it, in the same encoding (the ABI's `VIEW` answer).
    pub view: String,
    pub position_after: String,
    /// The dice's state (hex) before and after the turn.
    pub dice_before: String,
    pub dice_after: String,
    pub seat: u32,
    pub day: u32,
    /// Every action applied, in the Arena's action format, the end of the turn included.
    pub actions: Vec<Value>,
    /// How many of them were the end of the turn in place of a fault or a bad pick.
    pub strikes: u32,
}

pub struct Trace {
    pub journal: Journal,
    pub after: State,
    pub dice: Dice,
    pub fuel: Vec<u64>,
    pub costs: Costs,
}

/// Plays the turn. `sha` is SHA-256 as lowercase hex (the zkVM's accelerated one in the guest).
pub fn play(position: &[u8], dice: u64, module: &[u8], salt: Option<&[u8; 32]>, sha: fn(&[u8]) -> String, clock: fn() -> u64) -> Result<Trace, String> {
    let mut c = Costs::default();
    let mut s: State = postcard::from_bytes(position).map_err(|e| e.to_string())?;
    // Only libaw's own encoding of the position counts, so one position has one hash.
    if view_bytes(&s) != position {
        return Err("the position isn't in libaw's encoding".to_string());
    }
    if dice == 0 {
        return Err("dice state 0".to_string());
    }
    let id = match salt {
        None => ModuleId::Sha256(sha(module)),
        Some(salt) => {
            let mut b = salt.to_vec();
            b.extend_from_slice(module);
            ModuleId::SaltedSha256(sha(&b))
        }
    };
    let t = clock();
    let mut bot = Bot::new(module, FUEL_PER_ACTION, clock)?;
    c.load = clock() - t;
    let mut dice = Dice(dice);
    let before = dice;
    let (me, day) = (s.current, s.day);
    let view = sha(&view_bytes(&fog::player_view(&s, me)));
    let (mut actions, mut fuel, mut strikes) = (Vec::new(), Vec::new(), 0);
    while sim::winner(&s).is_none() {
        if actions.len() as u32 >= MAX_ACTIONS {
            // The referee ends the turn itself, with the low end of every roll.
            sim::step(&mut s, &Action::EndTurn, &mut |lo: i32, _| lo).map_err(|e| e.to_string())?;
            actions.push(action_to_contract(&Action::EndTurn));
            break;
        }
        let t0 = clock();
        let seen = fog::player_view(&s, me);
        let legal = arena_abi::legal(&seen);
        let t1 = clock();
        let (reply, used, queries, qc) = bot.act(seen, legal);
        let t2 = clock();
        let a = match reply {
            Ok(Some(a)) if legal_for_mover(&s, &a) => a,
            _ => {
                strikes += 1;
                Action::EndTurn
            }
        };
        sim::step(&mut s, &a, &mut |lo, hi| dice.roll(lo, hi)).map_err(|e| e.to_string())?;
        let t3 = clock();
        c.input += t1 - t0;
        c.bot += t2 - t1;
        c.query += qc;
        c.queries += queries as u64;
        c.apply += t3 - t2;
        fuel.push(used);
        actions.push(action_to_contract(&a));
        if a == Action::EndTurn {
            break;
        }
    }
    let t = clock();
    let position_after = sha(&view_bytes(&s));
    c.hash = clock() - t;
    let hex = |d: Dice| alloc::format!("{:016x}", d.0);
    let journal = Journal {
        format: FORMAT.to_string(),
        module: id,
        position_before: sha(position),
        view,
        position_after,
        dice_before: hex(before),
        dice_after: hex(dice),
        seat: me as u32,
        day: day as u32,
        actions,
        strikes,
    };
    Ok(Trace { journal, after: s, dice, fuel, costs: c })
}

/// The guest's input: flags (1 = salted), the dice (u64), the position's length (u32) and bytes,
/// the salt if any, then the module. Little-endian.
pub fn encode(position: &[u8], dice: u64, module: &[u8], salt: Option<&[u8; 32]>) -> Vec<u8> {
    let mut b = Vec::from([salt.is_some() as u8]);
    b.extend_from_slice(&dice.to_le_bytes());
    b.extend_from_slice(&(position.len() as u32).to_le_bytes());
    b.extend_from_slice(position);
    b.extend_from_slice(salt.map_or(&[][..], |s| &s[..]));
    b.extend_from_slice(module);
    b
}

pub struct Decoded<'a> {
    pub position: &'a [u8],
    pub dice: u64,
    pub salt: Option<[u8; 32]>,
    pub module: &'a [u8],
}

pub fn decode(b: &[u8]) -> Option<Decoded<'_>> {
    let salted = match b.first()? {
        0 => false,
        1 => true,
        _ => return None,
    };
    let dice = u64::from_le_bytes(b.get(1..9)?.try_into().ok()?);
    let n = u32::from_le_bytes(b.get(9..13)?.try_into().ok()?) as usize;
    let position = b.get(13..13usize.checked_add(n)?)?;
    let rest = &b[13 + n..];
    let (salt, module) = if salted { (Some(rest.get(..32)?.try_into().ok()?), &rest[32..]) } else { (None, rest) };
    Some(Decoded { position, dice, salt, module })
}
