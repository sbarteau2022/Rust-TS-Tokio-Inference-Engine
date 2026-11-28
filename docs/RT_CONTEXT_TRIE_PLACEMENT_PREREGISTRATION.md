---
title: "Preregistration: typed context trie placement — H0 LRU vs H0t typed vs H1 hyperbolic"
document_type: "preregistration"
version: "1.0.0"
date: "2026-11-25T00:00:00Z"
author: "Claude for Stewart Barteau"
status: "FROZEN 2026-11-25 (owner approval). Changes only by dated amendments with new arm IDs."
related_documents: ["RT_CONTEXT_TRIE_DESIGN.md", "RT_STORES_INTEGRATION_DESIGN.md", "RT_SCHEDULER_DESIGN.md"]
tags: ["preregistration", "kv-cache", "placement", "hyperbolic", "a-b"]
---

# Question

At equal page budgets, does placing cached K/V by hyperbolic distance over a typed context trie (H1) recompute fewer prefill tokens than leaf-LRU (H0) and typed-priority leaf-LRU (H0t), with outputs unchanged?

# Scope and evidence level

Placement only, **exact arm**: no arm may change any output token. The measured quantity is token counts from the deterministic scheduler, so the main result is exact and machine-independent (COMPONENT-TESTED → LIVE-MEASURED for the overhead timings only). No model-quality, latency-under-load, energy or throughput claim follows from this study.

# Arms (frozen)

All arms: refcount-0 **leaf-first** eviction (a page whose child page is cached is never a candidate), identical admission, scheduling, page budget, page_tokens = 16, prefix cache on, align mode on.

- **H0 — LRU leaves.** Candidate order: last access ascending, then page (index, generation).
- **H0t — typed LRU leaves.** Kind rank first (evicted first → last): `tool_result` 0, `assistant_turn` 1, `tool_call` 2, `span` 3, `user_turn` 4, `code` 5, `document` 6, `media_ref` 6, `tool_schema` 7, `system` 8; then H0 order. The ranks are fixed here and are not tuned.
- **H1 — hyperbolic.** Score(leaf) = min over the active frontier F of d_H(x_node(leaf), x_f), with d_H = arcosh(max(1, −⟨x, y⟩_L)) and x from the design's `rt-ctx-trie-cones-v1` addresses (R = 10, λ = 8, κ = 0.7, θ_min = 1e-6, depth-1 θ = π/4). F = nodes at the tails of all running and waiting requests; if F is empty, the score is r(node). Evict the largest score first; ties by H0 order. No weights and no tuning.

# Workload (synthetic, seeded, no private data)

Generator `rt_trace_v1` (its source sha256 is recorded in the run receipt under `evidence/` before the first test seed runs):
- Pools: 8 system prompts (400–1200 tokens), 24 tool schemas (150–600), 200 documents (300–3000), Zipf popularity α = 1.1 over documents and over systems.
- A conversation = system + 0–4 tool schemas + 0–3 documents + 2–12 turns; turns are user (20–300), assistant (50–600), with tool_call (30–120) / tool_result (100–1500) pairs at p = 0.3 per assistant turn. Turn n+1 extends turn n's full prefix (multi-turn reuse).
- Arrivals: 400 conversations, each turn a request, Poisson interleaving across conversations, seeded; at most 8 requests are live (running + waiting) at once, in arrival order. Each request generates 1 token; the next turn's prompt carries the synthetic assistant text, so traces are fixed before the run. Tokens are seeded ids in [1, vocab); kinds are the generator's labels (no transducer is under test).
- Model: the reference executor's attention-only and hybrid toy models (exactness checks); the token counts do not depend on executor numerics.
- Budgets: page pool = 25 %, 50 %, 75 % of the trace's distinct cacheable pages (three pressure levels P25, P50, P75).

Seeds: **dev 1–5** (allowed for debugging the harness only; no arm parameter may change after viewing them), **test 101–130** (30 seeds, run once, after freezing).

# Metrics

- **Primary:** recomputed prefill tokens R(arm, seed, level) = prefill tokens computed − tokens served from cache, summed over the trace (lower is better).
- **Secondary:** prefix hit tokens; evictions; orphaned cached pages (must be 0 for every arm); policy decision time per eviction (ns, p50/p99, Mac M-series, release build; LIVE-MEASURED); restore count after a mid-trace restart (one restart at the trace midpoint, all arms).

# Hypotheses and falsifiers

