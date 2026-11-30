---
title: "Master design spec and roadmap: rt inference server first, then the paired system"
document_type: "architecture"
version: "0.1.0"
date: "2026-11-29T21:30:00Z"
implementation_date: null
author: "Claude for Stewart Barteau"
reviewers: []
status: "PROPOSED. Owner review pending. Nothing here changes a frozen preregistration."
related_documents: ["RT_UNIFIED_RUNTIME_DESIGN.md", "RT_ABI_V3_DESIGN.md", "RT_FORWARD_PASS_POLICY.md", "RT_MOE_E2E_DESIGN.md", "RT_STORES_INTEGRATION_DESIGN.md", "RT_CONTEXT_TRIE_DESIGN.md", "RT_METAL4_SPLITKV_THROUGHPUT_PREREGISTRATION.md", "NEXT_STEPS.md"]
---

# 0. Purpose and reading order

This is the top-level map. It states the end goal, the pieces, how they connect, where each
piece stands today (with an evidence label), and the roadmap for each piece. Detailed designs
stay in their own documents; this file points to them and does not replace them.

Owner direction (2026-11-29): **build and qualify the server first.** Other pieces are designed
here so the server's boundaries do not have to change later, but they are not built until the
server milestones in section 3 pass.

Evidence labels: **PROPOSED** (designed, not built), **COMPONENT-TESTED** (unit or synthetic
tests pass), **LIVE-MEASURED** (measured on the real model), **QUALIFIED** (passes its frozen
preregistered gates). A failing suite blocks everything downstream (owner rule).

## 0.1 Where things live (owner, 2026-11-29)

| What | Location |
|---|---|
| Server (this repo) | GitHub `sbarteau2022/rust-ts-tokio-inference-engine`; local `~/Desktop/GitHub/Rust-TS-Tokio-Inference-Engine` |
| Harness (PLE) | `~/Desktop/Competitions/PhyEngLastExam/harness` |
| AI Research and Preprint Vault | `~/Desktop/Ai Research and Preprint Vault` |

The vault holds the most relevant and current research on the server, the harness, hyperbolic
geometry and attention. Read it before designing; designs that belong on paper (for example the
Meta-Automaton) are written there. It is also the source for training data and for serverless
recall without drift (Qdrant Edge shard `qdrant-edge-research-v1` lives inside it).

# 1. End goal

One local system on constrained Apple Silicon (M5 Pro, 48 GB, macOS 27.2) that pairs:

1. **rt inference server** — Rust/Tokio control plane + C++20/MLX/Metal engine over C ABI v3,
   custom kernels, exact attention by default.
2. **Long-horizon agentic harness** — the PLE harness (`~/Desktop/Competitions/PhyEngLastExam/harness`).
3. **Mind and memory stores** — SurrealDB (`globalmind`: atoms, H3×T2 addresses, tensor-K/V
   index), Qdrant (research library, short-term memory) with Qdrant Edge local.
4. **Telemetry** — local SQLite receipts (authoritative) and HyperDX (optional export).
5. **Active inference / FEP resource policy** — fail-closed Q32.31 selection
   (`src/rt/active_inference.rs`), proposed FEP optimizer research.
6. **Dissipation optimization** — reduce the energy cost of resource consumption, measured,
   never inferred from token counts.

Store topology (owner, 2026-11-29): **local first.** The primary SurrealDB is an embedded local
`globalmind.surreal` with a memory-management layer; `:8000` is the backup and the deposit
target under storage pressure. Qdrant Edge is local and serves the model; the hosted Qdrant is
the immutable backup and the source for pre-populating a model's RAG store for a build.

# 2. Architecture and boundaries

