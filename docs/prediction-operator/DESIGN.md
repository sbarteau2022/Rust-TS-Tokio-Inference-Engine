---
title: "Prediction operator: conviction κ as the de-risk observer of the unified MTP / speculative-decode loop"
document_type: "design (immutable contract)"
version: "1.0.0"
date: "2026-11-30"
implementation_date: null
author: "Claude for Stewart Barteau"
reviewers: []
status: "PROPOSED. Frozen contract for implementation. Nothing here is built or measured. Changes only by dated amendment (section 16)."
related_documents:
  - "docs/RT_MASTER_DESIGN_SPEC.md (S4, 4.5, 4.7)"
  - "docs/RT_COMPLETION_PLAN.md (P1, P4; bound B-4)"
  - "docs/RT_PERSISTENT_MIND_LOOP_PLAN.md (R3, R5, T-L*, T-G*)"
  - "docs/RT_UNIFIED_RUNTIME_DESIGN.md (decision 3, RC7)"
  - "~/Desktop/Ai Research and Preprint Vault/AUTOMATON-GOVERNOR-G0-DESIGN-2026-11-29.md (G0)"
  - "harness: docs/meta-automaton/{DESIGN,PREREGISTRATION}.md, docs/recall-first-forward/FEP-INTEGRATION.md, frontier/{automaton,decision_model,meta_overwatch}.py"
  - "elle-worker: src/recovery.ts, src/conviction.ts, src/kappa-dynamics.ts, src/journal.ts, docs/CONVICTION_LIVE.md"
---

# 0. Read this first

**What this is.** The single master design for the *prediction operator*: a deterministic observer that
tells the unified MTP / speculative-decode loop when its proposers have started to fail, so the loop can
shrink how much it speculates. It is the conviction regulator that is live in Elle's trading path
(`elle-worker/src/conviction.ts`), ported to Rust, re-pointed from prices to draft acceptance, and bound to
the G0 governor and the Meta Automaton gate.

**Who implements it.** Another agent, on this branch's successor. This document is the contract. Where it
says MUST, the implementation may not deviate without an amendment (section 16).

**Language.** All logic lives in Rust in this repository. TypeScript gets generated types only, via
`ts-rs` (section 11). No hand-written TypeScript port of any function in this document.

**Evidence labels.** PROPOSED / COMPONENT-TESTED / LIVE-MEASURED / QUALIFIED, as in RT_MASTER_DESIGN_SPEC.
Everything in this document is PROPOSED except the facts about Elle's live code in section 2, which are
read from source.

## 0.1 Sources pinned (read 2026-11-30)

| Repo | Commit | Files relied on |
|---|---|---|
| rt server (this repo) | `63870954173fb02478c311e1d1a507fbb9ebf472` (main) | `src/rt/{plan,engine,scheduler,active_inference}.rs`, `src/cordic.rs`, docs listed above |
| PLE harness | `ce3b0eb3e85bff3d6545b54b4a5da13579471940` (local main, ahead of origin, dirty tree) | `frontier/automaton.py`, `frontier/decision_model.py`, `frontier/meta_overwatch.py`, `runtime/automaton-parity/`, `tests/vectors/automaton_parity.txt`, docs above |
| elle-worker | `58b1ee934a2e61a7a21e86fdc20b8f0aa372dd1c` | `src/recovery.ts`, `src/conviction.ts`, `src/kappa-dynamics.ts`, `src/kappa-turn.ts`, `src/journal.ts`, `src/trading.ts`, `docs/CONVICTION_LIVE.md` |
| Elle | `7cd7236caa9c46d3b216d0bee6db077c61aed278` | `src/components/OptimusPanel.tsx` (display of κ only) |
| Vault | file dated 2026-11-29 | `AUTOMATON-GOVERNOR-G0-DESIGN-2026-11-29.md` |

The implementing agent records the SHA-256 of `elle-worker/src/recovery.ts` and `src/conviction.ts` in the
vector file header (section 13.2). If those files change upstream, the vectors are regenerated under a new
fixture version; the law in section 5 does not change.

# 1. Purpose, scope, non-goals

**Purpose.** Give the unified loop (decision model → Meta Automaton gate → G0 governor → target verify) one
extra, immutable input: a leaky, asymmetric measure of *recent* proposer reliability that can only ever
*reduce* speculation depth and MTP lanes.

**Why it is needed (the gap it fills).** G0 estimates per-position acceptance from cumulative Laplace
counts `a(i) = (acc_i + 1)/(off_i + 2)` over the whole request. After `n0` steps at acceptance `a_hi`, a
regime change to `a_lo` moves the estimate only to `(n0·a_hi + m·a_lo)/(n0 + m)` after `m` more steps: at
`n0 = 1000`, 50 bad steps move it by under 5% of the gap. The conviction law forgets at `ρ = 0.10` per
observation (memory of about 10 observations) and loses φ² ≈ 2.618 times faster than it recovers. It
detects a regime change (prompt moves into unfamiliar text, tool output, a language switch) within a few
verify steps, which G0's counts cannot. Elle measured this instrument's identity on 5 years of real OHLC:
a drawdown-shaper, not an alpha source (`docs/CONVICTION_LIVE.md`). It is imported here as exactly that.

**In scope.** The κ law and its constants; the Q32.31 control projection; the spec-decode observation
adapter; the operator API; composition with G0 and the MTP lanes governor; the laws the loop must obey;
the text-κ diagnostic boundary; `ts-rs` bindings; verification against Elle (fixtures and live D1 replay);
the preregistration this design requires before any live claim.

**Non-goals.** Raising throughput by itself (it can only remove speculation; any throughput gain must come
from wasting fewer verify rows, measured). Changing the acceptance rule (lossless stays G0 C1). Moving
automaton confidence. Ranking atoms or memory. Any energy or free-energy claim. Any change to Elle's code,
Elle's D1, or Elle's trading behaviour.

# 2. What is actually live (read from source, 2026-11-30)

