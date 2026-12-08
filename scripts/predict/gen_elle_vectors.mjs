// Elle parity fixture generator (docs/prediction-operator/DESIGN.md 13.2, Amendment A1.5).
//
// Runs OUTSIDE the model boundary. It imports Elle's own recovery.ts / conviction.ts from a
// read-only checkout and drives Elle's exported functions; it re-implements none of them and
// never writes into that checkout. Output is plain text: f64 values as 16-hex-digit IEEE-754
// bits, integers in decimal. No JSON. The Rust parity test (src/rt/predict/elle_parity.rs)
// parses it.
//
// Usage: node scripts/predict/gen_elle_vectors.mjs <dir with recovery.ts + conviction.ts> \
//          <elle-worker commit sha> > fixtures/predict/elle_conviction_v1.txt
// Node >= 23.6 (type stripping). The only hook resolves Elle's extensionless './recovery'
// import to './recovery.ts'; source bytes are untouched.

import { registerHooks } from 'node:module';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { fileURLToPath, pathToFileURL } from 'node:url';

registerHooks({
  resolve(spec, ctx, next) {
    try { return next(spec, ctx); }
    catch (e) {
      if (spec.startsWith('.') && !spec.endsWith('.ts')) return next(spec + '.ts', ctx);
      throw e;
    }
  },
});

const [dir, commit] = process.argv.slice(2);
if (!dir || !/^[0-9a-f]{40}$/.test(commit ?? '')) {
  console.error('usage: gen_elle_vectors.mjs <elle src dir> <40-hex elle-worker commit>');
  process.exit(2);
}
const sha = (buf) => createHash('sha256').update(buf).digest('hex');
const rec = await import(pathToFileURL(`${dir}/recovery.ts`).href);
const conv = await import(pathToFileURL(`${dir}/conviction.ts`).href);

const view = new DataView(new ArrayBuffer(8));
const hx = (x) => { view.setFloat64(0, x); return view.getBigUint64(0).toString(16).toUpperCase().padStart(16, '0'); };
const st1 = (s) => ({ strained: 's', holding: 'h', charged: 'c' })[s];

// splitmix64, so the paths are reproducible from the seed in the header.
const SEED = 0x5EEDE11En;
let sm = SEED;
const next64 = () => {
  sm = (sm + 0x9E3779B97F4A7C15n) & 0xFFFFFFFFFFFFFFFFn;
  let x = sm;
  x = ((x ^ (x >> 30n)) * 0xBF58476D1CE4E5B9n) & 0xFFFFFFFFFFFFFFFFn;
  x = ((x ^ (x >> 27n)) * 0x94D049BB133111EBn) & 0xFFFFFFFFFFFFFFFFn;
  return x ^ (x >> 31n);
};
const unit = () => Number(next64() >> 11n) / 2 ** 53;

const out = [];
out.push('# fixture_version=elle_conviction_v1');
out.push(`# elle_worker_commit=${commit}`);
out.push(`# recovery_ts_sha256=${sha(readFileSync(`${dir}/recovery.ts`))}`);
out.push(`# conviction_ts_sha256=${sha(readFileSync(`${dir}/conviction.ts`))}`);
out.push(`# node=${process.version}`);
out.push(`# generator_sha256=${sha(readFileSync(fileURLToPath(import.meta.url)))}`);
out.push(`# seed=${SEED.toString(16)}`);
out.push('# S z dir w out | P pid side qty p0 | O pid price z step atr prev kappa status tf trim');
out.push('# R pid bars final_k min_k min_status ever max_trim_frac total_trimmed | R pid null');
out.push('# T pid d c k status tf trim');

// (a) stepAsymmetricZ grid, including signed zeros and non-finite inputs.
const Z = [0, -0, 1, -1, 2.9, -2.9, 1.1458980337503155, -3, 3, 0.57, -1.5, 1e300, -1e300,
  5e-324, NaN, Infinity, -Infinity];
