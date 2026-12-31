// node web-test.mjs jolt_turn_verifier.wasm DIR OUTPUT.sha256 PINS: the recursive root, checked in WebAssembly.
import { readFileSync } from "node:fs";
import { gzipSync, brotliCompressSync } from "node:zlib";
const [wasmPath, dir, outputPath, pinsPath] = process.argv.slice(2);
const bytes = readFileSync(wasmPath);
console.log(`wasm ${bytes.length} bytes, gzip ${gzipSync(bytes, { level: 9 }).length}, brotli ${brotliCompressSync(bytes).length}`);
// A wasm64 build passes sizes and addresses as BigInt.
let size = (n) => n;
const module = await WebAssembly.compile(bytes);
console.log("imports", JSON.stringify(WebAssembly.Module.imports(module).map((i) => `${i.module}.${i.name}`)));
const f = (n) => new Uint8Array(readFileSync(`${dir}/${n}`));
const good = [new Uint8Array(readFileSync(pinsPath)), new Uint8Array(readFileSync(outputPath)), f("row.bin"), f("context-0.bin"), f("request-0.bin"), f("node.key"), f("root.frame")];
async function check(parts) {
  const { exports: w } = await WebAssembly.instantiate(module, {});
  const total = parts.reduce((n, p) => n + 4 + p.length, 0);
  if (typeof w.message() === "bigint") size = BigInt;
  let at = Number(w.buffer(size(total)));
  for (const p of parts) {
    new DataView(w.memory.buffer).setUint32(at, p.length, true);
    new Uint8Array(w.memory.buffer).set(p, at + 4);
    at += 4 + p.length;
  }
  const start = performance.now();
  let code, text;
  try { code = w.check_root(size(total)); } catch (e) { return [false, `trap ${e.message}`, performance.now() - start]; }
  const ms = performance.now() - start;
  const m = new Uint8Array(w.memory.buffer, Number(w.message()), 300);
  text = new TextDecoder().decode(m.subarray(0, m.indexOf(0) < 0 ? 300 : m.indexOf(0)));
  return [code === 0, text, ms, w.memory.buffer.byteLength];
}
let failed = false;
const say = (want, what, [ok, text, ms, mem]) => {
  if (ok !== want) failed = true;
  console.log(`${ok === want ? "ok  " : "FAIL"} ${ok ? "accepted" : "refused"}: ${what} (${text}; ${ms.toFixed(0)} ms${mem ? `, ${(mem / 1048576).toFixed(0)} MiB` : ""})`);
};
console.log(`sent to the page: ${good.reduce((n, p) => n + p.length, 0)} bytes`, good.map((p) => p.length).join("+"));
for (let i = 0; i < 3; i++) say(true, "the proof", await check(good));
const flip = (part, at) => good.map((p, i) => (i === part ? p.map((b, k) => (k === at ? b ^ 1 : b)) : p));
say(false, "another output", await check(flip(1, 0)));
say(false, "another program", await check(flip(0, 3)));
say(false, "one bit flipped early in the root", await check(flip(6, good[6].length >> 3)));
say(false, "one bit flipped in the middle of the root", await check(flip(6, good[6].length >> 1)));
say(false, "the root cut short", await check(good.map((p, i) => (i === 6 ? p.subarray(0, -8) : p))));
console.log(failed ? "RESULT: FAILED" : "RESULT: OK");
process.exit(failed ? 1 : 0);
