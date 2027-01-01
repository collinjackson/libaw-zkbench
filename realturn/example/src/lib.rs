//! A small bot to start from. For each decision it scores every legal action and picks the best:
//! attacks that favor it, then captures, then builds, then moves toward something useful. Change the
//! scores, or replace `pick` altogether.
//!
//! What it has to work with: bot-abi.md in libaw-arena/docs. A decision sees only the position, with no
//! clock, no memory of earlier ones and no randomness. Its proving cost is the work it does, so it loops over
//! the legal list once and looks nothing up twice.
use arena_bot::{Legal, Unit, ATTACK, CAPTURE, END_TURN, KIND_BUILD, KIND_MOVE, WAIT};

// The unit types it knows, by libaw's numbers: the names in alphabetical order (capitals first), APC 0 to Tank 24.
const ARTILLERY: u8 = 2;
const INFANTRY: u8 = 11;
const MD_TANK: u8 = 13;
const MECH: u8 = 14;
const RECON: u8 = 19;
const TANK: u8 = 24;

fn foot(u: u8) -> bool {
    u == INFANTRY || u == MECH
}

/// Roughly how well `a` fights `d`, out of 10.
fn matchup(a: u8, d: u8) -> i32 {
    match (a, d) {
        (INFANTRY, d) => if foot(d) { 5 } else { 1 },
        (MECH, d) => if foot(d) { 6 } else { 5 },
        (RECON, d) => if foot(d) { 7 } else { 2 },
        (TANK, d) => if foot(d) { 7 } else if d == RECON || d == ARTILLERY { 8 } else { 5 },
        (MD_TANK, _) | (ARTILLERY, _) => 8,
        _ => 5,
    }
}

fn worth(u: u8) -> i32 {
    match u {
        INFANTRY => 1,
        MECH => 3,
        RECON => 4,
        ARTILLERY => 6,
        TANK => 7,
        _ => 12,
    }
}

fn pick(seat: u32) -> i32 {
    let (mine, theirs): (Vec<Unit>, Vec<Unit>) = arena_bot::units().into_iter().partition(|u| u.owner == seat);
    let feet = mine.iter().filter(|u| foot(u.unit_type)).count();
    let buildings = arena_bot::buildings();
    let ours = |t: (u8, u8)| buildings.iter().any(|b| b.owner == seat && (b.x, b.y) == t);
    // Buildings to take: not ours, and none of our units there already.
    let goals: Vec<(u8, u8)> = buildings.iter()
        .filter(|b| b.owner != seat && !mine.iter().any(|u| (u.x, u.y) == (b.x, b.y)))
        .map(|b| (b.x, b.y)).collect();
    let foes: Vec<(u8, u8)> = theirs.iter().map(|u| (u.x, u.y)).collect();
    let far = |a: (u8, u8), b: (u8, u8)| (a.0 as i32 - b.0 as i32).abs() + (a.1 as i32 - b.1 as i32).abs();
    let nearest = |to: (u8, u8), of: &[(u8, u8)]| of.iter().map(|t| far(to, *t)).min().unwrap_or(0);

    let score = |a: &Legal| -> i32 {
        match (a.kind, a.then) {
            (KIND_MOVE, ATTACK) => {
                let Some(t) = a.target.and_then(|t| theirs.iter().find(|u| (u.x, u.y) == t)) else { return -1 };
                let hp = mine.iter().find(|u| u.id == a.unit).map_or(0, |u| u.hp as i32);
                // What it may destroy, less what it may lose to the answer.
                let gain = matchup(a.unit_type, t.unit_type) * hp * worth(t.unit_type);
                let risk = if a.unit_type == ARTILLERY { 0 } else { matchup(t.unit_type, a.unit_type) * t.hp as i32 * worth(a.unit_type) / 2 };
                // An enemy on one of our buildings may be capturing it: always worth a shot.
                let thief = if foot(t.unit_type) && ours((t.x, t.y)) { 1000 } else { 0 };
                if gain + thief > risk { 3000 + thief + gain - risk } else { -1 }
            }
            (KIND_MOVE, CAPTURE) => 2000 - a.path_len as i32,
            (KIND_BUILD, _) => match a.unit_type {
                TANK => 1040,
                INFANTRY if feet < 8 => 1030,
                ARTILLERY => 1020,
                INFANTRY => 1010,
                _ => -1,
            },
            (KIND_MOVE, WAIT) => {
                let (Some(from), Some(to)) = (a.from, a.to) else { return -1 };
                let aims = if foot(a.unit_type) && !goals.is_empty() { &goals } else { &foes };
                // Only moves that get closer, so a turn always ends.
                let (now, then) = (nearest(from, aims), nearest(to, aims));
                if then < now { 500 - then } else { -1 }
            }
            _ => -1,
        }
    };
    let (mut best, mut at) = (0, END_TURN);
    for (i, a) in arena_bot::legal().iter().enumerate() {
        let s = score(a);
        if s > best {
            (best, at) = (s, i as i32);
        }
    }
    at
}
arena_bot::bot!(pick);