const W = [0, -0, 0.25, 0.5, 1, 1.5, -0.5, 1e-300, 0.999999999, NaN, Infinity, -Infinity];
for (const z of Z) for (const w of W) for (const d of ['strain', 'recover']) {
  out.push(`S ${hx(z)} ${d[0]} ${hx(w)} ${hx(rec.stepAsymmetricZ(z, d, w))}`);
}

// (b) seeded synthetic price paths through observeCycle; (c) replayBars over the same closes.
// Paths 0..999 are random walks. Paths 1000..1199 are trends whose adverse moves grow
// (|ret| x1.15 per bar), the only way to drive w toward 1 and z below -1.5 (Strained), then
// reverse. Even trend paths crash first (Strained), odd ones rally first from a quiet start
// (Charged needs w near 1 on favourable moves), so both status regions are exercised.
const PATHS = 1200;
for (let pid = 0; pid < PATHS; pid++) {
  const trend = pid >= 1000;
  const side = unit() < 0.5 ? 'long' : 'short';
  const qty = unit() < 0.9 ? 1 + Math.floor(unit() * 500) : Math.round(unit() * 5000) / 10;
  const u0 = unit();
  const p0 = u0 < 0.03 ? 0 : u0 < 0.05 ? NaN : 5 + unit() * 495;
  const n = trend ? 20 + Math.floor(unit() * 25) : 1 + Math.floor(unit() * 23);
  const prices = [];
  let p = Number.isFinite(p0) && p0 > 0 ? p0 : 50;
  const against = side === "long" ? -1 : 1;
  const turn = Math.floor(n * (0.5 + unit() * 0.3));
  let mag = 0.005 + unit() * 0.01;
  for (let i = 0; i < n; i++) {
    if (trend) {
      if (i === turn) mag = 0.005 + unit() * 0.01;
      mag = Math.min(mag * 1.15, 0.2);
      const first = pid % 2 === 0 ? against : -against;   // even: crash first; odd: rally first
      p = p * (1 + (i < turn ? first : -first) * mag);
      prices.push(p);
      continue;
    }
    const u = unit();
    if (u < 0.08) { prices.push(p); continue; }                       // zero move
    if (u < 0.12) { prices.push([NaN, 0, -5, Infinity][Math.floor(unit() * 4)]); continue; }
    const r = u < 0.17 ? (unit() < 0.5 ? -1 : 1) * (0.10 + unit() * 0.25) : (unit() - 0.5) * 0.08;
    p = p * (1 + r);
    prices.push(p);
  }
  out.push(`P ${pid} ${side[0].toUpperCase()} ${hx(qty)} ${hx(p0)}`);
  let state = conv.freshState(`X${pid}`, p0, qty);
  for (const price of prices) {
    const r = conv.observeCycle(state, price, side);
    state = r.state;
    const trim = conv.trimQty(qty, state, r.kappa);
    out.push(`O ${pid} ${hx(price)} ${hx(state.z)} ${state.step} ${hx(state.atr)} ${hx(state.prevPrice)} ` +
      `${hx(r.kappa)} ${st1(r.status)} ${hx(r.targetFraction)} ${hx(trim)}`);
  }
  const closes = [p0, ...prices].map((c, i) => ({ d: String(i), c }));
  const rb = conv.replayBars(`X${pid}`, side, closes, qty);
  if (rb === null) { out.push(`R ${pid} null`); continue; }
  out.push(`R ${pid} ${rb.bars} ${hx(rb.finalKappa)} ${hx(rb.minKappa)} ${st1(rb.minStatus)} ` +
    `${rb.everStrained ? 1 : 0} ${hx(rb.maxTrimFraction)} ${hx(rb.totalTrimmed)}`);
  for (const t of rb.trajectory) {
    out.push(`T ${pid} ${t.d} ${hx(t.c)} ${hx(t.k)} ${st1(t.s)} ${hx(t.tf)} ${hx(t.trim)}`);
  }
}
process.stdout.write(out.join('\n') + '\n');
