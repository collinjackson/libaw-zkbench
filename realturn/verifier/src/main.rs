// Verifies a proof of one bot turn against the game's public record.
//   verify-turn PROOF GAME.json TURN SEED SEAT1.wasm SEAT2.wasm [--image-id HEX] [--salt HEX] [--tamper]
// Give - for a module you don't have (a hidden one): the game then can't be replayed, so the dice
// before the turn aren't checked. With the module and --salt, the commitment is opened and checked.
// TURN counts the record's turns from 0. PROOF is a RISC Zero receipt (bincode).
use libaw_turn::real::{Journal, ModuleId, FORMAT};
use realturn::{read_game, recorded_start, replay, sha};
use risc0_zkvm::{sha::Digest, Receipt};
use serde_json::Value;
use std::time::Instant;

/// The guest's image id, from a reproducible build of realturn/guest (README.md).
const IMAGE_ID: &str = include_str!("../../IMAGE_ID");

type Res<T> = Result<T, String>;

fn check(ok: bool, what: &str) -> Res<()> {
    if ok { Ok(()) } else { Err(what.to_string()) }
}

/// The proof itself: a genuine receipt of the pinned program with this journal.
fn receipt(bytes: &[u8], id: &str) -> Res<Journal> {
    let r: Receipt = bincode::deserialize(bytes).map_err(|e| format!("not a receipt: {e}"))?;
    proven(&r, id)
}
fn proven(r: &Receipt, id: &str) -> Res<Journal> {
    let id = id.trim();
    let bytes: Option<Vec<u8>> = (0..64).step_by(2).map(|i| u8::from_str_radix(id.get(i..i + 2)?, 16).ok()).collect();
    let id = Digest::from(<[u8; 32]>::try_from(bytes.ok_or("bad image id")?).unwrap());
    r.verify(id).map_err(|e| format!("the proof doesn't verify: {e}"))?;
    let j: Journal = serde_json::from_slice(&r.journal.bytes).map_err(|e| e.to_string())?;
    check(j.format == FORMAT, "unknown journal format")?;
    Ok(j)
}

