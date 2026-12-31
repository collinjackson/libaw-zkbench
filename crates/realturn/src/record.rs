//! Checks a turn proof's journal against a game's public record, without running either bot: the
//! game's moves are replayed from its seed on libaw, and every turn has to end in the position the
//! record has next. What the native verifier and the demo page's WebAssembly share.
use crate::{recorded_start, sha};
use arena_abi::view_bytes;
use libaw::awbw::action_from_contract;
use libaw::{fog, sim};
use libaw_turn::real::{Dice, Journal, ModuleId};
use serde_json::Value;

type Res<T> = Result<T, String>;

pub fn check(ok: bool, what: &str) -> Res<()> {
    if ok { Ok(()) } else { Err(what.to_string()) }
}

/// What a turn's journal must say, from the record.
#[derive(Clone, Debug)]
pub struct Expected {
    pub seat: u32,
    pub day: u32,
    pub before: String,
    pub view: String,
    pub after: String,
    pub dice_before: String,
    pub dice_after: String,
    pub events: Vec<String>,
}

/// Replays the game from its seed with each turn's actions (`moves[k]`, the Arena's action format).
pub fn walk(game: &Value, seed: u64, moves: &[Vec<Value>]) -> Res<Vec<Expected>> {
    let n = game["turns"].as_array().map_or(0, Vec::len);
    check(n > 0 && moves.len() == n, "a list of moves for each turn is needed")?;
    let hex = |d: Dice| format!("{:016x}", d.0);
    let mut dice = Dice::new(seed);
    let mut out = vec![];
    for (k, actions) in moves.iter().enumerate() {
        let mut s = recorded_start(game, k)?;
        let start = view_bytes(&s);
        let events = told(game, k);
        check(proven_events(actions) == events, &format!("turn {k}: the moves aren't the record's"))?;
        let (seat, day, was) = (s.current as u32, s.day as u32, dice);
        let view = sha(&view_bytes(&fog::player_view(&s, s.current)));
        for a in actions {
            let a = action_from_contract(&s, a).map_err(|e| format!("turn {k}: {e}"))?;
            sim::step(&mut s, &a, &mut |lo, hi| dice.roll(lo, hi)).map_err(|e| format!("turn {k}: {e}"))?;
        }
        let after = view_bytes(&s);
        if k + 1 < n {
            check(after == view_bytes(&recorded_start(game, k + 1)?), &format!("turn {k} doesn't end in the record's next position"))?;
        } else {
            check(sim::winner(&s).is_some() == game["turns"][k]["over"].is_object(), "the game doesn't end as recorded")?;
        }
        out.push(Expected { seat, day, before: sha(&start), view, after: sha(&after), dice_before: hex(was), dice_after: hex(dice), events });
    }
    Ok(out)
}

/// The journal against what the record says of its turn. `module`: the bot's SHA-256.
pub fn journal_matches(j: &Journal, e: &Expected, module: &str) -> Res<()> {
    check(j.seat == e.seat && j.day == e.day, "the proof is for another turn")?;
    check(j.module == ModuleId::Sha256(module.to_string()), "the proof is for another bot")?;
    check(j.position_before == e.before, "the proof starts from another position than the record's")?;
    check(j.view == e.view, "the bot was shown another view")?;
    check(j.dice_before == e.dice_before && j.dice_after == e.dice_after, "the dice aren't the game's")?;
    check(proven_events(&j.actions) == e.events, "the proven moves aren't the record's")?;
    check(j.position_after == e.after, "the proven turn doesn't end in the record's next position")?;
    check(j.strikes == 0, "the turn has strikes")
}

/// The actions as the record's own events tell them, so the two can be compared.
pub fn told(game: &Value, k: usize) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for s in game["turns"][k]["steps"].as_array().into_iter().flatten() {
        out.push(match s["type"].as_str().unwrap_or("") {
            "move" => format!("move {} {}", s["unit_id"], s["path"]),
            "fire" => format!("fire {} at {}", s["attacker"]["unit_id"], s["defender"]["at"]),
            "capture" => format!("capture {}", s["at"]),
            "build" => format!("build {} at [{},{}]", s["unit"]["kind"], s["unit"]["x"], s["unit"]["y"]),
            "power" => format!("power super={}", s["super"]),
            "end" => "end".to_string(),
            t => format!("{t} {s}"),
        });
    }
    out
}

pub fn proven_events(actions: &[Value]) -> Vec<String> {
    let mut out = vec![];
    for a in actions {
        match a["type"].as_str().unwrap_or("") {
            "move" => {
                let path = a["path"].as_array().cloned().unwrap_or_default();
                if path.len() > 1 {
                    out.push(format!("move {} {}", a["unit_id"], a["path"]));
                }
                match a["then"]["type"].as_str().unwrap_or("") {
                    "wait" => {}
                    "attack" => out.push(format!("fire {} at {}", a["unit_id"], a["then"]["target"])),
                    "capture" => out.push(format!("capture {}", path.last().unwrap_or(&Value::Null))),
                    t => out.push(format!("{t} {a}")),
                }
            }
            "build" => out.push(format!("build {} at {}", a["unit"], a["at"])),
            "power" => out.push(format!("power super={}", a["power"] == "S")),
            "end_turn" => out.push("end".to_string()),
            t => out.push(format!("{t} {a}")),
        }
    }
    out
}
