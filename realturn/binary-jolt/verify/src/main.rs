//! jolt-turn-verifier flat|root|pins DIR OUTPUT.sha256 PINS [--release] [--tamper]
//! DIR is what `prove_program --output` wrote; OUTPUT the 32-byte hash of the turn's journal;
//! PINS four lines: program key digest, node key digest, row digest, program size.
use jolt_turn_verifier::*;
use std::{fs, path::Path, process::exit, time::Instant};

fn hex32(s: &str) -> [u8; 32] {
    hex::decode(s.trim()).ok().and_then(|v| v.try_into().ok()).expect("32 bytes of hex")
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let flag = |f: &str| args.iter().any(|a| a == f);
    let dir = Path::new(&args[1]);
    let read = |n: &str| fs::read(dir.join(n)).unwrap_or_else(|e| panic!("{n}: {e}"));
    let row = read("row.bin");
    let mut chunks = Vec::new();
    while dir.join(format!("request-{}.bin", chunks.len())).exists() {
        let i = chunks.len();
        chunks.push((read(&format!("context-{i}.bin")), read(&format!("request-{i}.bin"))));
    }
    let (node, frame) = (read("node.key"), read("root.frame"));
    if args[0] == "pins" {
        for line in claims(&row, &node, &chunks[0].0, &chunks[0].1).unwrap() {
            println!("{line}");
        }
        return;
    }
    let output: [u8; 32] = fs::read(&args[2]).unwrap().try_into().expect("32 bytes");
    let pins = fs::read_to_string(&args[3]).unwrap();
    let p: Vec<&str> = pins.lines().collect();
    let t = |output, program: [u8; 32]| Trusted {
        program,
        node: hex32(p[1]),
        row: hex32(p[2]),
        program_size: p[3].trim().parse().unwrap(),
        output,
    };
    let program = hex32(p[0]);
    let good = t(output, program);
    let (mut other, mut wrong) = (output, program);
    other[0] ^= 1;
    wrong[0] ^= 1;
    let (other, wrong) = (t(other, program), t(output, wrong));
    // A forger's version: the claimed output changed everywhere the proof's files state it.
    let forge = |b: &[u8]| {
        let mut b = b.to_vec();
        let mut found = 0;
        for i in 0..b.len().saturating_sub(31) {
            if b[i..i + 32] == output {
                b[i] ^= 1;
                found += 1;
            }
        }
        (b, found)
    };
    let mut forged = Vec::new();
    for (context, request) in &chunks {
        let (c, n) = forge(context);
        let (r, m) = forge(request);
        assert!(n == 1 && m == 1, "the output isn't where I expect it");
        forged.push((c, r));
    }
    let mut failed = false;
    let mut expect = |ok: bool, what: &str, r: Check<String>| {
        failed |= r.is_ok() != ok;
        let word = if r.is_ok() == ok { "ok  " } else { "FAIL" };
        println!("{word} {}: {what} ({})", if r.is_ok() { "accepted" } else { "refused" }, r.unwrap_or_else(|e| e.chars().take(110).collect()));
    };
    let start = Instant::now();
    if args[0] == "flat" {
        let run = |t: &Trusted, c: &[(Vec<u8>, Vec<u8>)]| flat(t, &row, c, flag("--release")).map(|()| String::new());
        let bytes: usize = chunks.iter().map(|c| c.0.len() + c.1.len()).sum();
        let r = run(&good, &chunks);
        expect(true, &format!("{} chunks, {bytes} bytes, {:.0} ms", chunks.len(), start.elapsed().as_secs_f64() * 1e3), r);
        if flag("--tamper") {
            expect(false, "another output", run(&other, &chunks));
            expect(false, "a forged output, stated consistently", run(&other, &forged));
            expect(false, "another program", run(&wrong, &chunks));
            let mid = chunks.len() / 2;
            for (what, at) in [("the first chunk", 0), ("a middle chunk", mid), ("the last chunk", chunks.len() - 1)] {
                let mut c = chunks.clone();
                let n = c[at].1.len() / 3;
                c[at].1[n] ^= 1;
                expect(false, &format!("one bit flipped in {what}"), run(&good, &c));
            }
            let mut c = chunks.clone();
            let n = c[mid].1.len() - 1000;
            c[mid].1[n] ^= 1;
            expect(false, "one bit flipped in a seam's certificate", run(&good, &c));
            let mut c = chunks.clone();
            c.swap(mid, mid + 1);
            expect(false, "two chunks swapped", run(&good, &c));
            expect(false, "the last chunk left out", run(&good, &chunks[..chunks.len() - 1]));
        }
    } else {
        let (context, request) = &chunks[0];
        let run = |t: &Trusted, f: &[u8], node: &[u8]| root(t, &row, context, request, node, f).map(|n| format!("{n} chunks"));
        let r = run(&good, &frame, &node);
        let bytes = frame.len() + context.len() + request.len() + node.len() + row.len();
        expect(true, &format!("root {} bytes, {bytes} with the first chunk's request and keys, {:.0} ms", frame.len(), start.elapsed().as_secs_f64() * 1e3), r);
        if flag("--tamper") {
            expect(false, "another output", run(&other, &frame, &node));
            let (c, r) = &forged[0];
            let forged_root = root(&other, &row, c, r, &node, &frame).map(|n| n.to_string());
            expect(false, "a forged output, stated consistently", forged_root);
            expect(false, "another program", run(&wrong, &frame, &node));
            for k in [frame.len() / 10, frame.len() / 2, frame.len() - 9] {
                let mut f = frame.clone();
                f[k] ^= 1;
                expect(false, &format!("one bit flipped at byte {k}"), run(&good, &f, &node));
            }
            expect(false, "the end cut off", run(&good, &frame[..frame.len() - 8], &node));
            let mut n = node.clone();
            let k = n.len() - 5;
            n[k] ^= 1;
            expect(false, "a changed node program key", run(&good, &frame, &n));
        }
    }
    println!("RESULT: {}", if failed { "FAILED" } else { "OK" });
    exit(failed as i32);
}