- **HP1 (geometry helps):** at ≥ 2 of the 3 levels, mean over test seeds of (R_H0t − R_H1)/R_H0t ≥ 5 % **and** a paired one-sided sign test of R_H1 < R_H0t has p < 0.01; and the same against H0. *Falsified* if either comparison fails at 2 or more levels. Then no geometric placement claim is made.
- **HP2 (types help without geometry):** the same test for H0t vs H0. Reported either way; it decides whether H1's gain over H0 could be types alone.
- **HP3 (leaf-first fixes orphaning):** under the same seeds, the pre-registration LRU (current code, no leaf rule) leaves > 0 orphaned cached pages at P25 on ≥ 25 of 30 seeds, and every arm here leaves 0. Falsified if pre-rule LRU orphans nothing (then leaf-first is merely a safety rule).
- **HP4 (overhead):** H1 p99 decision time ≤ 50 µs for ≤ 4096 candidates and frontier ≤ 64 nodes. Falsified otherwise. A failure doesn't void HP1, but it blocks shipping H1 as a default.

# Structural gates (all must pass before the test seeds run)

- **S-G1 identity:** node hash recomputed from (parent, kind, salt, tokens) on insert and on restore; any mismatch is refused. A mutation that drops the kind from the hash must be caught.
- **S-G2 kind cannot change bytes:** the same tokens under different kinds produce bitwise-identical K/V and outputs (reference executor).
- **S-G3 exactness:** for every arm, level and dev seed, every completion equals its cold solo run (tokens), with conservation checked every step.
- **S-G4 geometry:** every address passes the hyperboloid check; ancestors have strictly smaller radius; every node's axis lies within each ancestor's cone (subtree containment), checked for all node pairs on dev traces. Spearman ρ between d_H and tree distance on 10⁴ sampled pairs per dev trace ≥ 0.8 (sanity, not a claim); ρ and the fraction of distinct-node pairs with d_H < 5e-4 (unresolved, including identical addresses past θ_min) are reported per depth band.
- **S-G5 leaf-first:** orphaned cached pages = 0 for every arm, every step.
- **S-G6 restart:** after the midpoint restart, rebuilt L0 and L1 equal the pre-restart structure (same node hashes, kinds, parents, addresses), and outputs still equal cold.
- **Mutation check:** each policy's victim order reversed, the leaf rule removed, and the frontier replaced by the origin. Every mutation must change R or fail S-G5, or the harness can't see placement.

# Analysis plan

Per level: per-seed R for each arm, paired differences, mean and 95 % bootstrap CI (10⁴ resamples, seed 7), sign-test p-values, Holm correction across the 3 levels × 2 comparisons of HP1. All runs are kept in the failure ledger, including failed or partial ones; only complete runs that pass the gates enter the comparison. Raw per-seed tables and the generator hash are committed with the report.

# Production gate (owner condition, 2026-11-25)

Passing HP1 does **not** make any arm a default. Before H1 (or H0t) is enabled in production, it must pass a separately preregistered benchmark:
- **B-micro:** policy decision time (HP4), trie insert/lookup, and address computation, all release builds, p50/p99.
- **B-system:** end-to-end step time and restore time per arm on the engine with persistence on, measured against H0 on the same machine.
- **B-model:** time to first token, decode tokens/s, peak memory and hit rate on a real checkpoint through the production executor, against both H0 and the vllm-metal baseline (B0/B1 arms).

B-model is blocked until the MLX executor exists; the reference executor's timings are not representative of a model. Until all three pass, H0 (leaf-LRU) stays the default.

# Stop and limits

Stop after the 30 test seeds; no additional seeds, no parameter sweep. Synthetic traces are not real usage. A positive HP1 supports the claim "on rt_trace_v1", not in general. Real traces need their own amendment.

# Changelog

1.0.0 — 2026-11-25 — Frozen on owner approval, with the owner's production-benchmark gate added before the freeze, and two clarifications made before any run (generator hash goes in the run receipt instead of a commit; 8 live requests at a time, 1 generated token per request).
1.0.0-draft — 2026-11-25 — Drafted from RT_CONTEXT_TRIE_DESIGN.md 0.1.0.

# Amendment A1 — 2026-11-26 (owner-approved, before any test seed ran)

**What changes:** S-G3 (and the output part of S-G6) are satisfied by the reference-engine exactness runs on dev seeds 1–5 × 3 levels × 3 arms at `scale_down = 16` (every length range of `rt_trace_v1` divided by 16). Those 45 runs passed with 0 mismatches over 128,268 requests (`evidence/ctx-trie-ab/exact-s16-*.jsonl`). One full-scale spot check (dev seed 1, P25, arm H1) runs in the background. Its result is reported when it finishes, and a failure voids this amendment's acceptance of S-G3.

**Why:** full-scale engine exactness is estimated at 8–10 hours on the development machine. Prompt length changes pool sizes and chain depth, not the eviction, leaf-rule, adoption or restart code paths that S-G3 guards.

