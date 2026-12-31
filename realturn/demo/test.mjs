// node test.mjs VERIFIER.wasm GAME.json CLAIM.json PROOF_DIR : loads the game, checks each tTURN.proof there,
// and that a proof for another turn, a flipped bit, and a proof with one move changed are refused.
import { readFileSync, readdirSync } from "node:fs";
import { gunzipSync, brotliCompressSync } from "node:zlib";
const [wasm, game0, claim] = process.argv.slice(2, 5).map((f) => readFileSync(f)), dir = process.argv[5];
const game = game0[0] === 0x1f ? gunzipSync(game0) : game0;
const { instance: { exports: x } } = await WebAssembly.instantiate(wasm, {});
const call = (fn, arg, ...parts) => {
  const b = Buffer.concat(parts), p = x.buffer(b.length);
  new Uint8Array(x.memory.buffer).set(b, p);
  const t = performance.now(), n = x[fn](arg);
  return { ms: performance.now() - t, ...JSON.parse(Buffer.from(x.memory.buffer, x.answer_at(), n).toString()) };
};
const must = (ok, what, r) => { if (!ok) { console.log("FAILED", what, r); process.exit(1); } };
console.log(`wasm ${wasm.length} bytes, brotli ${brotliCompressSync(wasm).length}`);
let r = call("load", game.length, game, claim);
must(r.ok, "load", r); console.log(`game replayed from its seed: ${r.turns} turns in ${r.ms.toFixed(0)} ms`);
const c = JSON.parse(claim), bad = (edit) => { const d = structuredClone(c); edit(d); return call("load", game.length, game, Buffer.from(JSON.stringify(d))); };
must(!(r = bad((d) => { d.seed = "1"; })).ok, "another seed", r);
must(!(r = bad((d) => { d.moves[3].splice(0, 1); })).ok, "a move left out", r);
must(call("load", game.length, game, claim).ok, "load again");
const files = readdirSync(dir).filter((f) => /^t\d+\.proof$/.test(f)), ms = [];
for (const f of files) {
  const k = +f.slice(1, -6), proof = readFileSync(`${dir}/${f}`);
  must((r = call("check", k, proof)).ok, f, r); ms.push(r.ms);
  const j = JSON.parse(r.journal);
  must(JSON.stringify(j) === r.journal, "the journal's own text", f);
  must(call("cheat", proof.length, proof, Buffer.from(r.journal)).ok, "the control: nothing changed", f);
  for (let i = 0; i < j.actions.length; i++) {
    const e = structuredClone(j); e.actions.splice(i, 1);
    const q = call("cheat", proof.length, proof, Buffer.from(JSON.stringify(e)));
    must(!q.ok && q.stage === "proof", `move ${i} left out`, q);
  }
  must(!(r = call("check", (k + 2) % 42, proof)).ok && r.stage === "record", "another turn", r);
  const flip = Buffer.from(proof); flip[proof.length >> 1] ^= 1;
  must(!call("check", k, flip).ok, "a flipped bit", f);
}
ms.sort((a, b) => a - b);
console.log(`${files.length} proofs accepted, median ${ms[ms.length >> 1].toFixed(1)} ms; every tampered copy refused\nRESULT: OK`);