```text
PLE harness (agent loop, tools, judges)            [later: client of the server]
   │  HTTP (server front, S6)          │ store contract (C1)
   ▼                                   ▼
rt server: Rust control plane ── C ABI v3 ── C++/MLX/Metal engine
   scheduler, pages, ctx_trie,          executor, PagePool, SnapshotStore,
   active_inference, store/             custom kernels (Metal 4.1)
   │                                     │
   ├── globalmind.surreal (embedded primary; :8000 backup/deposit)
   ├── DiskBlobStore (.rtkv/.rtst tensor bytes, SHA-256)
   ├── Qdrant Edge (local recall)  ── hosted Qdrant (backup, pre-population)
   └── SQLite receipts ── HyperDX (export only after readback works)
```

Fixed boundary rules (from existing designs, restated):

- Exact attention by default (Arm B). Approximate or geometric selection only as a gated,
  preregistered ablation (RT_FORWARD_PASS_POLICY.md §4).
- Only L0 trie paths authorize reuse of stored bytes (RT_CONTEXT_TRIE_DESIGN.md).
- Tensor bytes never go into SurrealDB; Surreal holds identity, geometry and indexes; bytes live in
  DiskBlobStore referenced by digest (`src/rt/store/disk_tier.rs`).
- One deterministic gate in Q32.31; a model (for example Nexus 4B) may only propose
  (RT_UNIFIED_RUNTIME_DESIGN.md decision 3).
- Records are content-addressed and append-only, so local ↔ server sync cannot conflict.

# 3. The server (first): status and roadmap

## 3.1 Status today (read 2026-11-29)

| Area | State | Label | Source |
|---|---|---|---|
| Model-agnostic ABI v3 executor, Qwen3.6Cyber (30 gated-delta + 10 full-attention layers, 256 experts top-8) | runs end to end | LIVE-MEASURED | RT_FORWARD_PASS_POLICY.md §5 |
| Decode step, L=1 | eval 11.6–13.4 ms median, step total 16–18 ms median (rt-v3 profile logs) | LIVE-MEASURED (not under a preregistration) | evidence/rt-v3/p0_profile_*.log |
| MoE E2E gates, run 1 | G1b, G3, G4, G6, G7 pass; G1a, G2, G5 fail | LIVE-MEASURED | RT_MOE_E2E_DESIGN.md |
| Decode attention paths | Arm B (concatenate + SDPA, default), Arm C (`rt_paged_decode_bf16`), int4 split-K (`foscar`) | present in code | rt_mlx_model_executor.cpp |
| Speculative draft path | `draft_count` and `GdnReplay` exist in the executor | present, not qualified here | rt_mlx_model_executor.cpp |
| Metal 4.1 kernels (matmul, MoE, Split-KV, GDN) | parity 10/10 on synthetic data | COMPONENT-TESTED | rt_m4_bench |
| Split-KV vs exact bf16 | slower than SDPA at 8K–32K; tied at 128K; 19–28 GB/s vs 98–151 | exploratory only (battery) | evidence/rt-m4-splitkv-throughput/20261129T193709Z.jsonl |
| Arm B per-step concatenate | ≈2× SDPA cost at long context | exploratory only (battery) | same receipt |
| Stores slice 1 (write-behind KV + restart hydration) | S1–S3 pass on a throwaway SurrealDB | COMPONENT-TESTED | RT_STORES_INTEGRATION_DESIGN.md |
| HTTP front | not built | PROPOSED | NEXT_STEPS.md |

## 3.2 Server roadmap

Each milestone has a gate; the next starts only when the previous gate is green.

**S0 — Baseline, honestly measured.** Preregister and re-measure the L=1 Arm B decode baseline
(owner decision D3) with the step profile (ABI v3 §6 step 0): wall time, GPU time from Metal
timestamps, host bytes, per-layer attention share. Gate: AC power, quiet machine, receipt
ADMITTED. Also run the Split-KV throughput preregistration gated (decides its H1).