**What does not change:** arms, workload (the primary metric uses the full frozen scale), seeds, metrics, hypotheses, thresholds, analysis plan and the production gate. No arm IDs change.

**Recorded before the test run:** dev-gate receipt `evidence/ctx-trie-ab/DEV-GATES.json`; test seeds 101–130 not yet run.

# Results — 2026-11-26 (test seeds 101–130, run once)

> **WITHDRAWN — denied for cause by the owner (2026-11-26).** The method was not audited or certified before the test seeds ran. The H1 arm encoded neither reuse value nor relations, so it did not test the owner's idea. The numbers below are kept as a failure-ledger record only. They support no claim about typed or hyperbolic placement. See the Owner denial section and `docs/RT_CONTEXT_TRIE_AUDIT.md`.

Complete: 300/300 runs, 0 failures (`evidence/ctx-trie-ab/test-runs.jsonl`, sha256 in `test-runs.sha256`). Analysis by the script hash-pinned before the results were read (`scripts/rt_ctx_trie_ab_analysis.py`, `analysis-script.sha256`) → `test-analysis.json`. Gates on the test runs: S-G5 True, S-G6 True. Positive "mean reduction" means the arm recomputed fewer prefill tokens than its base.

| Comparison | Level | Mean reduction | 95 % CI | Wins | p (Holm) | Success |
|---|---|---|---|---|---|---|
| H1 vs H0t | P25 | -0.79% | [-0.92, -0.67] | 0/30 | 1 | no |
| H1 vs H0t | P50 | -3.03% | [-3.18, -2.88] | 0/30 | 1 | no |
| H1 vs H0t | P75 | -0.83% | [-0.90, -0.76] | 0/30 | 1 | no |
| H1 vs H0 | P25 | -7.25% | [-7.52, -6.97] | 0/30 | 1 | no |
| H1 vs H0 | P50 | -3.39% | [-3.60, -3.19] | 0/30 | 1 | no |
| H1 vs H0 | P75 | -0.87% | [-0.94, -0.80] | 0/30 | 1 | no |
| H0t vs H0 | P25 | -6.41% | [-6.71, -6.11] | 0/30 | 1 | no |
| H0t vs H0 | P50 | -0.35% | [-0.47, -0.25] | 1/30 | 1 | no |
| H0t vs H0 | P75 | -0.04% | [-0.06, -0.02] | 4/30 | 1 | no |

- **HP1: FALSIFIED.** H1 recomputes more than both H0t and H0 at every level, on every seed (0/30 wins in all six comparisons). No geometric placement claim is made.
- **HP2: FALSIFIED.** Typed priority without geometry is also worse than leaf-LRU (−6.41 % at P25, never better on average).
- **HP3: HOLDS.** The pre-registration LRU orphaned cached pages at P25 on 30/30 seeds (max orphans per seed 82–106); every A/B arm had 0.
- **HP4: FALSIFIED** (measured once before the test run): H1 p99 1.27 ms vs the 50 µs bound (`hp4-overhead.json`).
- **Secondary (not a preregistered test):** leaf-first H0 vs the pre-registration LRU at P25: +4.09 % fewer recomputed tokens, CI [+3.10, +5.11], 28/30 seeds.
- **S-G3 under A1:** passed at 1/16 length on dev seeds; the full-scale spot check (dev seed 1, P25, H1) was still running when these results were recorded. Its result is appended when it finishes.

**Consequences.** H0 (leaf-LRU) stays the default. H1 and H0t are not candidates for production; the production benchmark gate is moot for them. Leaf-first eviction is kept: it was a shared rule of all arms and is supported by HP3 and the secondary result. It is still subject to the owner's bench-before-production rule.

**Post-hoc explanations (hypotheses for a new preregistration only, not findings).**
1. H1's frontier contains only live requests. A finished conversation's tail and the popular shared headers of conversations not currently live are therefore "far" and evicted first, although under Zipf reuse and multi-turn arrivals they are exactly what comes back next.
2. H0t evicts `assistant_turn`/`tool_result` first, but the next turn of the same conversation re-reads them as prefix.

Either would need its own arms, seeds and falsifiers; this study cannot test them.

# Owner denial — 2026-11-26

The owner denied the test-seed result for cause: the method was not adversarially audited or certified before it ran, and the arms did not implement the stated idea. In particular, reuse-weighted placement (highest-reuse near the centre) and a relational context storage policy were never part of any arm. Status: HP1–HP4 results are **withdrawn**. The test seeds 101–130 are spent; any re-test needs a new preregistration with new arm IDs and new test seeds. The frozen generator and seeds stay as recorded. The audit is in `docs/RT_CONTEXT_TRIE_AUDIT.md`.

