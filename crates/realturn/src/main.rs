// Replays a public Arena game natively and prints a line per turn.
//   realturn GAME.json SEED SEAT1.wasm SEAT2.wasm [--input K OUT] [--salt HEX32] [--moves OUT.json]
// --input writes turn K's guest input (with a private module when a salt is given).
// --moves writes every turn's actions, for replaying the game without the modules (record::walk).
use std::time::Instant;
fn main() {
    let mut a: Vec<String> = std::env::args().skip(1).collect();
    let mut take = |f: &str, n: usize| a.iter().position(|x| x == f).map(|i| a.drain(i..=i + n).skip(1).collect::<Vec<_>>());
    let input = take("--input", 2);
    let moves = take("--moves", 1);
    let salt = take("--salt", 1).map(|v| -> [u8; 32] {
        (0..32).map(|i| u8::from_str_radix(&v[0][2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<_>>().try_into().unwrap()
    });
    let game = realturn::read_game(&std::fs::read(&a[0]).unwrap()).unwrap();
    let mods = [std::fs::read(&a[2]).unwrap(), std::fs::read(&a[3]).unwrap()];
    let n = game["turns"].as_array().unwrap().len();
    let turns = realturn::replay(&game, a[1].parse().unwrap(), [&mods[0], &mods[1]], n - 1).unwrap();
    for (k, t) in turns.iter().enumerate() {
        let time = Instant::now();
        let seat = t.start.players.iter().position(|p| p.id == t.start.current).unwrap();
        libaw_turn::real::play(&t.position, t.dice.clone(), &mods[seat], None, realturn::sha, || 0).unwrap();
        let ms = time.elapsed().as_secs_f64() * 1e3;
        let f = &t.trace.fuel;
        println!("turn {k}: day {} seat {} units {} actions {} strikes {} fuel {} (most {}) wasmi {ms:.1} ms", t.start.day, t.start.current, t.start.units.len(), f.len(), t.trace.journal.strikes, f.iter().sum::<u64>(), f.iter().max().unwrap());
    }
    println!("every turn ends in the position the record has next");
    if let Some(v) = moves {
        let all: Vec<_> = turns.iter().map(|t| t.trace.journal.actions.clone()).collect();
        let walked = realturn::record::walk(&game, a[1].parse().unwrap(), &all).unwrap();
        for (e, t) in walked.iter().zip(&turns) {
            assert!(e.after == t.trace.journal.position_after && e.dice_after == t.trace.journal.dice_after);
        }
        std::fs::write(&v[0], serde_json::to_vec(&all).unwrap()).unwrap();
    }
    if let Some(v) = input {
        let k: usize = v[0].parse().unwrap();
        let t = &turns[k];
        let seat = t.start.players.iter().position(|p| p.id == t.start.current).unwrap();
        std::fs::write(&v[1], libaw_turn::real::encode(&t.position, &t.dice, &mods[seat], salt.as_ref())).unwrap();
        // What a guest must output: the journal itself, and its hash (the Binary Jolt guest's output).
        let out = libaw_turn::real::play(&t.position, t.dice.clone(), &mods[seat], salt.as_ref(), realturn::sha, || 0).unwrap();
        let journal = serde_json::to_vec(&out.journal).unwrap();
        std::fs::write(format!("{}.journal", v[1]), &journal).unwrap();
        std::fs::write(format!("{}.journal.sha256", v[1]), <sha2::Sha256 as sha2::Digest>::digest(&journal)).unwrap();
        println!("{}", serde_json::to_string_pretty(&out.journal).unwrap());
    }
}
