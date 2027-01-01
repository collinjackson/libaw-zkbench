//! proof-referee play OPEN.wasm [START.json]
//!   stdin, a JSON object a line: first {"game", "seed": "16 hex digits", "seats", "moves"?}, then answers
//!   {"n", "action": an action, or null for none}, or {"lost": why} to end the game against the remote seat.
//!   stdout: {"n", "day", "seat", "view": base64} for each decision of the remote seat, and last {"record"}.
//!   "moves" resumes a game after a restart: the remote seat's answers so far are played again.
//! proof-referee turns RECORD.json SEAT                          the numbers of the turns that can be proven
//! proof-referee turns RECORD.json SEAT COMMITMENT PROGRAM N...  those turns as requests, one a line
//!
//! It reads no network and no clock: the relay keeps the time and holds the keys.
use base64::{engine::general_purpose::STANDARD, Engine};
use libaw::state::State;
use libaw_turn::decide::Player;
use proof_referee::{provable, request, turns, Game};
use serde_json::{json, Value};
use std::io::{BufRead, Write};

type Res<T> = Result<T, String>;
const START: &str = include_str!("../start.json");

fn read(p: &str) -> Res<Vec<u8>> {
    std::fs::read(p).map_err(|e| format!("{p}: {e}"))
}
fn say(v: Value) -> Res<()> {
    let mut o = std::io::stdout().lock();
    writeln!(o, "{v}").and_then(|_| o.flush()).map_err(|e| e.to_string())
}

fn play(open: &str, start: Option<&str>) -> Res<()> {
    let start: State = match start {
        Some(p) => serde_json::from_slice(&read(p)?),
        None => serde_json::from_str(START),
    }
    .map_err(|e| format!("start: {e}"))?;
    let mut bot = Player::new(&read(open)?)?;
    let mut lines = std::io::stdin().lock().lines();
    let mut next = || -> Res<Value> { serde_json::from_str(&lines.next().ok_or("stdin closed")?.map_err(|e| e.to_string())?).map_err(|e| e.to_string()) };
    let h = next()?;
    let seed = u64::from_str_radix(h["seed"].as_str().ok_or("no seed")?, 16).map_err(|e| e.to_string())?;
    let mut g = Game::new(h["game"].as_str().ok_or("no game")?, &start, seed, h["seats"].clone())?;
    let mut before = h["moves"].as_array().cloned().unwrap_or_default().into_iter();
    loop {
        g.open_moves(&mut bot)?;
        if g.over().is_some() {
            return say(json!({"record": g.record(None)}));
        }
        let v = match before.next() {
            Some(a) => a,
            None => {
                say(json!({"n": g.n(), "day": g.s.day, "seat": g.remote, "view": STANDARD.encode(g.view())}))?;
                let v = next()?;
                if let Some(why) = v["lost"].as_str() {
                    return say(json!({"record": g.record(Some(why))}));
                }
                if v["n"].as_u64() != Some(g.n() as u64) {
                    return Err(format!("an answer to {}, not {}", v["n"], g.n()));
                }
                v["action"].clone()
            }
        };
        let a = if v.is_null() { Err("no action".to_string()) } else { g.read(&v) };
        g.answer(a)?;
    }
}

fn turns_of(rec: &str, seat: &str, more: &[&str]) -> Res<()> {
    let rec: Value = serde_json::from_slice(&read(rec)?).map_err(|e| e.to_string())?;
    let (all, seat) = (turns(&rec)?, seat.parse().map_err(|_| "a seat")?);
    let own = provable(&all, seat);
    let [commitment, program, picks @ ..] = more else { return say(json!(own)) };
    for k in picks {
        let k = k.parse().ok().filter(|k| own.contains(k)).ok_or(format!("{k} isn't a turn of seat {seat}"))?;
        say(request(&rec, &all, k, commitment, program))?;
    }
    Ok(())
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let a: Vec<&str> = a.iter().map(String::as_str).collect();
    let r = match &a[..] {
        ["play", open] => play(open, None),
        ["play", open, start] => play(open, Some(start)),
        ["turns", rec, seat, more @ ..] => turns_of(rec, seat, more),
        _ => Err("proof-referee play OPEN.wasm [START.json] | turns RECORD.json SEAT [COMMITMENT PROGRAM N...]".into()),
    };
    if let Err(e) = r {
        eprintln!("proof-referee: {e}");
        std::process::exit(1)
    }
}