| Instrument | Code | Math | Consumer | Status |
|---|---|---|---|---|
| Conviction κ | `recovery.ts::stepAsymmetricZ`, `conviction.ts` | `z' = (1−ρ)z + w·(+s/φ or −φs)`, `κ = logistic(z)`, `s = ρ·zMax/φ` | Elle trading cron: de-risk trim `entryQty·min(1, κ/0.5)` | LIVE in production; ledger unconditional, trim executor gated by `ELLE_CONVICTION_ENFORCE=on` |
| Text κ (`lex2`) | `journal.ts::computeKappaDetail` | lexicon balance + connective structure + texture → tanh → [0,1], 4 dp | journal and chat phase-state (`kappa-dynamics.ts`, dt = 1 step) | LIVE as diagnostic; header: "STUB. NOT VALIDATED. DO NOT RANK ON THIS." |

These are two different instruments that share a Greek letter. The conviction channel did not "open the
ranking gate" on text κ; it never used text κ. `journal.ts`'s STUB header is accurate for what it
describes (section 3, finding A1).

# 3. Adversarial audit of the 2026-11-29 Grok draft

The draft (owner attachment, "Adversarial audit + immutable contract") was checked line by line against
the pinned sources. Verdict: the two-instrument split, de-risk-only rule, and L1–L8 direction are right.
The following are wrong or incomplete, and this design corrects them.

| # | Draft claim | Finding | Correction in this design |
|---|---|---|---|
| A1 | The journal STUB header is stale because conviction already ranks on κ | Conflates instruments. Text κ is still unvalidated; conviction κ is a separate law in `recovery.ts` | Header is correct; text κ stays diagnostic (L4) |
| A2 | κ ∈ (logistic(−3), logistic(+3/φ²)) ≈ (0.047, 0.953) | Arithmetic wrong. Recovery rail is `zMax/φ² = 1.1459`, logistic of that is **0.7588**. 0.953 is logistic(+3), the symmetric regulator's rail (`recovery.ts:187` comment) | κ ∈ (0.04743, 0.75876), open (5.3) |
| A3 | Status from "z vs ± rails / 2" | Thresholds are asymmetric: strained `z < −zMax/2 = −1.5`; charged `z > zMax/(2φ²) = 0.57295` | Exact constants in 5.1 |
| A4 | "ATR poisoning: a huge first move sets a large scale" | Half right. The first observed move always has `w = 0.5` whatever its size (`atrPrev = |ret|`). The real exposure is the following ~22 observations, where an inflated Wilder scale under-weights genuine strain | Kept as residual risk R4; spec adapter seeds its scale from the first *deviation*, and the preregistration reports early-step behaviour |
| A5 | Float identity between TS and Rust for κ | Not guaranteed. `z` uses only `+ − × ÷`, IEEE-exact in both languages; `κ` needs `exp`, and V8 and Apple libm may differ by an ulp | `z` bitwise; κ(f64) ≤ 1 ulp, reported; control never uses f64 κ (L9) |
| A6 | Feed `e_t` into `update_from_prediction_error` | Contradicts G0 C4 and RC7: token acceptance must never move automaton confidence | Acceptance feeds governor and operator only (L11) |
| A7 | Throttle "when status is Strained" | A band switch is a cliff; Elle uses the proportional fraction | Proportional cap `max(1, ⌊base·min(1, κ/½)⌋)` (8.1) |
| A8 | Text κ computed "after draft acceptance" each step | Puts detokenisation and regex on the per-step control plane | Text κ only at request end, feature-gated (section 10) |
| A9 | Attach conviction "to a price analogue" left undefined | No observation was specified for decoding | Adapter `spec_accept_dev_v1` (section 6) |
| A10 | Side/thesis and entry-qty high-water risks | Real in trading; they do not exist in the spec adapter if bases are frozen per policy version | Thesis fixed, no `side` input; bases immutable per policy version (6, 8.1) |

