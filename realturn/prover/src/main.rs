// Runs or proves the real-turn guest on this machine (add --features cuda for an NVIDIA GPU).
//   real-turn-prover id GUEST.bin
//   real-turn-prover exec GUEST.bin INPUT.bin
//   real-turn-prover prove GUEST.bin INPUT.bin PROOF.bin [PO2]
use risc0_zkvm::{compute_image_id, default_executor, get_prover_server, ExecutorEnv, InnerReceipt, ProverOpts, Receipt, VerifierContext};
use sha2::{Digest, Sha256};
use std::time::Instant;

fn sha(b: &[u8]) -> String {
    format!("{:x}", Sha256::digest(b))
}
fn size(r: &Receipt) -> usize {
    bincode::serialize(r).unwrap().len()
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let guest = std::fs::read(&a[1]).unwrap();
    let id = compute_image_id(&guest).unwrap();
    println!("image id {id}");
    if a[0] == "id" {
        return;
    }
    let input = std::fs::read(&a[2]).unwrap();
    let po2: u32 = a.get(4).map_or(20, |s| s.parse().unwrap());
    let env = || ExecutorEnv::builder().segment_limit_po2(po2).write_slice(&input).build().unwrap();
    let d = libaw_turn::real::decode(&input).unwrap();
    let t = Instant::now();
    let native = libaw_turn::real::play(d.position, d.dice, d.module, d.salt.as_ref(), sha, || 0).unwrap();
    println!("native {:.4}s, {} actions", t.elapsed().as_secs_f64(), native.journal.actions.len());
    let native = serde_json::to_vec(&native.journal).unwrap();
    if a[0] == "exec" {
        let t = Instant::now();
        let info = default_executor().execute(env(), &guest).unwrap();
        println!(
            "execute {:.1}s, user cycles {}, padded cycles {}, segments {}, journal {} bytes, matches native: {}",
            t.elapsed().as_secs_f64(), info.cycles(), info.segments.iter().map(|s| 1u64 << s.po2).sum::<u64>(), info.segments.len(),
            info.journal.bytes.len(), info.journal.bytes == native
        );
        return;
    }
    assert_eq!(a[0], "prove");
    let ctx = VerifierContext::default();
    let prover = get_prover_server(&ProverOpts::composite()).unwrap();
    let t = Instant::now();
    let info = prover.prove_with_ctx(env(), &ctx, &guest).unwrap();
    let secs = t.elapsed().as_secs_f64();
    let r = info.receipt;
    r.verify(id).unwrap();
    assert_eq!(r.journal.bytes, native, "the proven journal isn't the native run's");
    let segs = match &r.inner {
        InnerReceipt::Composite(c) => c.segments.len(),
        _ => 0,
    };
    let s = &info.stats;
    println!("segments proved: {secs:.1}s, {segs} segments, user cycles {}, total cycles {}, {:.0} kHz, receipt {} bytes", s.user_cycles, s.total_cycles, s.total_cycles as f64 / secs / 1e3, size(&r));
    let t = Instant::now();
    let r = get_prover_server(&ProverOpts::succinct()).unwrap().compress(&ProverOpts::succinct(), &r).unwrap();
    println!("joined into one: {:.1}s", t.elapsed().as_secs_f64());
    let t = Instant::now();
    r.verify(id).unwrap();
    println!("verified in {:.4}s, receipt {} bytes", t.elapsed().as_secs_f64(), size(&r));
    std::fs::write(&a[3], bincode::serialize(&r).unwrap()).unwrap();
}
