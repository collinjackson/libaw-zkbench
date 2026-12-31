// The same turn as ../../../guest, with Greedy compiled to RISC-V instead of interpreted: what the
// interpreter costs. For measuring only: it proves nothing about the published module.
#![allow(dead_code, unused_imports)]
mod greedy;
mod sdk;
use libaw::{actions::{is_legal, Action}, awbw::action_to_contract, fog, sim, state::State};
use libaw_turn::real::{decode, Dice, Journal, ModuleId, FORMAT};
use risc0_zkvm::guest::env;
use risc0_zkvm::sha::{Impl, Sha256};
use std::cell::RefCell;
use std::io::Read;

thread_local!(static SEEN: RefCell<Option<(State, Vec<Action>)>> = const { RefCell::new(None) });
fn ask(kind: i32, arg: i32) -> Vec<u8> {
    SEEN.with_borrow(|s| s.as_ref().map(|(v, l)| arena_abi::answer(v, l, kind, arg)).unwrap())
}
fn sha(b: &[u8]) -> String {
    Impl::hash_bytes(b).to_string()
}

fn main() {
    let mut buf = Vec::new();
    env::stdin().read_to_end(&mut buf).unwrap();
    let d = decode(&buf).expect("a malformed input");
    let mut s: State = postcard::from_bytes(d.position).unwrap();
    let (me, day, mut dice) = (s.current, s.day, Dice(d.dice));
    let view = sha(&arena_abi::view_bytes(&fog::player_view(&s, me)));
    let mut actions = vec![];
    let mut bot = 0;
    loop {
        let seen = fog::player_view(&s, me);
        let legal = arena_abi::legal(&seen);
        SEEN.set(Some((seen, legal)));
        let t = env::cycle_count();
        let i = greedy::pick(me as u32);
        bot += env::cycle_count() - t;
        let a = SEEN.with_borrow(|x| arena_abi::resolve(&x.as_ref().unwrap().1, i)).unwrap();
        assert!(is_legal(&s, &a));
        sim::step(&mut s, &a, &mut |lo, hi| dice.roll(lo, hi)).unwrap();
        actions.push(action_to_contract(&a));
        if a == Action::EndTurn {
            break;
        }
    }
    let j = Journal {
        format: FORMAT.to_string(), module: ModuleId::Sha256(sha(d.module)), position_before: sha(d.position), view,
        position_after: sha(&arena_abi::view_bytes(&s)), dice_before: format!("{:016x}", d.dice), dice_after: format!("{:016x}", dice.0),
        seat: me as u32, day: day as u32, actions, strikes: 0,
    };
    env::commit_slice(&serde_json::to_vec(&j).unwrap());
    env::log(&format!("bot cycles {bot}"));
}