/// The actions as the record's own events tell them, so the two can be compared.
fn told(game: &Value, k: usize) -> Vec<String> {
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
fn proven_events(actions: &[Value]) -> Vec<String> {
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

/// The journal against the public record: this module, position, dice and actions.
fn matches(j: &Journal, game: &Value, k: usize, seed: u64, mods: [&[u8]; 2], salt: Option<&[u8]>) -> Res<()> {
    let start = recorded_start(game, k)?;
    let next = recorded_start(game, k + 1)?;
    check(j.seat == start.current as u32 && j.day == start.day as u32, "the proof is for another turn")?;
    check(j.position_before == sha(&arena_abi::view_bytes(&start)), "the proof starts from another position than the record's")?;
    check(j.view == sha(&arena_abi::view_bytes(&libaw::fog::player_view(&start, start.current))), "the bot was shown another view")?;
    let seat = start.players.iter().position(|p| p.id == start.current).ok_or("no seat")?;
    match (&j.module, salt) {
        (ModuleId::Sha256(h), _) => check(*h == sha(mods[seat]), "the proof is for another module")?,
        (ModuleId::SaltedSha256(h), Some(s)) => check(*h == sha(&[s, mods[seat]].concat()), "the commitment isn't to this module and salt")?,
        (ModuleId::SaltedSha256(_), None) => {}
    }
    check(proven_events(&j.actions) == told(game, k), "the proven actions aren't the record's")?;
    check(j.position_after == sha(&arena_abi::view_bytes(&next)), "the proven turn doesn't end in the record's next position")?;
    check(j.strikes == 0, "the turn has strikes")?;
    if mods.iter().any(|m| m.is_empty()) {
        return Ok(());
    }
    // The dice at this point of the game, from replaying it from its seed.
    let turns = replay(game, seed, mods, k)?;
    check(j.dice_before == format!("{:016x}", turns[k].dice), "the dice aren't the game's")
}

fn main() {
    let mut a: Vec<String> = std::env::args().skip(1).collect();
    let mut opt = |f: &str, n: usize| a.iter().position(|x| x == f).map(|i| a.drain(i..=i + n).last().unwrap());
    let id = opt("--image-id", 1).unwrap_or(IMAGE_ID.to_string());
    let tamper = opt("--tamper", 0).is_some();
    let salt: Option<Vec<u8>> = opt("--salt", 1).map(|h| (0..h.len() / 2).map(|i| u8::from_str_radix(&h[2 * i..2 * i + 2], 16).unwrap()).collect());
    let bytes = std::fs::read(&a[0]).unwrap();
    let game = read_game(&std::fs::read(&a[1]).unwrap()).unwrap();
    let (k, seed): (usize, u64) = (a[2].parse().unwrap(), a[3].parse().unwrap());
    let read = |p: &str| if p == "-" { vec![] } else { std::fs::read(p).unwrap() };
    let mods = [read(&a[4]), read(&a[5])];
    let mods = [&mods[0][..], &mods[1][..]];

    let t = Instant::now();
    let j = receipt(&bytes, &id).unwrap_or_else(|e| die(&e));
    println!("ok    the proof verifies ({} bytes, {:.1} ms) for program {}", bytes.len(), t.elapsed().as_secs_f64() * 1e3, id.trim());
    if let (ModuleId::SaltedSha256(h), None) = (&j.module, &salt) {
        println!("note  the module is hidden: the proof names only its commitment {h}");
    }
    matches(&j, &game, k, seed, mods, salt.as_deref()).unwrap_or_else(|e| die(&e));
    let what = if mods.iter().any(|m| m.is_empty()) { "position, view" } else { "module, position, view, dice" };
    println!("ok    {what}, {} actions and the position after all match the public record (day {}, seat {})", j.actions.len(), j.day, j.seat);
    if tamper {
        tampering(&bytes, &id, &j, &game, k, seed, mods, salt.as_deref());
    }
    println!("RESULT: OK");
}

fn die(e: &str) -> ! {
    println!("FAIL  {e}\nRESULT: FAILED");
    std::process::exit(1)
}

/// Each of these must fail.
#[allow(clippy::too_many_arguments)]
fn tampering(bytes: &[u8], id: &str, j: &Journal, game: &Value, k: usize, seed: u64, mods: [&[u8]; 2], salt: Option<&[u8]>) {
    let real: Receipt = bincode::deserialize(bytes).unwrap();
    let forged = |edit: &dyn Fn(&mut Journal)| {
        let (mut r, mut j) = (real.clone(), j.clone());
        edit(&mut j);
        r.journal.bytes = serde_json::to_vec(&j).unwrap();
        proven(&r, id).map(|_| ())
    };
    let fails = |what: &str, r: Res<()>| match r {
        Err(e) => println!("ok    refused: {what} ({e})"),
        Ok(()) => die(&format!("ACCEPTED: {what}")),
    };
    // The control: the same steps with nothing changed must pass.
    forged(&|_| ()).unwrap_or_else(|e| die(&format!("the untouched proof failed: {e}")));
    println!("ok    accepted: the proof taken apart and put back together unchanged");
    fails("one action changed in the proof's output", forged(&|j| {
        let n = j.actions.len();
        j.actions.swap(0, n - 2);
    }));
    fails("one action removed", forged(&|j| drop(j.actions.remove(0))));
    fails("another module's hash in the output", forged(&|j| j.module = ModuleId::Sha256("0".repeat(64))));
    fails("another starting position in the output", forged(&|j| j.position_before = "0".repeat(64)));
    let mut bad = bytes.to_vec();
    let mid = bad.len() / 2;
    bad[mid] ^= 1;
    fails("one bit of the proof flipped", receipt(&bad, id).map(|_| ()));
    let mut other: Vec<u8> = id.trim().bytes().collect();
    other[0] = if other[0] == b'0' { b'1' } else { b'0' };
    fails("another program's id", receipt(bytes, std::str::from_utf8(&other).unwrap()).map(|_| ()));
    let seat = recorded_start(game, k).map(|s| s.players.iter().position(|p| p.id == s.current).unwrap()).unwrap();
    let mut m = mods[seat].to_vec();
    if let Some(b) = m.last_mut() {
        *b ^= 1;
    }
    let mut changed = mods;
    changed[seat] = &m;
    if !m.is_empty() && (matches!(j.module, ModuleId::Sha256(_)) || salt.is_some()) {
        fails("the module with one byte changed", matches(j, game, k, seed, changed, salt));
    }
    fails("the proof offered for another turn of the same seat", matches(j, game, k + 2, seed, mods, salt));
    let mut g = game.clone();
    let steps = g["turns"][k]["steps"].as_array_mut().unwrap();
    steps.swap(0, 1);
    fails("a record with two of the turn's actions swapped", matches(j, &g, k, seed, mods, salt));
}