Residual risks carried forward (not fixable by design, measured instead): R1 lexicon gaming of text κ
(irrelevant to control by L4); R2 no cross-sequence coupling (each sequence is independent, by design);
R3 the operator detects deterioration *relative to a proposer's own history*, so a proposer that is
uniformly bad reads neutral (G0's level estimate handles that, section 8); R4 early-scale under-weighting
(A4).

# 4. The unified loop: roles

This extends G0's four-role table with the operator and the decision model. No role may do another's job.

| Role | Component | Decides | Never does |
|---|---|---|---|
| Proposer | MTP heads (if discovered), DFlash2 drafter, prompt lookup, retrieval atoms | Offers a draft chain as a `ProposerEnvelope` | Judges itself; moves confidence |
| Decision model (deferred, G1/G2) | Nexus decision 4B (`frontier/decision_model.py` protocol) | May *propose* an allocation as an envelope | Is the gate; reads raw logits; bypasses the governor |
| Gate | Meta Automaton `transition` (Ares `automaton.rs` semantics) | Admit / clarify / reject each envelope on identity, version, expiry, floor | Reads acceptance or the operator; chooses depth |
| **Prediction operator** (this design) | `src/rt/predict/` | Caps: `L_cap` per key, `lanes_cap` | Chooses L; admits anything; raises any resource; moves confidence |
| Governor | G0 Q32.31 selector + lanes governor | Which admitted chain, which `L ≤ min(n_k, L_cap)`; lanes `≤ lanes_cap` | Exceeds a cap; admits a rejected envelope |
| Acceptance | Target verify forward (`draft_count ≤ 16`, `GdnReplay`) | Which draft tokens are kept | Sees proposer identity or the operator |

```text
proposers ──envelopes──▶ GATE (automaton) ──admitted──▶ GOVERNOR (G0) ──(k, L)──▶ VERIFY (engine)
                                                         ▲   ▲                         │
                                       L_cap, lanes_cap  │   │ ProposerStats (counts)  │ StepOutput:
                                                         │   └─────────────────────────┤ drafted D, accepted A
                                          PREDICTION OPERATOR ◀──── observation ───────┘ (after the step)
external verifier receipt ──VerifiedOutcome──▶ GATE confidence   (acceptance never goes here)
```

Hot-path rule: the operator runs on the Rust control plane after `complete_step` returns a `StepOutput`,
before the next `StepPlan` is built. It is never in the Metal or MLX graph and never blocks the executor.

# 5. The conviction law (`CONV_DEF = "asym_logodds_v1"`)

## 5.1 Constants (immutable)

```rust
/// Frozen. Any change is a new CONV_DEF plus an amendment (section 16).
pub const CONV_DEF: &str = "asym_logodds_v1";
pub const PHI: f64 = 1.618_033_988_749_895;      // bits 0x3FF9E3779B97F4A8 == (1 + 5f64.sqrt()) / 2
pub const ASYM_RHO: f64 = 0.10;                  // bits 0x3FB999999999999A
pub const ASYM_Z_MAX: f64 = 3.0;                 // bits 0x4008000000000000
pub const KAPPA_NEUTRAL: f64 = 0.5;              // bits 0x3FE0000000000000
pub const CONVICTION_ATR_N: f64 = 22.0;          // Wilder window, observations
pub const TRIM_MIN_FRACTION: f64 = 0.05;         // bits 0x3FA999999999999A (Elle price adapter only)
// status thresholds (on z, never on κ)
pub const STRAINED_Z: f64 = -ASYM_Z_MAX / 2.0;                 // −1.5
pub const CHARGED_Z: f64 = ASYM_Z_MAX / (2.0 * PHI * PHI);      // 0.5729490168751578
```

A unit test MUST assert `PHI.to_bits() == ((1.0 + 5f64.sqrt()) / 2.0).to_bits()` and MUST assert that the
SHA-256 of the canonical string below equals the frozen digest. The canonical string is exactly (LF line
endings, trailing LF):

```text
CONV_DEF=asym_logodds_v1
PHI=3FF9E3779B97F4A8
ASYM_RHO=3FB999999999999A
ASYM_Z_MAX=4008000000000000
KAPPA_NEUTRAL=3FE0000000000000
CONVICTION_ATR_N=22
TRIM_MIN_FRACTION=3FA999999999999A
STRAINED_Z=-ASYM_Z_MAX/2
CHARGED_Z=ASYM_Z_MAX/(2*PHI*PHI)
```

Frozen digest: `d8a81ff02c1d6baf682be24867dc3b7d11a76af264c006812c146c2fd6493100`.

## 5.2 The one law

Bit-for-bit the arithmetic of `recovery.ts::stepAsymmetricZ` (default `rho`, `zMax`), in the same
operation order. No `mul_add`, no `f64::exp` here, no fast-math, no reassociation.

```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dir { Strain, Recover }

#[inline]
pub fn step_asymmetric_z(z: f64, dir: Dir, weight: f64) -> f64 {
    let s = (ASYM_RHO * ASYM_Z_MAX) / PHI;
    let w = if weight.is_finite() { weight.max(0.0).min(1.0) } else { 0.0 };
    let z0 = if z.is_finite() { z } else { 0.0 };
    (1.0 - ASYM_RHO) * z0 + w * match dir { Dir::Recover => s / PHI, Dir::Strain => -(PHI * s) }
}

/// Report-only. Never used for a control decision (L9).
#[inline]
pub fn kappa_f64(z: f64) -> f64 { 1.0 / (1.0 + (-z).exp()) }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status { Strained, Holding, Charged }

#[inline]
pub fn status_of(z: f64) -> Status {
    if z < STRAINED_Z { Status::Strained } else if z > CHARGED_Z { Status::Charged } else { Status::Holding }
}
```

Note on the clamp: TS writes `Math.max(0, Math.min(1, weight))`; Rust `weight.max(0.0).min(1.0)` gives the
same result for every finite input, and NaN/±∞ are handled first, identically.

## 5.3 Derived facts (test anchors, computed in f64 2026-11-30)

| Fact | Value | Test |
|---|---|---|
| Strain impulse `φs = ρ·zMax` | 0.30000000000000004 | exact bits |
| Recover impulse `s/φ` | 0.11458980337503155 | exact bits |
| Strain/recover ratio | φ² = 2.618033988749895 | |
| Rails (fixed points at w = 1) | z ∈ (−3, 1.1458980337503155) | open: never reached |
| κ range | (0.04742587317756678, 0.7587608786934366) | open |
| Target-fraction floor | 0.0948517463551336 | |
| One maximal strain from neutral | z = −0.30000000000000004, κ = 0.425557…, fraction = 0.851115 | ≤ 15% cut |
| Maximal strains from neutral to Strained | 7 | not fewer |
| Maximal recoveries from neutral to Charged | 7 | |
| Maximal recoveries from z = −2.9 back to Holding | 5 | |
| 5,000 consecutive maximal strains (f64) | z = −2.9999999999999973 > −3 | open interval holds in f64 |
| 5,000 consecutive maximal recoveries (f64) | z = 1.145898033750314 < rail | |

## 5.4 Q32.31 control projection (the only form the control path may use)

The control path MUST NOT branch on f64 κ. It uses:

```rust
use crate::cordic::q32_31::{Q32_31, exp_neg};

pub const STRAINED_Z_Q: Q32_31 = Q32_31(-3_221_225_472);   // round(−1.5 · 2^31)
pub const CHARGED_Z_Q:  Q32_31 = Q32_31(1_230_398_645);    // round(0.5729490168751578 · 2^31)

/// z quantised with the repo's Q32_31::from_f64 (round half away from zero on the scaled value).
pub fn z_q(z: f64) -> Q32_31 { Q32_31::from_f64(z) }

/// logistic in Q32.31 via hyperbolic CORDIC exp_neg(|z|): deterministic integer arithmetic.
pub fn kappa_q(zq: Q32_31) -> Q32_31 {
    let e = exp_neg(Q32_31(zq.0.saturating_abs()));        // e^{-|z|} in (0, 1]
    let one_plus = Q32_31::ONE.saturating_add(e);
    if zq.0 >= 0 { Q32_31::ONE.div(one_plus) } else { e.div(one_plus) }
}

pub fn status_q(zq: Q32_31) -> Status {
    if zq.0 < STRAINED_Z_Q.0 { Status::Strained } else if zq.0 > CHARGED_Z_Q.0 { Status::Charged } else { Status::Holding }
}
```

Requirements: `|kappa_q(z_q(z)).to_f64() − kappa_f64(z)| ≤ 2⁻²⁸` over z ∈ [−3, 1.146] on a 10,001-point grid
(reported max error); `status_q(z_q(z)) == status_of(z)` on every Elle fixture and on that grid, except
where `z` is within one Q32.31 step of a threshold, which the test lists explicitly (expected: none on the
fixtures). The constants above are exact for the repo's `from_f64`; a test re-derives them. If
`exp_neg` cannot meet the 2⁻²⁸ bound, the implementer stops and records the measured error; the bound is
changed only by amendment, never loosened in the test.

# 6. Observation adapters

The law is fixed; what counts as one observation is an adapter, versioned by `OBS_DEF`. Both adapters share
one core so the Elle parity test exercises the same code the loop runs.

```rust
#[derive(Clone, Debug, PartialEq)]
pub struct ConvState {
    pub z: f64,
    pub step: u64,   // observations taken
    pub atr: f64,    // Wilder EMA of |ret|
}

/// Shared core: exactly conviction.ts::observeCycle after `ret` and `adverse` are known.
pub fn observe_return(st: &ConvState, ret: f64, adverse: bool) -> ConvState {
    let abs_ret = ret.abs();
    let atr_prev = if st.step == 0 || st.atr == 0.0 { abs_ret } else { st.atr };
    let w = if atr_prev > 0.0 { (abs_ret / (2.0 * atr_prev)).min(1.0) } else { 0.0 };
    let dir = if adverse { Dir::Strain } else { Dir::Recover };
    let z = step_asymmetric_z(st.z, dir, w);
    let atr = atr_prev + (abs_ret - atr_prev) / CONVICTION_ATR_N;
    ConvState { z, step: st.step + 1, atr }
}
```

## 6.1 `OBS_DEF = "elle_price_v1"` (parity only)

`ret = (price − prev_price)/prev_price`; `adverse = ret > 0` for short, `ret < 0` for long; invalid price
(non-finite, ≤ 0) or `prev_price ≤ 0` → no step, `prev_price` updated only if the new price is valid. First
sight records the baseline and takes no observation. Includes `trim_qty` and `target_fraction` exactly as
`conviction.ts`. This adapter exists to prove the port against Elle's live code and data. It is not used by
the decode loop.

## 6.2 `OBS_DEF = "spec_accept_dev_v1"` (the decode loop)

One observation per completed verify step for one (sequence, key) with `D > 0` drafted tokens and `A`
accepted (`0 ≤ A ≤ D ≤ 16`), read from `StepPlan` (drafts) and `SeqOutput.accepted_drafts`.

- Rate `q = A / D` (f64; exact rational inputs).
- Level `μ`: Wilder EMA of `q`, n = 22. **First observation for a key** sets `μ = q`, takes **no** z step
  (mirrors first sight).
- Return `ret = q − μ_prev`; `adverse = ret < 0`; then `observe_return`; then `μ = μ_prev + (q − μ_prev)/22`.
- `ret == 0` is a `w = 0` recover observation (leak only), exactly as Elle.
- Not observations (state unchanged, reason recorded): `D == 0`; engine error; a step whose verify was
  cancelled or rolled back for any reason other than draft rejection; a step with `GdnReplay` failure.
- The thesis is fixed ("this key's drafts are accepted as well as they recently were"). There is no side
  input (A10).

State per (sequence, key) is fresh at admission (`z = 0`, `step = 0`, `atr = 0`, no μ) and discarded at
completion or cancel. No cross-request carry-over in v1 (a carry-over arm is a future amendment).

**Key.** Must equal the key G0 uses for `ProposerStats` in the running arm: one pooled key under G0-iso; the
strategy digest under G0-stat. The operator never reads family or strategy otherwise (L12).

# 7. Operator API (Rust, `src/rt/predict/`)

```rust
pub const OPERATOR_DEF: &str = "pred_op_v1";   // composition rules of section 8

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bases { pub l_base: u32, pub lanes_base: u32 }  // frozen per policy_version (8.1)

#[derive(Clone, Debug, PartialEq)]
pub struct Reading {
    pub seq_id: u64,
    pub key: KeyDigest,          // 32-byte; pooled key is SHA-256("pooled")
    pub conv_def: &'static str,  // "asym_logodds_v1"
    pub obs_def: &'static str,   // "spec_accept_dev_v1"
    pub op_def: &'static str,    // "pred_op_v1"
    pub step: u64,
    pub z: f64,                  // report
    pub kappa: f64,              // report only (kappa_f64)
    pub z_q: Q32_31,             // control
    pub kappa_q: Q32_31,         // control
    pub status: Status,          // from status_q
    pub l_cap: u32,
    pub lanes_cap: u32,
    pub mu: Option<f64>,         // None before first observation
}

pub enum NoObservation { NoDrafts, EngineError, Cancelled, RollbackFailure }

pub struct PredictionOperator { /* BTreeMap<(seq_id, KeyDigest), PerKey>, bases, policy_version */ }

impl PredictionOperator {
    pub fn new(bases: Bases, policy_version: PolicyVersion) -> Self;
    pub fn admit(&mut self, seq_id: u64);                         // fresh state
    pub fn observe(&mut self, seq_id: u64, key: KeyDigest, drafted: u32, accepted: u32)
        -> Result<Reading, NoObservation>;
    pub fn skip(&mut self, seq_id: u64, key: KeyDigest, why: NoObservation);   // receipted, no state change
    pub fn caps(&self, seq_id: u64, key: KeyDigest) -> (u32, u32);            // (l_cap, lanes_cap)
    pub fn release(&mut self, seq_id: u64);                       // completion or cancel
}
```

Determinism: `BTreeMap`, no clock, no RNG, no allocation-order dependence. Same inputs → same readings,
bit for bit (T-G1). Every `observe`/`skip` emits a receipt (section 9.3).

# 8. Composition with G0 and the lanes governor

## 8.1 Caps (de-risk only)

`l_base` and `lanes_base` come from the qualified policy config for the current `policy_version`, bounded by
discovered capability: `l_base ≤ min(16, drafter block_size or MTP depth)`, `lanes_base ≤ discovered MTP
heads` (0 lanes if the checkpoint declares none; then `lanes_cap = 0` and L2 does not apply to lanes). They
are immutable within a `policy_version`: no high-water ratchet (A10).

```text
frac_num = min(kappa_q.raw, HALF.raw)            // HALF = 2^30
l_cap     = max(1, (l_base     · frac_num) / HALF.raw)     // integer floor, i128
lanes_cap = max(1, (lanes_base · frac_num) / HALF.raw)     // only if lanes_base ≥ 1
```

So the cap equals the base whenever κ ≥ ½ (neutral or charged) and shrinks proportionally below. At the κ
floor (≈0.047) a base of 16 gives `l_cap = 1`.

## 8.2 Governor composition

- G0 selects `(k, L)` exactly as its section 4, over `L ∈ {0, …, min(n_k, l_cap(key_k))}`. L = 0 stays
  always admissible (that is G0's choice, never forced by κ).
- The lanes governor keeps its own hysteresis band and cool-down (T-G3) and operates within
  `[1, lanes_cap]`. A cap decrease applies at the next plan; a cap increase is only possible as κ recovers,
  which the law already rate-limits (φ² asymmetry).
- Ties, ordering and the i128 cross-multiplication of G0 are unchanged.
- Under G0-iso, `l_cap` is computed from the pooled key, so the permutation test (G0 C3) still holds.

## 8.3 Hard laws (the loop MUST NOT violate any)

| # | Law |
|---|---|
| L1 | De-risk only. `l_cap ≤ l_base`, `lanes_cap ≤ lanes_base`. No resource is ever raised because κ > ½. |
| L2 | No collapse by κ. `l_cap ≥ 1` and `lanes_cap ≥ 1` (when the base ≥ 1). κ alone never sets L = 0 or lanes = 0. |
| L3 | One observation cannot force a regime change that needs accumulation: from z ≥ 0, at least 7 observations to reach Strained; from neutral, one observation cuts a cap by at most ⌈0.149·base⌉. |
| L4 | Text κ never enters any control equation, cap, ranking, acceptance, or gate signal. |
| L5 | `step_asymmetric_z` is the only z update. No alternate integrator, no temperature or logit scaling, no blend with free energy F or with G0's counts. |
| L6 | Observation adapters are versioned by `OBS_DEF`; the decode loop uses only `spec_accept_dev_v1`. |
| L7 | Every stored reading carries `conv_def`, `obs_def`, `op_def`, `policy_version`. Series with different tags are never differenced, compared, or combined. |
| L8 | One function for in-memory, persisted, and replayed state. `z`, `atr`, `step` bitwise equal to Elle's on every fixture. |
| L9 | Control decisions use only the Q32.31 projection (`z_q`, `kappa_q`, `status_q`). f64 κ is report-only. |
| L10 | Off hot path: runs after `StepOutput`, never inside Metal/MLX, never blocks the executor; per-step cost measured against a preregistered µs budget (T-G2). |
| L11 | Token acceptance and operator readings never move automaton confidence and are never inputs to `transition`. Confidence moves only on a sealed `VerifiedOutcome` (9.2). |
| L12 | Isotropy: the operator is keyed exactly as G0's running arm and reads no family or strategy label besides that key. |
| L13 | Lossless is untouched: the operator changes which L is verified, never the acceptance rule. Spec-on vs spec-off identity (T-L1/T-V2) must hold with the operator on. |
| L14 | Fail safe: absent state → fresh neutral state (cap = base, i.e. plain G0). Persisted state whose digest or tags do not verify is refused and replaced by fresh state, with a receipt. |

# 9. Prediction error, confidence, receipts

## 9.1 Units

- Always available: per verify step, rejection share `e = (D − A)/D` ∈ [0, 1], stored as Q32.31 raw.
- When the engine exposes verified-token log-probabilities (additive ABI output, PROPOSED, not in ABI v3
  today): NLL in nats/token of verified tokens under the target (R5 of RT_PERSISTENT_MIND_LOOP_PLAN). Not
  required by v1; the operator does not depend on it.
- Neither is a confidence update. Both go to `ProposerStats`/receipts and the G0 governor.

## 9.2 What may move automaton confidence

Only `VerifiedOutcome`, a sealed type with private fields and no public constructor except from an
external verifier receipt (RT_UNIFIED_RUNTIME_DESIGN RC7: `math_gate`, compiler sandbox, `CapabilityAtlas`,
or a harness check receipt in the harness's meaning of "verified outcome"). The rt port of the gate MUST
reproduce Ares `automaton.rs` semantics and pass the harness parity vectors
(`harness/tests/vectors/automaton_parity.txt`, 2,860 records) before it is wired. G0 places the port at
`src/gate/`; in this repo it goes to `src/rt/gate/` unless the owner says otherwise. The existing
`speculative.rs:289` pattern (`update_from_prediction_error(state, true, error)`) is forbidden here.

## 9.3 Receipts

One JSON line per `observe`/`skip`, appended to the local receipt log (authoritative) and, when the stores
feature is on, to SQLite receipts. Fields: `seq_id`, `step_plan_id`, `step_receipt` (engine SHA-256),
`key`, tags (L7), `drafted`, `accepted`, `q`, `mu_prev`, `ret`, `w`, `dir`, `z_prev`, `z`, `z_q`, `kappa_q`,
`status`, `l_cap`, `lanes_cap`, `skip_reason`, `operator_ns` (measured), and `receipt_digest` =
SHA-256 over the canonical JSON (sorted keys, f64 as shortest round-trip decimal, Q32.31 raw as decimal
string). Receipts never contain token text.

# 10. Text κ (`KAPPA_DEF = "lex2"`): diagnostic boundary

- Optional, behind Cargo feature `rt-text-kappa` (off by default).
- Computed once per request at completion on the detokenised output, or on the text a client already
  returns. Never per step, never on the scheduler thread.
- Port must reproduce `journal.ts::computeKappaDetail` exactly (regexes, weights, 4-dp rounding) and pass
  vectors generated from `elle-worker` like section 13.2. Its series follow `kappa-dynamics.ts` (dt = 1,
  `null ≠ 0`).
- Output goes to receipts and the client. It is a forbidden input everywhere in section 8 (L4).

# 11. TypeScript bindings (`ts-rs`)

- Logic is Rust only. TypeScript receives generated declarations for: `Status`, `Bases`, `Reading`,
  `ObservationReceipt`, `SkipReason`, `DefTags`, `ConvState`, `ElleParityRecord`, and (feature
  `rt-text-kappa`) `TextKappaDetail`.
- Dependency: `ts-rs` pinned with `=` in `Cargo.toml` (repo convention), dev-only feature `ts-bindings`;
  `cargo test --features ts-bindings export_bindings` writes `bindings/prediction-operator/*.ts`. The
  generated files are committed; CI fails if regeneration changes them.
- Serialisation rules (serde and ts-rs MUST agree): `u64`/`i64` ids and every Q32.31 raw value as a
  decimal **string** (`#[ts(type = "string")]`), because JS numbers lose integers above 2⁵³; f64 report
  fields as JSON numbers (shortest round-trip, exact through `JSON.parse`); digests as lowercase hex
  strings; enums as string unions (`"strained" | "holding" | "charged"`).
- Type-check: the bindings must pass `tsc --strict --noEmit` under TypeScript **7.1** (owner-specified
  toolchain) and must also compile under Elle's `typescript ^5.8.3` and elle-worker's `^5.0.0`, so they use
  only interfaces, type aliases and string unions. If TS 7.1 is not installable on the build machine, the
  gate is recorded as blocked, not substituted.

# 12. Module layout and features

```text
src/rt/predict/
  mod.rs          // re-exports, OPERATOR_DEF, feature gates
  law.rs          // 5.1–5.3: constants, step_asymmetric_z, kappa_f64, status_of, canonical digest test
  fixed.rs        // 5.4: z_q, kappa_q, status_q via crate::cordic::q32_31::exp_neg
  observe.rs      // 6: ConvState, observe_return, elle_price_v1, spec_accept_dev_v1
  operator.rs     // 7, 8.1: PredictionOperator, caps
  receipts.rs     // 9.3
  text_kappa.rs   // 10, feature rt-text-kappa
  tests.rs        // 13.1 component gates
src/rt/gate/      // 9.2: automaton port + VerifiedOutcome (if not already landed by G0 work)
fixtures/predict/ // elle_conviction_v1.jsonl, grid vectors, digests
bindings/prediction-operator/   // ts-rs output
```

Features: `rt-predict` (default off until QUALIFIED), `rt-text-kappa`, `ts-bindings` (dev). The operator
compiles without `rt-mlx` so all component tests run on CPU.

# 13. Verification

A red suite blocks everything downstream. No live run starts until 13.1 and 13.2 are green and the
preregistration in 13.4 is frozen.

## 13.1 Component gates (CPU, deterministic)

| Gate | Pass |
|---|---|
| P-C1 constants | bit checks and frozen canonical digest (5.1) |
| P-C2 law anchors | every row of 5.3 reproduced exactly (bits where stated) |
| P-C3 open interval | 10⁶ maximal strains and 10⁶ maximal recoveries stay strictly inside the rails; random mixed sequences (seeded, 10⁶ steps) never leave (−3, 1.1459) |
| P-C4 projection | 5.4 error bound and status agreement |
| P-C5 laws | property tests for L1, L2, L3, L9, L12, L14 (permutation of source labels under the pooled key gives identical caps) |
| P-C6 adapter | `spec_accept_dev_v1` hand-computed sequences incl. first observation, `ret = 0`, `A = 0`, `A = D`, D = 0 skip, error skip |
| P-C7 determinism | same input stream twice → identical receipt digests (T-G1) |
| P-C8 bindings | `ts-rs` export stable; `tsc` checks of 11 |
| P-C9 gate port | harness automaton parity vectors, all 2,860 records equal; `VerifiedOutcome` not constructible outside its module (compile-fail test) |

## 13.2 Elle parity (fixtures from Elle's own code)

- Generator: a script in this repo (`scripts/predict/gen_elle_vectors.*`) that imports `recovery.ts` and
  `conviction.ts` from a read-only `elle-worker` checkout at a recorded commit and drives Elle's exported
  functions (`stepAsymmetricZ`, `observeCycle`, `reading`, `trimQty`, `targetFraction`, `replayBars`). It
  never re-implements them and never writes into `elle-worker`.
- Header: elle-worker commit, SHA-256 of both source files, Node version, generator SHA-256, fixture version.
- Content: (a) a grid of `stepAsymmetricZ` cases incl. NaN/±∞/negative/>1 weights and non-finite z;
  (b) ≥ 1,000 seeded synthetic price paths, long and short, incl. zero moves, invalid prices, first-sight;
  (c) `replayBars` on those paths.
- Gate P-E1: `z`, `atr`, `prev_price` bitwise (`to_bits`); `step`, `status`, `trim` equal; `kappa` and
  `targetFraction` |Δ| ≤ 1 ulp with the maximum reported; any `trim` disagreement caused by a κ ulp
  difference is listed individually (expected none).

## 13.3 Elle live verification (read-only)

- P-E2: export Elle's live rows with read-only `SELECT`s from D1 (`elle_conviction`,
  `elle_conviction_replay.trajectory_json`) through the owner's existing Cloudflare access. Store the export
  with its SHA-256 and timestamp under `evidence/predict/elle-live/`.
- Replay each `elle_conviction_replay` trajectory through `elle_price_v1` from its entry bar; every bar's
  `k`, `s`, `tf`, `trim` must match (κ ≤ 1 ulp). For `elle_conviction` rows, check `status`, `kappa`,
  `target_fraction` are consistent with stored `z`.
- Constraints: no writes to D1, no change to `ELLE_CONVICTION_ENFORCE`, no trading call, no credential in any
  file or receipt.
- Label after passing: the port is LIVE-MEASURED against Elle's production ledger. This says nothing about
  decoding.

## 13.4 Preregistration required before any decode claim

File: `docs/RT_PREDICTION_OPERATOR_PREREGISTRATION.md`, frozen before the first live decode run.
Entry condition: G0's own gates (G-ID, G-DET, G-ISO) pass on this machine.

- Arms (new IDs): B (L = 1 baseline), G0-iso, **G0-iso+K**, G0-stat, **G0-stat+K**. Everything else
  matched: model, prompts by hash, greedy, seeds, AC-power and GPU-idle gate, calibration table.
- Workloads: the frozen G0 prompt set **plus** a regime-shift set (multi-turn agent traces whose content
  switches domain mid-generation: tool output, code ↔ prose, language switch), fixed by hash.
- H-K1 (left tail, primary): wasted verify rows (`Σ(L − A)` over steps) per 1,000 emitted tokens in the
  worst-decile 64-step windows is lower for +K than for the matched G0 arm; bootstrap 95% CI excludes 0.
- H-K2 (non-inferiority): end-to-end tok/s (operator time included) of +K ≥ matched G0 arm − 2%.
- H-K3: P99 TBT of +K not worse than the matched G0 arm beyond measured noise.
- G-ID unchanged (token identity vs B, same ε policy as G0); operator µs/step reported separately.
- Falsifier: H-K1 fails → `rt-predict` stays off; negative result recorded in the failure ledger.
- Bound to state in the prereg before running: the cap only binds while κ < ½, i.e. after adverse
  deviations, so the largest possible saving is the wasted rows G0 spends at `L > l_cap` in those windows;
  compute that ceiling from G0 receipts first and do not run +K if it is below the noise floor.

# 14. Implementation order and definition of done

1. `law.rs`, `fixed.rs` with P-C1–P-C4.
2. `observe.rs` with P-C6; Elle generator and P-E1.
3. `operator.rs` and `receipts.rs` with P-C5, P-C7.
4. `ts-rs` bindings with P-C8.
5. `src/rt/gate/` port with P-C9 (skip if G0 work already landed it; then reuse).
6. P-E2 live Elle replay (read-only).
7. Wire into the scheduler/driver behind `rt-predict`, after G0 is wired: caps passed into G0's candidate
   set; skip reasons from `StepOutput`. Full suite green: `cargo test --features "rt-engine rt-mlx rt-stores rt-predict" --lib rt::`,
   native suites, plus the new gates.
8. Freeze 13.4, then run it.

README: add the operator under the architecture tree and the design-document list in the same commit as
step 7; add a short evidence section when 13.2/13.3 pass.

Done (QUALIFIED) = P-C1–P-C9, P-E1, P-E2 green and 13.4's H-K1–H-K3 pass. Anything less is labelled by what
passed.

# 15. Not claimed

No throughput gain is claimed for the operator by design; it only removes speculation. No claim that κ
measures correctness, truth, or quality of text. No claim that text κ is validated. No energy, entropy or
free-energy quantity. Elle's trading results are evidence for the instrument's identity as a drawdown-shaper
on prices only; transfer to decoding is the hypothesis H-K1, untested.

# 16. Amendments and changelog

Amendments are appended below with a date, a reason, and new def strings or arm IDs. Earlier text is never
edited, except typo fixes that change no number, constant, law, or gate.

1.0.0 — 2026-11-30 — First frozen version. Adversarial review of the Grok draft folded in (section 3).

## Amendment A1 — 2026-12-08 — reconcile with Kappa Automaton Amendment A1

**Reason.** This design (1.0.0) was frozen earlier on 2026-11-30 than the owner's Kappa Automaton
Amendment A1 (`KAPPA_AUTOMATON_AMENDMENT-2026-11-30.md`, recovered original, sha256 `af5d6f4e…`).
That amendment governs where the two disagree. The audit on 2026-12-08 found five conflicts; this
amendment resolves each one. No constant in 5.1 moves, `CONV_DEF = "asym_logodds_v1"` is unchanged, the
frozen digest `d8a81ff0…` is unchanged (re-verified 2026-12-08), and all v1.0.0 text above stays as written.

**New def strings.** `OBS_DEF = "spec_accept_dev_v2"` replaces `spec_accept_dev_v1` for the decode loop.
`OPERATOR_DEF = "pred_op_v2"` replaces `pred_op_v1`. `KAPPA_DEF = "seam_v1"` is reserved. `"spec_accept_dev_v1"`
and `"pred_op_v1"` are retired unimplemented: no receipt may carry them.

### A1.1 Deviation scale replaces the price/ATR heritage (Kappa A1 §A1.6 FIX + DISCARD)

- The running scale stays: it makes `w` measure how unusual a deviation is *for this key*, which is what
  keeps a uniformly mediocre proposer from reading permanently strained (risk R3). Raw `|e|` clamped to
  [0, 1] is rejected for that reason.
- It is renamed and re-scoped. In `spec_accept_dev_v2` the per-key state is
  `{ z, step, dev_scale, mu }`, where `dev_scale` is a Wilder mean of `|q − μ_prev|` with n = 22 (the same
  update as 6's `atr`, applied to deviations, never to prices). Seeding: the first *deviation* sets
  `dev_scale = |q − μ_prev|`, as 6.2 already required; if that is 0, `w = 0` until a non-zero deviation
  arrives.
- The observation is the prediction error `e_t = q − μ_prev` (Kappa A1 names it `e_t`); `adverse = e_t < 0`.
  `w = min(1, |e_t| / (2·dev_scale_prev))`.
- `prev_price`, `entry_qty`, `trim_qty`, `target_fraction`, `TRIM_MIN_FRACTION` use, and `elle_price_v1`
  leave the operator API entirely. They live only in a `#[cfg(test)]` parity module that proves the shared
  law and the shared Wilder update bit-for-bit against Elle (13.2). The decode path cannot call them.
- `CONVICTION_ATR_N` keeps its frozen value and digest entry; in the decode path it is read only as the
  Wilder window `n = 22` of `dev_scale`.

### A1.2 ρ calibration is reported, never applied (Kappa A1 §A1.4)

New report gate **P-R1**: run the superposition-holding estimator (`elle-worker/corpus/canon/papers/
superposition-holding.md` §3.3: `σ_v² = −Cov(d_k, d_{k+1})`, `σ_w² = Var(d_k) − 2σ_v²`, Bartlett floor) on
the `e_t` series of the preregistered workload and report `ρ̂ ≈ σ_w/σ_v` with its interval beside the frozen
0.10. If `ρ̂` is not estimable the report says "not yet estimable". `ρ̂` never feeds back into the law; a
materially different `ρ̂` is grounds for a new `CONV_DEF` by amendment only. P-R1 is added to 13.4 as a
required report and to 14 step 8.

### A1.3 Seam κ gets its own tag (Kappa A1 §A1.6 FIX)

`KAPPA_DEF = "seam_v1"` is reserved for the PAMI/PFAR cross-modal seam κ (a third instrument). L7 is
extended: readings tagged `asym_logodds_v1`, `lex2` and `seam_v1` are never differenced, compared,
combined, or written to the same series or receipt kind. Seam κ is a forbidden input everywhere in
section 8, exactly like text κ (L4).

### A1.4 No new floor from `TRIM_MIN_FRACTION` (Kappa A1 §A1.6 UNDECIDED → decided)

The decode loop's floor is L2 (`l_cap ≥ 1`, `lanes_cap ≥ 1`); a second floor would be redundant.
`TRIM_MIN_FRACTION` stays in 5.1 and the frozen digest only because removing it would change the digest; it
is used solely by the Elle parity module.

### A1.5 Receipts are typed binary, not JSON (owner rule: no JSON inside the model boundary)

Supersedes the encoding in 9.3 (the field list stays).

- Receipts are a FlatBuffers table `PredictReceipt` in a new `schema/predict_receipt.fbs`, namespace
  `RtPredict`, beside `schema/kv_blob.fbs`. Ids and Q32.31 values are integer fields; f64 report fields are
  `double`; digests are 32-byte vectors.
- `receipt_digest` = SHA-256 over the canonical FlatBuffers bytes (fields written in schema order, no
  optional defaults elided).
- Storage: the local append-only receipt file (length-prefixed FlatBuffers records, authoritative) and,
  with `rt-stores`, the existing SQLite `rt_store_receipt` table (`kind = "predict"`, `detail` = the
  FlatBuffers bytes).
- `ts-rs` (section 11) generates display types for TypeScript only; it is not a storage format.
- Elle fixtures (13.2): the generator runs outside the model boundary and only drives Elle's own code; it
  writes plain-text lines of hex `f64::to_bits` values plus integer fields, not JSON/JSONL. The Rust parity
  test parses those lines.

### A1.6 Branch and merge

Rebased onto `main` with only this document and its README entry (`docs/RT_MASTER_TODO.md` was already on
`main`, byte-identical). Merge requires owner sign-off on this amendment. Kappa A1 §A1.7's condition that
WO-A first restore the repository is met. No code is written against this design until it is merged.

1.0.0-A1 — 2026-12-08 — Amendment A1: deviation scale, ρ̂ report gate P-R1, seam κ tag, no TRIM floor,
typed FlatBuffers receipts; new `OBS_DEF` and `OPERATOR_DEF`.

## Amendment A2 — 2026-12-08 — f64 kappa parity bound is 2 ulp (owner sign-off 2026-12-08)

**Reason.** Gate P-E1 (13.2) and finding A5 bounded Rust-vs-Elle f64 kappa and target fraction at
"≤ 1 ulp". The first parity run (fixture `elle_conviction_v1`, elle-worker `58b1ee93`, Node v26.0.0,
macOS arm64, rustc 1.100.1) measured a maximum of **2 ulp**. Root cause: V8's `Math.exp` and Apple
libm's `exp` each round within about 1 ulp of the true value, but not identically. For
`z = 0xBFD7E72C173645AC`, `exp(-z)` is `0x3FF73E9EE14A3D52` in V8 and `…3D53` in Rust. That 1-ulp gap
passes through `1 + e` and the reciprocal, giving kappa `0x3FDA17BEB90D5AAB` (Elle) vs `…5AA9` (Rust),
2 ulp apart. A5's 1-ulp figure did not account for that propagation. The port is not wrong: z is
bit-identical on every record.

**Measured** over 18,310 `observeCycle` records and 17,775 replay bars: kappa identical on 95.5%,
1 ulp on 3.2%, 2 ulp on 1.3%, never more. Target fraction has the same spread (it is `kappa / 0.5`).
Zero trim differences.

**Change.** In P-E1, kappa, target fraction, replay `finalKappa` and `minKappa` must agree within
**2 ulp**. The test reports the maximum and the histogram on every run. Everything else stays bitwise:
the 408-case `stepAsymmetricZ` grid; `z`, `step`, `dev_scale`/`atr` and `prev_price` on every record;
status; and **every trim**. The trim check is now unconditional (A5 had allowed a trim to differ if
caused by a kappa ulp; the run showed none, so that allowance is withdrawn). A pinned test checks the
root-cause example: Rust's `exp(-z)` is within 1 ulp of V8's recorded value, and the two kappas are
within 2 ulp.

**Unchanged.** Law L9 already keeps f64 kappa out of every control decision; the control path uses
only the Q32.31 projection (5.4), which is integer arithmetic and identical on every platform. No
constant, digest, `CONV_DEF`, `OBS_DEF` or `OPERATOR_DEF` moves.

1.0.0-A2 — 2026-12-08 — Amendment A2: P-E1 f64 kappa / target-fraction bound 2 ulp (measured,
root-caused to libm `exp`); trim parity made unconditional.
