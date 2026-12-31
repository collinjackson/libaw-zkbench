// node test.mjs VERIFIER.wasm RECEIPT JOURNAL.json : loads, checks the receipt, then tampered ones.
import { readFileSync } from "node:fs";
import { gzipSync, brotliCompressSync } from "node:zlib";
const [wasm, receipt, want] = process.argv.slice(2).map((f) => readFileSync(f));
let t = performance.now();
const { instance } = await WebAssembly.instantiate(wasm, {});
const x = instance.exports, load = performance.now() - t;
console.log(`wasm ${wasm.length} bytes, gzip ${gzipSync(wasm, { level: 9 }).length}, brotli ${brotliCompressSync(wasm).length}; loaded in ${load.toFixed(1)} ms`);
function check(b) {
  const t = performance.now();
  let n = 0;
  try {
    const p = x.buffer(b.length); // may grow the memory, so take the view after it
    new Uint8Array(x.memory.buffer).set(b, p);
    n = x.verify();
  } catch (e) { return { ms: performance.now() - t, trap: String(e) }; }
  const p = x.journal();
  return { ms: performance.now() - t, journal: n ? Buffer.from(x.memory.buffer, p, n).toString() : null };
}
for (let i = 0; i < 5; i++) {
  const r = check(receipt);
  if (r.journal !== want.toString()) throw new Error("the real receipt was refused");
  console.log(`accepted in ${r.ms.toFixed(1)} ms`);
}
const at = receipt.indexOf(want); // the journal's bytes inside the receipt
if (at < 0) throw new Error("no journal in the receipt");
const edit = (f) => { const b = Buffer.from(receipt); f(b); return b; };
const swap = (from, to) => edit((b) => { const i = b.indexOf(from, at); if (i < 0 || from.length !== to.length) throw new Error(from); b.write(to, i); });
const mod = JSON.parse(want).module.sha256, pos = JSON.parse(want).position_before;
const cases = {
  "an action changed": swap('"attack"', '"attacj"'),
  "another module": swap(mod, "0".repeat(64)),
  "another position": swap(pos, "0".repeat(64)),
  "a bit flipped in the middle of the proof": edit((b) => { b[b.length >> 1] ^= 1; }),
  "a bit flipped near the start": edit((b) => { b[40] ^= 1; }),
  "cut short": receipt.subarray(0, receipt.length - 100),
};
for (const [name, b] of Object.entries(cases)) {
  const r = check(b);
  if (r.journal) throw new Error("ACCEPTED: " + name);
  console.log(`refused in ${r.ms.toFixed(1)} ms: ${name}${r.trap ? " (" + r.trap + ")" : ""}`);
}
if (check(receipt).journal !== want.toString()) throw new Error("broken after the refusals");
console.log("RESULT: OK");
