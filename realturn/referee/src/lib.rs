//! A game between a bot on its author's machine (the remote seat) and an open WebAssembly bot, and
//! afterwards the remote seat's turns as requests for proofs.
//!
//! The referee plays by the rules of the proven program (`libaw_turn::real::play`), so that every
//! turn the remote seat's module could have played can be proven: the same libaw, legal list, dice
//! and action limit, and an answer that isn't legal ends the turn. A strike therefore doesn't
//! excuse a turn from being drawn. If it did, an author could play a turn by hand and end it with an
//! illegal answer.
use arena_abi::view_bytes;
use base64::{engine::general_purpose::STANDARD, Engine};
use libaw::actions::Action;
use libaw::awbw::{action_from_contract, action_to_contract};
use libaw::{fog, sim, state::State, view::state_hash};
use libaw_turn::decide::Player;
use libaw_turn::real::{Dice, MAX_ACTIONS};
use serde_json::{json, Value};

/// What the record calls the dice (libaw-arena crates/dice).
pub const LUCK: &str = "chacha20";

pub const MAX_DAYS: u32 = 30;

pub struct Game {
    pub s: State,
    dice: Dice,
    this_turn: u32,
    moves: Vec<Value>,
    head: Value,
    pub remote: u32,
}

impl Game {
    /// `seed`: 64 hex digits; `draw`: where it comes from, for the record (libaw-arena docs/observations.md). `seats`: {"ID": {"kind": "proofs" | "open", "name", ...}}, one of each kind.
    pub fn new(game: &str, start: &State, seed: &str, draw: Value, seats: Value) -> Result<Game, String> {
        let of = |k: &str| -> Option<u32> { seats.as_object()?.iter().find(|(_, v)| v["kind"] == k)?.0.parse().ok() };
        let (Some(remote), Some(open)) = (of("proofs"), of("open")) else { return Err("one seat of each kind".into()) };
        if start.players.len() != 2 || [remote, open].iter().any(|p| !start.players.iter().any(|q| q.id as u32 == *p)) {
            return Err("the seats aren't the start's two players".into());
        }
        // Things a seat can't see make legal answers the engine refuses, and such a turn can't be proven.
        if start.fog || start.dives {
            return Err("fog and dives aren't supported".into());
        }
        let dice = Dice::of(LUCK, &json!(seed))?;
        let mut g = Game {
            s: start.clone(), dice, this_turn: 0, moves: vec![], remote,
            head: json!({"format": "libaw-arena-referee-record", "version": 1, "game": game, "seed": seed, "luck": LUCK,
                "max_days": MAX_DAYS, "day_limit": "most-properties", "obs": "view", "seats": seats, "start": start}),
        };
        if !draw.is_null() {
            g.head["draw"] = draw;
        }
        Ok(g)
    }

    pub fn over(&self) -> Option<Value> {
        // As in the Arena's records: ids as strings, and a draw's losers are everyone.
        let ids = |f: &dyn Fn(&str) -> bool| self.s.players.iter().filter(|p| f(&p.team)).map(|p| p.id.to_string()).collect::<Vec<_>>();
        let end = |w: Option<String>, reason: &str, day: u32| {
            let (won, lost) = w.map_or((vec![], ids(&|_| true)), |w| (ids(&|t| t == w), ids(&|t| t != w)));
            Some(json!({"winners": won, "losers": lost, "reason": reason, "day": day}))
        };
        if let Some(t) = sim::winner(&self.s) {
            return end(Some(t.to_string()), "rout or HQ", self.s.day as u32);
        }
        if self.s.day as u32 <= MAX_DAYS {
            return None;
        }
        let held = |id| self.s.buildings.values().filter(|b| b.owner == Some(id)).count();
        let (a, b) = (&self.s.players[0], &self.s.players[1]);
        let w = match held(a.id).cmp(&held(b.id)) {
            std::cmp::Ordering::Equal => None,
            std::cmp::Ordering::Greater => Some(a.team.to_string()),
            std::cmp::Ordering::Less => Some(b.team.to_string()),
        };
        end(w, "day limit", MAX_DAYS)
    }

    pub fn view(&self) -> Vec<u8> {
        view_bytes(&fog::player_view(&self.s, self.s.current))
    }
    pub fn remotes_turn(&self) -> bool {
        self.s.current as u32 == self.remote
    }
    /// The number of the next move: what an answer must name.
    pub fn n(&self) -> usize {
        self.moves.len()
    }