**S1 — Remove per-step K/V copying in Arm B.** The concatenate in Arm B rebuilds K/V each step
(about 2× SDPA at long context, exploratory). Write new K/V in place into resident buffers and
attend over a view, or promote Arm C paged decode. Gate: tokens and final logits bitwise equal
to S0 on the frozen prompts; decode time reported against S0.
*Status 2026-11-30:* done and default. Paged port of MLX's vector SDPA kernels
(`native/rt/rt_paged_sdpa.cpp`), bitwise equal to the gather path (U-BIT, E-ID); decode step
1.42x faster at 8k and 3.00x at 32k (admitted). Kernel-level efficiency vs resident SDPA (H-S1a)
falsified and open. S1V paged verify opt-in (`RT_MLX_PAGED_VERIFY=1`). See
RT_S1_PAGED_DECODE_DESIGN.md / _PREREGISTRATION.md.

**S2 — Lazy page assignment with recompute preemption** (ABI v3 T6). The scheduler still
reserves worst case (`scheduler.rs`). Gate T6: forced page pressure changes no token, pool never
reserved for `max_new_tokens`.

**S3 — Close the MoE E2E failures.** Owner decisions pending: amendment A1 (calibrated logit
bound, new prompts P9–P16) and scheduler change M1b (boundary snapshot for the final prefill
chunk), then rerun G1a, G2, G5. Gate: all G1–G7 pass.

**S4 — Speculative verify in rt** (owner decision D1). Audit the existing `draft_count` /
`GdnReplay` path first; then preregister L>1 verify with gated-delta state rollback. Gate:
greedy outputs identical to L=1 for every accepted and rejected draft; state after rollback
bitwise equal to never having drafted. Then the drafter A/B: Arm b = incoai DFlash2 (owner to
confirm the checkpoint); Arm a waits on the Meta-Automaton paper design (constraint C1).

**S5 — Kernel track (gated ablations, never default without qualification).**
- Split-KV: decide H1 at S0. Next only if it earns it: kernel efficiency (simdgroups per
  threadgroup, GQA group 8 fills half a 16-row tile, serial D loop), quantize-on-write kernel,
  then R1 (real-tensor parity) and R2 (accuracy vs Arm B, logit drift and greedy agreement).
- `minkowski_4d`: the flag is read by no kernel. Either remove it, or let it become the score
  mode of the Lorentz recall scout (section 4.6). The Minkowski product needs no new matmul:
  negate the time component of stored keys, then Q·Kᵀ = ⟨q, k⟩ in Minkowski form.

**S6 — Server front.** A minimal HTTP front over the scheduler driver (request, stream, cancel,
receipts). Gate: same tokens and receipts through HTTP as through the in-process driver; cancel
frees pages (requires `SchedulerCore::cancel`, RT_UNIFIED_RUNTIME_DESIGN.md order item 1).

**S7 — Durability on the real model** (ABI v3 T7) through the store contract (section 4.1):
blocks and snapshots persisted and adopted after restart serve identical tokens.

**Server definition of done:** S0–S3, S6 and S7 QUALIFIED; S4 and S5 qualified or explicitly
parked with results in the ledger.

# 4. The other pieces: design intent and roadmap

Not built until the server milestones they depend on pass. Each lists its entry condition.

## 4.1 Store contract (first integration seam)

Intent: the server and the harness share one mind. Both already use the same schema
(`transformer_kv_session`, `transformer_kv_page`, `atom`, `atom_address`) over HTTP to `:8000`.

- C1 contract test: the server persists one real K/V block; the harness `native-kv-bridge get`
  reads it back byte-exact by identity; the harness writes an atom; the server's `adopt_block`
  links to it. Disposable `surreal start surrealkv://<tmp>` only, never the live DB.
- Entry: S7 design agreed. Effort: small (both clients exist).
- Why first: it pins the contract that the embedded engine (4.2) must keep.

## 4.2 Embedded local SurrealDB (globalmind.surreal)

State (checked 2026-11-29): **not implemented anywhere.** The harness's `frontier/surreal.py`,
`globalmind-runtime/src/store.rs` and `native-kv-bridge`, and this repo's
`src/rt/store/surreal.rs`, all use HTTP to `127.0.0.1:8000`; no `surrealdb`/`surrealkv` crate is
in any lockfile. Owner chose Option A on 2026-11-19 (embedded SurrealKV in a long-lived native
process, no port; harness `docs/NESTED-KV-LOGN-DESIGN.md`, PROPOSED).

