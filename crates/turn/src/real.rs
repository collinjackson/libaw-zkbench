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

pub const FORMAT: &str = "libaw-turn-proof-v2";
/// The same journal, of a turn with an older game's dice.
pub const FORMAT_OLD: &str = "libaw-turn-proof-v1";
pub const FUEL_PER_ACTION: u64 = 2_000_000_000;
pub const MAX_ACTIONS: u32 = 400;

/// A game's dice at some point of it, of either kind that records name (libaw-arena docs/observations.md).
#[derive(Clone, Debug)]
pub enum Dice {
    /// `chacha20` (libaw-arena crates/dice): what games have now.
    ChaCha(arena_dice::Dice),
    /// `xorshift64*`: older games. The state before the first roll is the seed, with 0 taken as 1.
    Xorshift(u64),
}
impl Dice {
    /// An older game's, before its first roll.
    pub fn old(seed: u64) -> Dice {
        Dice::Xorshift(seed.max(1))
    }
    /// A record's, before its first roll.
    pub fn of(luck: &str, seed: &Value) -> Result<Dice, String> {
        match luck {
            arena_dice::LUCK => seed.as_str().and_then(arena_dice::Dice::from_hex).map(Dice::ChaCha).ok_or("the seed isn't 64 lowercase hex digits".to_string()),
            "xorshift64*" => seed.as_u64().map(Dice::old).ok_or("the seed isn't a number".to_string()),
            _ => Err("dice that this program doesn't know".to_string()),
        }
    }
    pub fn roll(&mut self, lo: i32, hi: i32) -> i32 {
        match self {
            Dice::ChaCha(d) => d.roll(lo, hi),
            Dice::Xorshift(x) => {
                *x ^= *x >> 12;
                *x ^= *x << 25;
                *x ^= *x >> 27;
                lo + (x.wrapping_mul(0x2545_F491_4F6C_DD1D) % ((hi - lo + 1).max(1) as u64)) as i32
            }
        }
    }
    /// The state as journals and requests have it, in hex: the seed's 32 bytes and then how many words of its stream have been
    /// read (16 digits, the high byte first); for an older game's dice, their 64 bits.
    pub fn state(&self) -> String {
        match self {
            Dice::ChaCha(d) => alloc::format!("{}{:016x}", arena_dice::hex(&d.seed()), d.words()),
            Dice::Xorshift(x) => alloc::format!("{x:016x}"),
        }
    }
    pub fn from_state(state: &str) -> Option<Dice> {
        let number = |s: &str| s.bytes().all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f')).then(|| u64::from_str_radix(s, 16).ok())?;
        match state.len() {
            80 => Some(Dice::ChaCha(arena_dice::Dice::at(arena_dice::unhex(state.get(..64)?)?, number(state.get(64..)?)?))),
            16 => number(state).filter(|&x| x != 0).map(Dice::Xorshift),
            _ => None,
        }
    }
    fn format(&self) -> &'static str {
        match self {
            Dice::ChaCha(_) => FORMAT,
            Dice::Xorshift(_) => FORMAT_OLD,
        }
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
    /// `Dice::state` before and after the turn.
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
pub fn play(position: &[u8], mut dice: Dice, module: &[u8], salt: Option<&[u8; 32]>, sha: fn(&[u8]) -> String, clock: fn() -> u64) -> Result<Trace, String> {
    let mut c = Costs::default();
    let mut s: State = postcard::from_bytes(position).map_err(|e| e.to_string())?;
    // Only libaw's own encoding of the position counts, so one position has one hash.
    if view_bytes(&s) != position {
        return Err("the position isn't in libaw's encoding".to_string());
    }
    if matches!(dice, Dice::Xorshift(0)) {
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
    let before = dice.state();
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
    let journal = Journal {
        format: dice.format().to_string(),
        module: id,
        position_before: sha(position),
        view,
        position_after,
        dice_before: before,
        dice_after: dice.state(),
        seat: me as u32,
        day: day as u32,
        actions,
        strikes,
    };
    Ok(Trace { journal, after: s, dice, fuel, costs: c })
}

/// The guest's input: flags (1 = salted, 2 = ChaCha20), the dice (the seed's 32 bytes if ChaCha20, and a u64: the words read, or an
/// older game's state), the position's length (u32) and bytes, the salt if any, then the module. Little-endian.
pub fn encode(position: &[u8], dice: &Dice, module: &[u8], salt: Option<&[u8; 32]>) -> Vec<u8> {
    let mut b = Vec::from([salt.is_some() as u8 | (matches!(dice, Dice::ChaCha(_)) as u8) << 1]);
    match dice {
        Dice::ChaCha(d) => {
            b.extend_from_slice(&d.seed());
            b.extend_from_slice(&d.words().to_le_bytes());
        }
        Dice::Xorshift(x) => b.extend_from_slice(&x.to_le_bytes()),
    }
    b.extend_from_slice(&(position.len() as u32).to_le_bytes());
    b.extend_from_slice(position);
    b.extend_from_slice(salt.map_or(&[][..], |s| &s[..]));
    b.extend_from_slice(module);
    b
}

pub struct Decoded<'a> {
    pub position: &'a [u8],
    pub dice: Dice,
    pub salt: Option<[u8; 32]>,
    pub module: &'a [u8],
}

pub fn decode(b: &[u8]) -> Option<Decoded<'_>> {
    let (&flags, b) = b.split_first().filter(|(f, _)| **f < 4)?;
    let salted = flags & 1 == 1;
    let (seed, b) = if flags & 2 == 2 { (Some(b.get(..32)?.try_into().ok()?), &b[32..]) } else { (None, b) };
    let x = u64::from_le_bytes(b.get(..8)?.try_into().ok()?);
    let dice = seed.map_or(Dice::Xorshift(x), |s| Dice::ChaCha(arena_dice::Dice::at(s, x)));
    let n = u32::from_le_bytes(b.get(8..12)?.try_into().ok()?) as usize;
    let position = b.get(12..12usize.checked_add(n)?)?;
    let rest = &b[12 + n..];
    let (salt, module) = if salted { (Some(rest.get(..32)?.try_into().ok()?), &rest[32..]) } else { (None, rest) };
    Some(Decoded { position, dice, salt, module })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_state_and_an_input_give_the_same_dice_back() {
        let (mut new, mut old) = (Dice::of("chacha20", &"07".repeat(32).into()).unwrap(), Dice::of("xorshift64*", &42.into()).unwrap());
        assert_eq!((new.state(), old.state()), ("07".repeat(32) + &"0".repeat(16), "000000000000002a".to_string()));
        for d in [&mut new, &mut old] {
            (0..20).for_each(|_| drop(d.roll(0, 9)));
            let (a, salt) = (d.state(), [3; 32]);
            for s in [None, Some(&salt)] {
                let b = encode(b"position", d, b"module", s);
                let x = decode(&b).unwrap();
                assert_eq!((x.dice.state(), x.position, x.module, x.salt.as_ref()), (a.clone(), &b"position"[..], &b"module"[..], s));
            }
            let mut e = Dice::from_state(&a).unwrap();
            assert!((0..20).all(|_| d.roll(0, 9) == e.roll(0, 9)) && d.state() == e.state());
        }
        assert_eq!(new.state()[64..], *"0000000000000028");
        // An older turn's input is what it always was.
        assert_eq!(encode(b"p", &Dice::Xorshift(1), b"m", None), b"\0\x01\0\0\0\0\0\0\0\x01\0\0\0pm");
        for bad in ["", "0", &"0".repeat(16), &"0".repeat(64), &"0A".repeat(40), &"+".repeat(16)] {
            assert!(Dice::from_state(bad).is_none(), "{bad}");
        }
        assert!(decode(&[4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]).is_none() && Dice::of("chacha20", &42.into()).is_err() && Dice::of("xorshift64*", &"2a".into()).is_err());
    }
}
