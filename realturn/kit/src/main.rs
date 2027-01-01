//! zk-bot: what the author of a proving bot runs, on their own machine.
//!
//! Once for each version of your bot:
//!   zk-bot new BOT.wasm                        make a secret salt (BOT.wasm.salt) and print the commitment
//! With your bot's key in BATTLELAB_KEY:
//!   zk-bot play BOT.wasm                       play a game on Battle Lab from here
//!   zk-bot games                               your games, and the turns to prove
//!   zk-bot try BOT.wasm                        play the turns to prove again, and guess the proving time
//!   zk-bot prove BOT.wasm [--small]            prove them and send the proofs (the GPU build, on Linux with an NVIDIA GPU)
//! The same in steps, for a GPU on another machine, which then needs no key:
//!   zk-bot turns [GAME TURN]                   save the turns to prove, or any other of your turns, as files
//!   zk-bot try BOT.wasm TURN.json              play one without proving it, and guess the time
//!   zk-bot prove BOT.wasm TURN.json PROOF      prove it
//!        [--small]                             about half the GPU memory, more time
//!        [--anyway]                            even if the proof will be refused, to see that it is
//!   zk-bot check TURN.json PROOF               what Battle Lab checks when you send it
//!   zk-bot send TURN.json PROOF                send it
//!
//! The module and the salt are read here and go into the proof's private input; neither is in PROOF,
//! and neither is ever sent.
mod online;
use base64::Engine;
use libaw_turn::real::{play, Dice, ModuleId, Trace};
use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::io::Write;
use std::process::exit;
use turn_receipt::{Expect, PROGRAM};

/// Battle Lab's request for one turn.
#[derive(Deserialize)]
struct Turn {
    format: String,
    commitment: String,
    program: String,
    position: String,
    dice: String,
    seat: u32,
    day: u32,
    /// For a turn of a game that was played: what the bot did.
    actions: Option<Vec<Value>>,
    position_after: Option<String>,
}

type Res<T> = Result<T, String>;

fn sha(b: &[u8]) -> String {
    format!("{:x}", Sha256::digest(b))
}
fn read(p: &str) -> Res<Vec<u8>> {
    std::fs::read(p).map_err(|e| format!("{p}: {e}"))
}
fn salted(salt: &[u8], module: &[u8]) -> String {
    sha(&[salt, module].concat())
}

fn new(module: &str) -> Res<()> {
    let wasm = read(module)?;
    // The salt goes with one module: a second version needs its own, or the two commitments could be compared.
    let path = format!("{module}.salt");
    let mut salt = [0u8; 32];
    getrandom::fill(&mut salt).map_err(|e| e.to_string())?;
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    let mut f = o.open(&path).map_err(|e| format!("{path}: {e}. A salt that is in use must not be replaced"))?;
    f.write_all(salt.iter().map(|b| format!("{b:02x}")).collect::<String>().as_bytes()).map_err(|e| e.to_string())?;
    println!("commitment {}", salted(&salt, &wasm));
    eprintln!("Keep {module} and {path}, and show them to nobody. Without both you can't prove this bot's turns.");
    Ok(())
}

fn salt_of(module: &str) -> Res<[u8; 32]> {
    let path = format!("{module}.salt");
    let s = String::from_utf8(read(&path)?).map_err(|_| "a bad salt file")?;
    let s = s.trim();
    let b: Option<Vec<u8>> = (0..s.len()).step_by(2).map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok()).collect();
    b.and_then(|b| b.try_into().ok()).ok_or(format!("{path}: not 64 hex digits"))
}

fn turn(path: &str) -> Res<(Turn, Vec<u8>, Dice)> {
    let t: Turn = serde_json::from_slice(&read(path)?).map_err(|e| format!("{path}: {e}"))?;
    if t.format != "libaw-turn-request-v1" {
        return Err(format!("{path}: unknown format {}", t.format));
    }
    if t.program != PROGRAM.trim() {
        return Err(format!("this turn is for program {}, and this kit proves {}. Update the kit.", t.program, PROGRAM.trim()));
    }
    let position = base64::engine::general_purpose::STANDARD.decode(&t.position).map_err(|e| e.to_string())?;
    let dice = Dice::from_state(&t.dice).ok_or(format!("{path}: bad dice"))?;
    Ok((t, position, dice))
}

