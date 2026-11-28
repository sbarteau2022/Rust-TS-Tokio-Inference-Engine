---
title: "rt v2: items to reconsider under Q32.31 and the typed-IR-only model boundary"
document_type: "design-review"
version: "1.1.0"
date: "2026-11-26"
author: "Claude for Stewart Barteau"
status: "PROPOSED guidance (owner request); nothing here is implemented"
related_documents: ["RT_UNIFIED_RUNTIME_DESIGN.md", "RT_CONTEXT_TRIE_DESIGN.md", "RT_CONTEXT_TRIE_AUDIT.md", "RT_STORES_INTEGRATION_DESIGN.md", "RT_ABI_V2_DESIGN.md"]
visual: "claude.ai artifact 'rt v2 Runtime Flow' (status marks: Complete and Certified / Design.md / Needs to be Reconsidered)"
---

# Rules

1. **Q32.31 everywhere on the runtime side.** Geometry, phases, scores and stored addresses are Q32.31 in one 64-bit word: two's complement, carried as u64, i128 accumulators. This is the existing convention verified in `PhyEngLastExam/harness/runtime/core_lm/src/geometry/{fixed,lorentz}.rs` and in the C06 microkernel spec. Angles are pi-units (2^31 = π, so a full turn is 2^32 raw). f64 appears only in named, receipted reduction stages.
2. **Only typed IR crosses into the model boundary.** No JSON and no prose on that path. Inside the process, callers pass typed structs (`StepPlan`, `rt_page_ref`, the GMRC recall bundle, `ProposerEnvelope`); binary frames (GTK2, GPF2, AMST, `.amvk`, GMRC wire) exist only at process edges. (1.1.0: this replaces the 1.0.0 advice to follow the frame pattern in process; see `RT_UNIFIED_RUNTIME_DESIGN.md`.)
3. **Tensors keep a float dtype.** Weights and logits stay in the model's native dtype. The owner set K/V to f16 or bf16 with lazy per-block allocation (1.1.0; RC5 in `RT_UNIFIED_RUNTIME_DESIGN.md`).

# Computed bounds

| Bound | Value |
|---|---|
| Range / ulp | ±2^32 ≈ 4.29e9 / 2^−31 ≈ 4.66e-10 |
| Raw i128 Minkowski sum safe | radius ≤ 22.18 (cosh r < 2^31) |
| cosh d fits one Q32.31 word (`inner_product_wide` does not saturate) | d ≤ 22.87, so radius ≤ 11 per point |
| Smallest distance resolvable after coordinate rounding | ≈1.0e-3 at r 6.3, 6.4e-3 at r 10, 0.13 at r 16 |
| TPPE margin 1 − ρ at p = 262,144 | 5.8e-10 = 1.25 ulp (saturates) |

# RC1: L3 geometry and stored block addresses (`ctx_trie.rs`, `store/kv_tier.rs::block_address`)

**Why.**
- Everything is f64.
- The signature is (−,+,+,+) where the convention is (+,−,−,−).
- Radius encodes depth and direction is a random hash, so the geometry carries no reuse value.
- Strict radius order holds only through depth 271 in f64, and siblings past depth 40 share an address.

**Advice.**
- Build points with `Q32_31` and `LorentzVector`: cosh and sinh from the hyperbolic CORDIC in `src/cordic.rs`, direction from the pi-unit circular CORDIC.
- Radius comes from the value model (RC2), capped at 11.
- To rank, compare the raw i128 sum before the shift. acosh is monotone, so no transcendental is needed and ties are exact.
- Inside one trie, rank with integer tree quantities first (depth, LCA depth).
- Re-placement appends an address revision (0006).

**Certify.**
- CPU/GPU bit parity.
- On the hyperboloid within a stated ulp bound.
- No saturation across the radius range.
- A signature-flip mutation is caught.

# RC2: Placement policy (`policy.rs`, `ctx_ab.rs`)

**Why.** f64 scores, no value model, no relations; the A/B was withdrawn (see the audit).

**Advice.**
- Relational context storage policy in integers: V = P · C.
  - C (u64) is the prefill tokens at risk.
  - P is Q32.31 in [0, ONE].
- Idle decay as `P >> (idle_ticks / half_life)`.
- P comes from L2 edges (`next`, `derived_from`) and integer fan-out.
- Keep leaf-first.
- Total order (V descending, page ref).

**Certify.** Headroom and power check first, realistic traces, arms H0 / S0 / R1 / R1H, fresh seeds, a fresh-context review, then the owner's bench-before-production gate.

# RC3: TPPE positional state (`native/rt/rt_position.cpp`)

**Why.** The recurrence, wrap and radial law are f64, and carrying ρ = tanh(u/2) saturates near 2^18 tokens in Q32.31.

**Advice.**
- Phases in pi-unit Q32.31, wrapped by taking the low 32 bits.
- Angles from integer CORDIC.
- Carry u, never ρ.
- Compute the scale as 1 + g·(1 − 2e^−u/(1 + e^−u)) with CORDIC e^−u; record underflow as a saturation event.
- Convert to the tensor dtype once, at the rotation.

**Certify.** `tppe_pages.py` goldens within a stated ulp; spiral monotonicity in u over 10^3 rotations; CPU/GPU parity.

# RC4: Tensor payloads and stored numbers in SurrealDB (`store/*`, `db/surreal/rt`)

**Why.**
- K/V bytes travel as hex in SurrealQL and come back as JSON number arrays parsed by serde_json, then go into `rt_page_write`. JSON is on the path that feeds model state.
- Addresses and salience are stored as floats.

**Advice.**
- A typed binary frame for payloads: SurrealDB binary RPC (CBOR; verify on 3.3.5) or a digest-addressed blob tier.
- JSON only for control-plane metadata.
- Restore = frame → digest check → `rt_page_write`.
- Add canonical Q32.31 words in an additive migration (`h3_q3231: array<int,4>`, `t2_pi_q3231: array<int,2>`); floats become derived only.

**Certify.**
- A byte-exact binary round trip.
- A test that fails if serde_json touches a payload byte.
- An exact integer round trip of every stored word.

# Changelog

1.0.0 — 2026-11-26 — Written on owner request, alongside the status-marked runtime flow artifact.

1.1.0 — 2026-11-27 — Rule 2 corrected after the owner's one-protocol directive: typed structs in process, frames only at process edges. Rule 3 updated: K/V is f16 or bf16. RC5–RC7 are in `RT_UNIFIED_RUNTIME_DESIGN.md`.
