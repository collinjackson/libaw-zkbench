//! local A.wasm B.wasm [GAMES] [RECORD.json]: games on this machine, seats swapped every other one. For trying a bot out:
//! the same rules as a game on Battle Lab, with no account and no proof.
use libaw_turn::decide::Player;
use proof_referee::Game;
use serde_json::json;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let file = |i: usize| std::fs::read(&a[i]).unwrap_or_else(|e| panic!("{}: {e}", a[i]));
    let (mut me, mut other) = (Player::new(&file(0)).unwrap(), Player::new(&file(1)).unwrap());
    let start = serde_json::from_str(include_str!("../../start.json")).unwrap();
    let (mut tally, games) = ([0; 3], a.get(2).map_or(10, |n| n.parse::<u64>().unwrap()));
    for n in 0..games {
        let (mine, theirs) = if n % 2 == 0 { (101, 102) } else { (102, 101) };
        let seats = json!({mine.to_string(): {"kind": "proofs", "name": a[0]}, theirs.to_string(): {"kind": "open", "name": a[1]}});
        let mut g = Game::new(&format!("local-{n}"), &start, &format!("{:064x}", n * 7919 + 1), serde_json::Value::Null, seats).unwrap();
        loop {
            g.open_moves(&mut other).unwrap();
            if g.over().is_some() {
                break;
            }
            let d = me.decide(&g.view());
            g.answer(d).unwrap();
        }
        let r = g.record(None);
        let won = r["result"]["winners"].as_array().unwrap();
        let w = if won.is_empty() { 1 } else if won[0] == mine.to_string() { 0 } else { 2 };
        tally[w] += 1;
        let strikes = r["moves"].as_array().unwrap().iter().filter(|m| m["seat"] == mine && !m["strike"].is_null()).count();
        println!("game {n}, seat {mine}: {} on day {} ({}), {} moves, {strikes} strikes", ["won", "drawn", "lost"][w], r["result"]["day"], r["result"]["reason"].as_str().unwrap(), g.n());
        if let Some(p) = a.get(3) {
            std::fs::write(p, r.to_string()).unwrap();
        }
    }
    println!("{} won, {} drawn, {} lost", tally[0], tally[1], tally[2]);
}