Roadmap: build Option A once as one shared component used by both repos; keep the C1 contract
green across the swap; add the memory-management layer (one pressure signal across PagePool →
host → DiskBlobStore → deposit to `:8000`, leaf-first order, mind atoms always replicated, cache
blocks deposited before local deletion); O(log n) indexed paths per NESTED-KV-LOGN.
Entry: C1 green.

## 4.3 Qdrant + Qdrant Edge

State: Qdrant Edge is implemented in the harness (`frontier/n3.py::Rag`, qdrant_edge_py 0.9.0,
shard `qdrant-edge-research-v1`, `.ple-edge.lock`; server-to-Edge copy in
`scripts/migrate_research_library_to_edge.py`). Not wired to the server.
Roadmap: per-build RAG pre-population from a server snapshot; Edge → server immutable backup;
later the recall-first scout (4.6). Entry: S6.

## 4.4 Telemetry (SQLite authoritative, HyperDX optional)

Roadmap: one shared receipt schema for server steps and harness actions (a harness action links
to engine steps, GPU ms, bytes moved, pages, energy window). HyperDX export only after local
readback works. Entry: S0 (the profile defines the fields).

## 4.5 Active inference / FEP

State: fail-closed Q32.31 lexicographic selector is implemented (`active_inference.rs`); FEP
optimizer is research. Roadmap (RT_UNIFIED_RUNTIME_DESIGN.md): gate hardening (raw Q32.31
constants, sealed `VerifiedOutcome`, prediction error out of the gate), typed `ProposerEnvelope`;
then preregistered F0 (cost-only) vs F1 (policy) arms over server resources. Entry: S2 and S6.

## 4.6 Hyperbolic recall (core-lm persistence, Lorentz scout)

Intent (owner): core-lm persisted rather than recomputed; truly hyperbolic geometry on H3×T2.
Constraints: a pretrained model's attention cannot become hyperbolic without retraining, so
geometry selects *what* to recall or attend; exact attention then runs on the selection.
Persistence pays through exact prefix and state reuse across requests and restarts, and graph
build (≈0.8 ms of a ≈16 ms step), not per-token evaluation.
Roadmap: design doc, then a preregistered A/B (exact Arm B vs scout + exact attention: logit
drift, greedy agreement, all costs counted). Entry: S7 and 4.2.

## 4.7 Harness pairing

Roadmap: C1 → harness as a client of the server front (S6) → long-horizon runs with the shared
mind. Owner: the server is not built into the harness yet. Entry: S6 and C1.

## 4.8 Dissipation optimization

Measurement first: package and GPU power from `powermetrics` (needs sudo and AC power) over the
same window as each receipt; joules per accepted token and per task. Never inferred from tokens.
Objective terms with units feed the FEP F1 arm (4.5). Entry: S0 receipt fields + 4.4.

# 5. Cross-cutting rules

Model-agnostic discovery (no hardcoded seat); design spec before code; preregistration before
live runs, amendments dated with new arm IDs; failure ledger kept; red suite blocks downstream;
commit progress without waiting (on a branch when on `main`, not pushed unless asked); the
Meta-Automaton design is written on paper in the preprint vault before any build.

# 6. Open owner decisions

1. MoE E2E amendment A1 and scheduler change M1b (S3).
2. Arm b drafter checkpoint confirmation (S4).
3. `minkowski_4d`: remove, or make it the scout score mode (S5).
4. S1 approach: in-place K/V with SDPA over a view, or Arm C paged decode as default.

# 7. Changelog

0.1.0 — 2026-11-29 — First draft; server-first roadmap S0–S7 and per-piece roadmaps.
0.1.1 — 2026-11-29 — Added §0.1 locations (server, harness, vault) per owner.
