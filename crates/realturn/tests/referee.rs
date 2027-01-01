//! The proven program against the Arena's own referee sandbox (wasmtime), over the whole game:
//! the same action at every decision. It prints how many used the same fuel.
//!   GAME=... SEED=... SEAT1=... SEAT2=... cargo test --release -p realturn -- --nocapture --ignored
use arena::bot::{ask_fuel, Limits, WasmBot};
use libaw::{fog, sim};
use libaw_turn::real::FUEL_PER_ACTION;
use std::time::Instant;

#[test]
fn rules_match_the_arenas() {
    assert_eq!(FUEL_PER_ACTION, Limits::default().fuel_per_action);
    for (kind, legal, bytes) in [(0, 7, 140), (6, 90, 4), (5, 3, 12345)] {
        assert_eq!(libaw_turn::ask_fuel(kind, legal, bytes), ask_fuel(kind, legal, bytes));
    }
}

#[test]
#[ignore = "needs a game record and its modules"]
fn same_actions_and_fuel_as_wasmtime() {
    let var = |k: &str| std::env::var(k).unwrap();
    let game = realturn::read_game(&std::fs::read(var("GAME")).unwrap()).unwrap();
    let mods = [std::fs::read(var("SEAT1")).unwrap(), std::fs::read(var("SEAT2")).unwrap()];
    let n = game["turns"].as_array().unwrap().len();
    let turns = realturn::replay(&game, var("SEED").parse().unwrap(), [&mods[0], &mods[1]], n - 1).unwrap();
    let mut bots = [WasmBot::new("1", &mods[0], Limits::default()).unwrap(), WasmBot::new("2", &mods[1], Limits::default()).unwrap()];
    let (mut decisions, mut same_fuel) = (0, 0);
    for (k, t) in turns.iter().enumerate() {
        let mut s = t.start.clone();
        let seat = s.players.iter().position(|p| p.id == s.current).unwrap();
        let mut dice = t.dice.clone();
        let time = Instant::now();
        let mut out = vec![];
        for _ in 0..t.trace.journal.actions.len() {
            let r = bots[seat].act(fog::player_view(&s, s.current));
            let a = r.action.unwrap().unwrap();
            sim::step(&mut s, &a, &mut |lo, hi| dice.roll(lo, hi)).unwrap();
            out.push((libaw::awbw::action_to_contract(&a), r.fuel_used));
        }
        let ms = time.elapsed().as_secs_f64() * 1e3;
        for (i, (a, f)) in out.iter().enumerate() {
            assert_eq!(*a, t.trace.journal.actions[i], "turn {k}, action {i}");
            decisions += 1;
            same_fuel += (*f == t.trace.fuel[i]) as u32;
        }
        println!("turn {k}: {} actions, wasmtime {ms:.2} ms, fuel wasmtime {} wasmi {}", out.len(), out.iter().map(|x| x.1).sum::<u64>(), t.trace.fuel.iter().sum::<u64>());
    }
    println!("{decisions} decisions, all the same action; {same_fuel} with the same fuel");
}
