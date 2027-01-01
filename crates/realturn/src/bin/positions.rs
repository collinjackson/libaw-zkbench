// Plays games between two modules from a start position, and writes the positions of one span of
// days as the qualifying turns Battle Lab hands out (realturn/kit/README.md).
//   positions START.json A.wasm B.wasm GAMES FIRST_DAY LAST_DAY > positions.json
// START is a libaw state (`arena start`). Every position is a turn both modules can act in.
use arena_abi::view_bytes;
use libaw::state::State;
use libaw_turn::real::{play, Dice};
use serde_json::json;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let v: serde_json::Value = serde_json::from_slice(&std::fs::read(&a[0]).unwrap()).unwrap();
    let start: State = serde_json::from_value(if v["state"].is_object() { v["state"].clone() } else { v }).unwrap();
    let mods = [std::fs::read(&a[1]).unwrap(), std::fs::read(&a[2]).unwrap()];
    let n = |i: usize| a[i].parse::<u64>().unwrap();
    let mut out = vec![];
    for g in 0..n(3) {
        let (mut s, mut dice) = (start.clone(), Dice::old(realturn_seed(g)));
        while (s.day as u64) <= n(5) && libaw::sim::winner(&s).is_none() {
            let seat = s.players.iter().position(|p| p.id == s.current).unwrap();
            let p = view_bytes(&s);
            let t = play(&p, dice.clone(), &mods[(seat + g as usize) % 2], None, realturn::sha, || 0).unwrap();
            if s.day as u64 >= n(4) {
                let both: Vec<_> = mods.iter().map(|m| play(&p, dice.clone(), m, None, realturn::sha, || 0).unwrap()).collect();
                if both.iter().all(|t| t.journal.actions.len() > 3 && t.journal.strikes == 0) {
                    out.push(json!({"sha256": realturn::sha(&p), "position": hex(&p), "seat": s.current, "day": s.day}));
                    eprintln!("game {g} day {} seat {}: {} units, {:.1} million fuel", s.day, s.current, s.units.len(), both[0].fuel.iter().sum::<u64>() as f64 / 1e6);
                }
            }
            (s, dice) = (t.after, t.dice);
        }
    }
    println!("{}", serde_json::to_string(&out).unwrap());
}
fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}
fn realturn_seed(g: u64) -> u64 {
    u64::from_str_radix(&realturn::sha(format!("positions/{g}").as_bytes())[..16], 16).unwrap()
}