    /// Plays the seat to move's answer. None or an illegal one: the end of its turn.
    pub fn answer(&mut self, a: Result<Action, String>) -> Result<(), String> {
        let seat = self.s.current;
        let (a, strike) = match a {
            Ok(a) if arena_abi::legal(&fog::player_view(&self.s, seat)).contains(&a) => (a, None),
            Ok(_) => (Action::EndTurn, Some("not a legal action".to_string())),
            Err(e) => (Action::EndTurn, Some(e.chars().take(200).collect())),
        };
        let dice = &mut self.dice;
        sim::step(&mut self.s, &a, &mut |lo, hi| dice.roll(lo, hi)).map_err(|e| format!("the engine refused an action: {e}"))?;
        self.keep(seat as u32, &a, strike.map(|s| ("strike", json!(s))));
        // As in the proven program: after this many actions the referee ends the turn, with the low end of every roll.
        if self.this_turn == MAX_ACTIONS && sim::winner(&self.s).is_none() {
            sim::step(&mut self.s, &Action::EndTurn, &mut |lo: i32, _| lo).map_err(|e| e.to_string())?;
            self.keep(seat as u32, &Action::EndTurn, Some(("forced", json!(true))));
        }
        Ok(())
    }

    fn keep(&mut self, seat: u32, a: &Action, more: Option<(&str, Value)>) {
        let mut m = json!({"seat": seat, "action": action_to_contract(a), "state": state_hash(&self.s)});
        if let Some((k, v)) = more {
            m[k] = v;
        }
        self.moves.push(m);
        self.this_turn = if *a == Action::EndTurn { 0 } else { self.this_turn + 1 };
    }

    /// An answer as its author's kit sent it.
    pub fn read(&self, v: &Value) -> Result<Action, String> {
        action_from_contract(&fog::player_view(&self.s, self.s.current), v).map_err(|e| e.to_string())
    }

    pub fn open_moves(&mut self, bot: &mut Player) -> Result<(), String> {
        while self.over().is_none() && !self.remotes_turn() {
            let a = bot.decide(&self.view());
            self.answer(a)?;
        }
        Ok(())
    }

    /// The record. `lost`: why the remote seat lost without the board saying so ("no answer").
    pub fn record(&self, lost: Option<&str>) -> Value {
        let mut r = self.head.clone();
        r["result"] = match lost {
            Some(why) => json!({"winners": self.s.players.iter().filter(|p| p.id as u32 != self.remote).map(|p| p.id.to_string()).collect::<Vec<_>>(), "losers": [self.remote.to_string()], "reason": why, "day": self.s.day}),
            None => self.over().unwrap_or(Value::Null),
        };
        r["moves"] = json!(self.moves);
        r["final_state"] = json!(state_hash(&self.s));
        r
    }
}

pub struct Turn {
    pub seat: u32,
    pub day: u32,
    pub before: Vec<u8>,
    pub after: Vec<u8>,
    /// `Dice::state` as the turn began.
    pub dice: String,
    pub actions: Vec<Value>,
    done: bool,
}

/// A record's turns, by replaying it from its seed: one that doesn't replay is refused.
pub fn turns(rec: &Value) -> Result<Vec<Turn>, String> {
    if rec["format"] != "libaw-arena-referee-record" {
        return Err("not a referee record".into());
    }
    let mut s: State = serde_json::from_value(rec["start"].clone()).map_err(|e| format!("start: {e}"))?;
    let mut dice = Dice::of(rec["luck"].as_str().unwrap_or(""), &rec["seed"])?;
    let mut out: Vec<Turn> = vec![];
    for (i, m) in rec["moves"].as_array().ok_or("no moves")?.iter().enumerate() {
        let e = |e: String| format!("move {i}: {e}");
        if m["seat"].as_u64() != Some(s.current as u64) {
            return Err(e("not that seat's turn".into()));
        }
        if out.last().is_none_or(|t| t.done) {
            out.push(Turn { seat: s.current as u32, day: s.day as u32, before: view_bytes(&s), after: vec![], dice: dice.state(), actions: vec![], done: false });
        }
        let t = out.last_mut().unwrap();
        let a = action_from_contract(&s, &m["action"]).map_err(|x| e(x.to_string()))?;
        if m["forced"] == true {
            sim::step(&mut s, &a, &mut |lo: i32, _| lo)
        } else {
            sim::step(&mut s, &a, &mut |lo, hi| dice.roll(lo, hi))
        }
        .map_err(|x| e(x.to_string()))?;
        if m["state"] != json!(state_hash(&s)) {
            return Err(e("the state differs from the record's".into()));
        }
        t.actions.push(m["action"].clone());
        t.after = view_bytes(&s);
        t.done = a == Action::EndTurn || sim::winner(&s).is_some();
    }
    Ok(out)
}

/// The numbers of a seat's turns that can be proven: every finished one.
pub fn provable(all: &[Turn], seat: u32) -> Vec<usize> {
    (0..all.len()).filter(|&i| all[i].seat == seat && all[i].done).collect()
}

/// Turn `k` as `zk-bot prove` takes it, and as its receipt is checked.
pub fn request(rec: &Value, all: &[Turn], k: usize, commitment: &str, program: &str) -> Value {
    let t = &all[k];
    json!({"format": "libaw-turn-request-v1", "game": rec["game"], "turn": k, "commitment": commitment, "program": program,
        "position": STANDARD.encode(&t.before), "dice": t.dice, "seat": t.seat, "day": t.day,
        "actions": t.actions, "position_after": realturn::sha(&t.after)})
}
