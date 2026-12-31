//! Real receipts, and everything somebody might send in their place. tests/files: made by `zk-bot
//! prove` on December 31, 2026 for a stand-in author's hidden bot.
//!   turn.json, turn.proof            a qualifying turn
//!   other-salt.proof                 the same turn by the same module with another salt
//!   idle.*, crash.*                  modules that only end their turn, and that trap
//!   game.json, game.proof            a turn of a recorded Arena game
use base64::Engine;
use risc0_zkvm::{sha::Digest, FakeReceipt, InnerReceipt, Receipt, ReceiptClaim};
use serde_json::Value;
use sha2::{Digest as _, Sha256};
use turn_receipt::{check, program, proven, Expect, Refusal, MAX_BYTES, PROGRAM};

fn file(n: &str) -> Vec<u8> {
    std::fs::read(format!("{}/tests/files/{n}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}
fn expect(n: &str) -> Expect {
    let v: Value = serde_json::from_slice(&file(n)).unwrap();
    let s = |k: &str| v[k].as_str().unwrap().to_string();
    let position = base64::engine::general_purpose::STANDARD.decode(s("position")).unwrap();
    Expect {
        commitment: s("commitment"), position: format!("{:x}", Sha256::digest(position)), dice: s("dice"),
        seat: v["seat"].as_u64().unwrap() as u32, day: v["day"].as_u64().unwrap() as u32,
        qualify: v["actions"].is_null(), actions: v["actions"].as_array().cloned(), position_after: v["position_after"].as_str().map(String::from),
    }
}
fn why(bytes: &[u8], e: &Expect) -> Refusal {
    check(bytes, e).map(|_| ()).unwrap_err()
}
fn receipt(n: &str) -> Receipt {
    bincode::deserialize(&file(n)).unwrap()
}
fn bytes(r: &Receipt) -> Vec<u8> {
    bincode::serialize(r).unwrap()
}

#[test]
fn true_proofs_pass() {
    let j = check(&file("turn.proof"), &expect("turn.json")).unwrap();
    assert!(j.actions.len() > 1 && j.strikes == 0);
    let j = check(&file("game.proof"), &expect("game.json")).unwrap();
    assert_eq!(Some(j.actions), expect("game.json").actions);
}

#[test]
fn swapped_stale_and_replayed() {
    let (p, e) = (file("turn.proof"), expect("turn.json"));
    // A new request for the same position differs in its dice alone.
    assert_eq!(why(&p, &Expect { dice: "0123456789abcdef".into(), ..e.clone() }), Refusal::WrongTurn);
    assert_eq!(why(&p, &Expect { position: "0".repeat(64), ..e.clone() }), Refusal::WrongTurn);
    assert_eq!(why(&p, &Expect { seat: e.seat + 1, ..e.clone() }), Refusal::WrongTurn);
    assert_eq!(why(&p, &Expect { day: e.day + 1, ..e.clone() }), Refusal::WrongTurn);
    assert_eq!(why(&p, &expect("game.json")), Refusal::WrongTurn);
    assert_eq!(why(&file("game.proof"), &e), Refusal::WrongTurn);
}

#[test]
fn another_bot() {
    let e = expect("turn.json");
    assert_eq!(why(&file("other-salt.proof"), &e), Refusal::WrongCommitment);
    assert_eq!(why(&file("turn.proof"), &Expect { commitment: "0".repeat(64), ..e }), Refusal::WrongCommitment);
}

#[test]
fn bots_that_dont_play() {
    assert_eq!(why(&file("idle.proof"), &expect("idle.json")), Refusal::DidNothing);
    assert_eq!(why(&file("crash.proof"), &expect("crash.json")), Refusal::Strikes);
}

#[test]
fn a_game_turn_must_be_the_one_played() {
    let (p, e) = (file("game.proof"), expect("game.json"));
    let mut a = e.actions.clone().unwrap();
    a.swap(0, 1);
    assert_eq!(why(&p, &Expect { actions: Some(a), ..e.clone() }), Refusal::WrongActions);
    assert_eq!(why(&p, &Expect { actions: Some(vec![]), ..e.clone() }), Refusal::WrongActions);
    assert_eq!(why(&p, &Expect { position_after: Some("0".repeat(64)), ..e }), Refusal::WrongActions);
}

#[test]
fn forged() {
    let e = expect("turn.json");
    // The journal rewritten to say what is asked for.
    let mut r = receipt("other-salt.proof");
    let mut j: Value = serde_json::from_slice(&r.journal.bytes).unwrap();
    j["module"]["salted_sha256"] = e.commitment.clone().into();
    r.journal.bytes = serde_json::to_vec(&j).unwrap();
    assert_eq!(why(&bytes(&r), &e), Refusal::NotProven);
    // The true journal on another turn's proof.
    let (mut r, g) = (receipt("turn.proof"), receipt("game.proof"));
    r.inner = g.inner;
    assert_eq!(why(&bytes(&r), &e), Refusal::NotProven);
    // No proof at all: the development mode's fake receipt, with a claim that fits.
    let t = receipt("turn.proof");
    let claim = ReceiptClaim::ok(program(PROGRAM).unwrap(), t.journal.bytes.clone());
    let fake = Receipt::new(InnerReceipt::Fake(FakeReceipt::new(claim)), t.journal.bytes.clone());
    assert_eq!(why(&bytes(&fake), &e), Refusal::NotAReceipt);
}

#[test]
fn every_changed_byte_is_refused() {
    let (p, e) = (file("turn.proof"), expect("turn.json"));
    // Every byte of the first and last 400 (the claim, the journal) and one in 997 of the seal between.
    let at = (0..400).chain((400..p.len() - 400).step_by(997)).chain(p.len() - 400..p.len());
    let mut n = 0;
    for i in at {
        let mut b = p.clone();
        b[i] ^= 1;
        // `verifier_parameters` in the receipt and its metadata only names what the prover used.
        match check(&b, &e) {
            Err(_) => n += 1,
            Ok(j) => {
                let good = proven(&p, program(PROGRAM).unwrap()).unwrap();
                assert_eq!(serde_json::to_value(j).unwrap(), serde_json::to_value(good).unwrap(), "byte {i}");
                println!("byte {i} is outside the proof");
            }
        }
    }
    println!("{n} changed copies refused");
    assert!(n > 900);
}

#[test]
fn not_a_receipt() {
    let (p, e) = (file("turn.proof"), expect("turn.json"));
    for b in [&b""[..], b"\x01", b"\x01\0\0\0", b"{}", &p[..p.len() - 1], &p[1..], &[0xff; 5000]] {
        assert_eq!(why(b, &e), Refusal::NotAReceipt);
    }
    // The true proof with something after it.
    assert_eq!(why(&[&p[..], b"x"].concat(), &e), Refusal::NotAReceipt);
    // A length of 2^64 - 1 where the seal's is, and other kinds of receipt.
    let mut b = p.clone();
    b[4..12].fill(0xff);
    assert_eq!(why(&b, &e), Refusal::NotAReceipt);
    for kind in [0u32, 2, 3, 4, u32::MAX] {
        let mut b = p.clone();
        b[..4].copy_from_slice(&kind.to_le_bytes());
        assert_eq!(why(&b, &e), Refusal::NotAReceipt);
    }
    // Nested composite receipts, as deep as fits.
    assert_eq!(why(&[0u8; MAX_BYTES], &e), Refusal::NotAReceipt);
    assert_eq!(why(&vec![1u8; MAX_BYTES + 1], &e), Refusal::TooBig);
}

#[test]
fn another_program() {
    let e = expect("turn.json");
    // A true proof by an older build of the program.
    let old = std::fs::read(format!("{}/../results/turn18-hidden.proof", env!("CARGO_MANIFEST_DIR"))).unwrap();
    assert_eq!(why(&old, &e), Refusal::WrongProgram);
    assert_eq!(proven(&file("turn.proof"), Digest::from([7u8; 32])).unwrap_err(), Refusal::WrongProgram);
}
