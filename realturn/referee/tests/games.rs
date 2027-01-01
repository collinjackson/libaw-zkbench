//! The remote seat's turns are ones the proven program plays the same way, whatever the seat sends.
use libaw::actions::Action;
use libaw_turn::{decide::Player, real};
use proof_referee::{provable, request, turns, Game};
use serde_json::{json, Value};

const BOT: &[u8] = include_bytes!("../opponents/greedy.wasm");

/// A game in which the remote seat answers with `answer(n, what the module picks)`.
fn game(seed: u64, answer: impl Fn(usize, Result<Action, String>) -> Result<Action, String>) -> Value {
    let (mut me, mut other) = (Player::new(BOT).unwrap(), Player::new(BOT).unwrap());
    let start = serde_json::from_str(include_str!("../start.json")).unwrap();
    let mut g = Game::new("g", &start, &format!("{seed:064x}"), json!({"name": "g"}), json!({"102": {"kind": "proofs"}, "101": {"kind": "open"}})).unwrap();
    for n in 0.. {
        g.open_moves(&mut other).unwrap();
        if g.over().is_some() {
            break;
        }
        let a = answer(n, me.decide(&g.view()));
        g.answer(a).unwrap();
    }
    g.record(None)
}

/// Whether the proven program, run with the module, gives exactly the turn in the record.
fn proves(rec: &Value, k: usize) -> bool {
    let all = turns(rec).unwrap();
    let (t, r) = (&all[k], request(rec, &all, k, "c", "p"));
    let p = real::play(&t.before, real::Dice::from_state(&t.dice).unwrap(), BOT, None, realturn::sha, || 0).unwrap().journal;
    p.actions == t.actions && json!(p.position_after) == r["position_after"]
}

#[test]
fn an_honest_seats_turns_can_all_be_proven() {
    for seed in [1, 2] {
        let rec = game(seed, |_, a| a);
        let own = provable(&turns(&rec).unwrap(), 102);
        assert!(own.len() > 10 && own.iter().all(|&k| proves(&rec, k)), "seed {seed}");
        assert_eq!(rec["final_state"], rec["moves"].as_array().unwrap().last().unwrap()["state"]);
    }
}

#[test]
fn an_illegal_answer_ends_the_turn_and_doesnt_hide_it() {
    // From the tenth decision on, every second answer is none at all.
    let rec = game(3, |n, a| if n > 10 && n % 2 == 1 { Err("by hand".into()) } else { a });
    let all = turns(&rec).unwrap();
    let (own, struck) = (provable(&all, 102), rec["moves"].as_array().unwrap().iter().filter(|m| !m["strike"].is_null()).count());
    assert_eq!(own.len(), all.iter().filter(|t| t.seat == 102).count());
    assert!(struck > 3 && own.iter().filter(|&&k| !proves(&rec, k)).count() > 3);
}

#[test]
fn a_changed_record_is_refused() {
    let rec = game(1, |_, a| a);
    assert!(turns(&rec).is_ok());
    for (at, v) in [("/seed", json!("0".repeat(63) + "2")), ("/seed", json!(1)), ("/moves/3/state", json!("0")), ("/moves/0/seat", json!(102)), ("/moves/2/action", json!({"type": "end_turn"})), ("/luck", json!("none")), ("/luck", json!("xorshift64*"))] {
        let mut r = rec.clone();
        *r.pointer_mut(at).unwrap() = v;
        assert!(turns(&r).is_err(), "{at}");
    }
}

#[test]
fn what_it_wont_play() {
    let start: Value = serde_json::from_str(include_str!("../start.json")).unwrap();
    let seats = json!({"102": {"kind": "proofs"}, "101": {"kind": "open"}});
    for (at, v, seats) in [("/fog", json!(true), seats.clone()), ("/dives", json!(true), seats), ("/fog", json!(false), json!({"102": {"kind": "proofs"}, "103": {"kind": "open"}}))] {
        let mut s = start.clone();
        *s.pointer_mut(at).unwrap() = v;
        assert!(Game::new("g", &serde_json::from_value(s).unwrap(), &"1".repeat(64), Value::Null, seats).is_err(), "{at}");
    }
}
