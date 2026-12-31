// The interpreter fuel a bot needs for the turn in a guest input, for estimating proof costs.
//   fuel INPUT.bin BOT.wasm...
use std::time::Instant;
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let input = std::fs::read(&a[0]).unwrap();
    let d = libaw_turn::real::decode(&input).unwrap();
    if a.len() == 2 {
        asks(&d);
    }
    for f in &a[1..] {
        let m = std::fs::read(f).unwrap();
        let t = Instant::now();
        let r = libaw_turn::real::play(d.position, d.dice, &m, None, realturn::sha, || 0).unwrap();
        println!("{f}: {} actions, {} strikes, fuel {}, wasmi {:.3}s", r.fuel.len(), r.journal.strikes, r.fuel.iter().sum::<u64>(), t.elapsed().as_secs_f64());
    }
}

/// How much of awbw-sim-greedy's fuel is the flat price of its questions (it asks these six at
/// every decision), so the rest is WebAssembly it ran.
fn asks(d: &libaw_turn::real::Decoded) {
    use libaw::{awbw::action_from_contract, fog, sim, state::State};
    let mut s: State = postcard::from_bytes(d.position).unwrap();
    let j = libaw_turn::real::play(d.position, d.dice, d.module, None, realturn::sha, || 0).unwrap().journal;
    let mut dice = libaw_turn::real::Dice(d.dice);
    let (mut fuel, mut bytes, mut legals) = (0, 0, 0);
    for a in &j.actions {
        let v = fog::player_view(&s, s.current);
        let legal = arena_abi::legal(&v);
        legals += legal.len();
        for kind in [0, 3, 3, 4, 2, 1] {
            let n = arena_abi::answer(&v, &legal, kind, 0).len();
            bytes += n;
            fuel += libaw_turn::ask_fuel(kind, legal.len(), n);
        }
        let a = action_from_contract(&s, a).unwrap();
        sim::step(&mut s, &a, &mut |lo, hi| dice.roll(lo, hi)).unwrap();
    }
    println!("{} decisions, {legals} legal actions, {bytes} bytes of answers, {fuel} fuel for them", j.actions.len());
}