/// Plays the turn as the proven program does, and stops here if Battle Lab would refuse it.
fn dry(module: &str, path: &str, anyway: bool) -> Res<(Turn, Vec<u8>, Trace)> {
    let refuse = |why: &str| if anyway { Ok(eprintln!("zk-bot: {why}")) } else { Err(why.to_string()) };
    let (t, position, dice) = turn(path)?;
    let (wasm, salt) = (read(module)?, salt_of(module)?);
    if salted(&salt, &wasm) != t.commitment {
        refuse("this module and salt aren't the bot you registered: the commitment differs")?;
    }
    let r = play(&position, dice.clone(), &wasm, Some(&salt), sha, || 0)?;
    let (n, fuel) = (r.journal.actions.len(), r.fuel.iter().sum::<u64>() as f64 / 1e6);
    println!("{n} actions, {} strikes, {fuel:.1} million fuel", r.journal.strikes);
    if t.actions.as_ref().is_some_and(|a| *a != r.journal.actions) {
        refuse("your bot plays this turn differently now than it did in the game")?;
    }
    if t.actions.is_none() && (r.journal.strikes > 0 || n < 2) {
        refuse("a qualifying turn needs an action besides ending the turn, and no strikes")?;
    }
    // From 21 turns of one bot (README.md): within 17% there; other bots may differ more.
    let s = 19.0 + 32.0 * fuel;
    let time = if s < 90.0 { "a minute".into() } else if s < 5400.0 { format!("{:.0} minutes", s / 60.0) } else { format!("{:.0} hours", s / 3600.0) };
    println!("proving it should take about {time} on an NVIDIA L4");
    let input = libaw_turn::real::encode(&position, &dice, &wasm, Some(&salt));
    Ok((t, input, r))
}

fn expect(t: &Turn, position: &[u8]) -> Expect {
    Expect {
        commitment: t.commitment.clone(), position: sha(position), dice: t.dice.clone(), seat: t.seat, day: t.day,
        qualify: t.actions.is_none(), actions: t.actions.clone(), position_after: t.position_after.clone(),
    }
}

fn check(path: &str, proof: &str) -> Res<()> {
    let (t, position, _) = turn(path)?;
    let j = turn_receipt::check(&read(proof)?, &expect(&t, &position)).map_err(|e| format!("refused: {}", serde_json::to_string(&e).unwrap()))?;
    println!("ok: {} actions, proven", j.actions.len());
    Ok(())
}

#[cfg(not(feature = "prove"))]
fn prove(_: &str, _: &str, _: &str, _: bool, _: bool) -> Res<()> {
    Err("this build can't prove. Use zk-bot-linux-gpu from the release, or build with --features cuda, on a Linux machine with an NVIDIA GPU".into())
}

#[cfg(feature = "prove")]
fn prove(module: &str, path: &str, out: &str, small: bool, anyway: bool) -> Res<()> {
    use risc0_zkvm::{get_prover_server, ExecutorEnv, ProverOpts, VerifierContext};
    const GUEST: &[u8] = include_bytes!("../program/turn.bin");
    let id = risc0_zkvm::compute_image_id(GUEST).map_err(|e| e.to_string())?;
    if id.to_string() != PROGRAM.trim() {
        return Err(format!("the program in this kit is {id}, not {}", PROGRAM.trim()));
    }
    let (_, input, r) = dry(module, path, anyway)?;
    let t = std::time::Instant::now();
    let env = ExecutorEnv::builder().segment_limit_po2(if small { 20 } else { 21 }).write_slice(&input).build().map_err(|e| e.to_string())?;
    let whole = get_prover_server(&ProverOpts::composite()).and_then(|p| p.prove_with_ctx(env, &VerifierContext::default(), GUEST)).map_err(|e| format!("{e:#}"))?.receipt;
    if whole.journal.bytes != serde_json::to_vec(&r.journal).unwrap() {
        return Err("the proven turn differs from the one just played".into());
    }
    let one = get_prover_server(&ProverOpts::succinct()).and_then(|p| p.compress(&ProverOpts::succinct(), &whole)).map_err(|e| format!("{e:#}"))?;
    std::fs::write(out, bincode::serialize(&one).unwrap()).map_err(|e| format!("{out}: {e}"))?;
    println!("proven in {:.0} s: {out}", t.elapsed().as_secs_f64());
    check(path, out)
}

fn main() {
    let mut a: Vec<String> = std::env::args().skip(1).collect();
    let mut flag = |f: &str| a.iter().position(|x| x == f).map(|i| a.remove(i)).is_some();
    let (small, anyway) = (flag("--small"), flag("--anyway"));
    let a: Vec<&str> = a.iter().map(String::as_str).collect();
    let r = match a[..] {
        ["new", m] => new(m),
        ["try", m, t] => dry(m, t, anyway).map(|(_, _, r)| {
            debug_assert!(matches!(r.journal.module, ModuleId::SaltedSha256(_)));
            for a in &r.journal.actions {
                println!("{a}");
            }
        }),
        ["prove", m, t, out] => prove(m, t, out, small, anyway),
        ["check", t, p] => check(t, p),
        ["play", m] => online::play(m, anyway),
        ["games"] => online::games(),
        ["turns"] => online::turns(None).map(|_| ()),
        ["turns", g, k] => online::turns(Some((g, k))).map(|_| ()),
        ["send", t, p] => online::send(t, p),
        ["try", m] => online::try_all(m),
        ["prove", m] => online::prove_all(m, small),
        _ => Err("zk-bot new | play | try | prove BOT.wasm, zk-bot games. README.md has all of them".into()),
    };
    if let Err(e) = r {
        eprintln!("zk-bot: {e}");
        exit(1)
    }
}
