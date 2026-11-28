---
title: "Adversarial audit: typed context trie placement A/B (withdrawn)"
document_type: "audit"
version: "1.0.0"
date: "2026-11-26"
author: "Claude for Stewart Barteau"
status: "COMPONENT-TESTED diagnostics on dev seeds 1–5; the test seeds are spent and were not reused"
related_documents: ["RT_CONTEXT_TRIE_PLACEMENT_PREREGISTRATION.md", "RT_CONTEXT_TRIE_DESIGN.md"]
evidence: "evidence/ctx-trie-ab/audit/ (55 files), src/rt/ctx_audit.rs (sha256 c2c420ba…ff21)"
---

# Verdict

The owner's denial for cause is upheld. The measurements were correct for what they measured. The experiment could not answer the question it claimed to answer, and the arms did not implement the owner's idea. The headline numbers below were measured on dev seeds 1–5 at frozen scale.

| Defect | Evidence | Consequence |
|---|---|---|
| **D1 No power.** A clairvoyant leaf-first reference (evict the block needed furthest ahead) beats leaf-LRU by only **0.76 % (P25)** and **0.29 % (P50)**. | `seed*-P*-ORACLE-leaf.json` | HP1 required ≥ 5 %. On this workload *no* placement policy could pass. The test could only ever show "worse". There was no headroom or power analysis before the freeze. |
| **D2 The workload lacked the phenomenon.** **97.6 %** of reusable prefix tokens recur within the *same* conversation and 2.4 % across conversations. Mean fan-out: system 48.0, tool_schema 1.40, document **1.03**, every turn kind 1.00. | `seed*-reuse-profile.json` | The generator places documents after a per-conversation tool subset, so exact-prefix sharing of popular documents is nearly impossible. "Popular shared context" was effectively absent apart from the system prompt. |
| **D3 H1 had no notion of an open session.** The frontier contained only live requests. A conversation between turns (think time Exp(mean 4)) is not live, so its tail is "far" and evicted first. | Same-conversation regret (evicted, then needed by the next turn), P25, H1 vs H0: user_turn **11,831 vs 6,755**, assistant_turn **7,825 vs 1,982**, tool_result **5,037 vs 991** | The whole excess recompute of H1 is continuation tails, the highest-leverage blocks. |
| **D4 Geometry encoded no value.** Radius = depth only; direction = hash (random) inside the parent cone; addresses immutable and never revised. | `ctx_trie.rs::child_geometry` | Contradicts the owner's principle (highest-probability reuse at the centre, lowest at the boundary). Shallow nodes sit near the centre only by accident of depth. |
| **D5 H0t's rank table was my intuition.** It evicts `tool_result` and `assistant_turn` first, which are exactly the next turn's prefix. | H0t same-conversation regret: assistant_turn 6,874 vs H0 1,982; tool_result 4,854 vs 991 | It tested a wrong value model, not "types". |
| **D6 Relations were never built.** No L2 edges are stored or read (`tool_call → tool_result derived_from`, session `next`, document `semantic`). Nodes are not persisted (no `rt_0002`). | design §L2 ("not used by the first A/B") | The "relational" half of the structure was untested. There is no relational storage policy at all. |
| **D7 My post-hoc story was partly wrong.** I said H1 evicts popular shared prefixes. Measured: cross-conversation regret under H1 is *lower* than under H0 (document 88 vs 465, tool_schema 398 vs 941), and system-prompt blocks are **never** evicted by any leaf-first arm (2,609 system evictions occur only without the leaf rule). | `by_kind` in the audit files | Shared headers were protected (by leaf-first). The losses were session tails. |
| **D8 No independent review before the freeze.** The preregistration was written and frozen by the same agent that built the arms. | process | Fixed below (proposal: fresh-context reviewer, owner approval needed). |
| D9 Further assumptions | `max_new_tokens = 1`, synthetic assistant turns, uncalibrated think time, the HP4 bound (50 µs) not derived from step costs | Each affects tail value or the overhead verdict. |

**What was correct (certified by this audit):** the audit hooks are read-only (`audit_hooks_are_read_only`: identical R and eviction counts with and without hooks). Conservation was checked every step. Restart equality and the exactness gates passed. R is the scheduler's own prefill counter. The defect was design and power, not arithmetic.

# How the trie is actually sorted and grouped today

- **Grouping:** exact prefix only. A node is `hash(parent, kind, salt, tokens)`, and siblings are grouped only by sharing a parent. Nothing groups nodes by conversation or session, document identity, tool-call pairing, or popularity.
- **Order:** children have no order. Their direction is a hash inside the parent's cone, and their radius is depth. The geometry therefore says "how deep" plus noise.
- **Eviction view:** leaf-first protects interior nodes (shared headers) structurally. Every remaining choice is among leaves, which are conversation tails, and the value of a tail is decided by whether its session will continue. No arm modelled that.
- **Storage:** nothing beyond pages. Evicted blocks are dropped from the device; slice 1 persists blocks to SurrealDB, but no policy decides spill vs drop or restore priority; typed nodes are not stored.

# Proposed: relational context storage policy (RCSP), PROPOSED — needs its own preregistration

1. **Value model per node (units: expected prefill tokens saved).**
   V(v) = P(reuse of v within horizon H) × C(v)
   - C(v) is the tokens of v plus everything above it that would have to be recomputed. Losing an interior node orphans its subtree, so leaf-first stays.
   - P comes from relations, each estimated online and calibrated on dev traces:
     - **session continuation:** the `next` edge from an open session's tail, decaying with idle time;
     - **fan-out:** distinct sessions that traversed v;
     - **tool loop:** a `tool_result` that is `derived_from` an open `tool_call` belongs to the continuation;
     - **content relation:** a `semantic` edge (same content digest under another prefix). It never reuses bytes; it signals that a layout is popular.
2. **Placement = value.** The radius is a decreasing function of V (high value at the centre), updated by appending `atom_address` revisions (0006 permits this). The cone direction groups sessions (one cone per session root), so a session's subtree is one region. Eviction runs from the rim inward, leaf-first.
3. **Storage tiers.** Device (hot) → SurrealDB tensor tier (warm, slice 1) → drop. Low V spills only if its restore cost per expected reuse beats recompute. A hit on a spilled block restores lazily. Nodes and edges persist via `rt_0002` (`rt_ctx_node`, `atom_edge`).
4. **Layout lever (outside eviction).** With 97.6 % same-session reuse, cross-session gains need shared context *earlier in the prefix*. The transducer can propose a canonical order (system → shared documents → per-session tools), but only where the application permits reordering, because order changes the model input.

# What a valid re-test needs (before any new freeze)

1. A headroom and power analysis first: the clairvoyant reference on the candidate workload must exceed the effect threshold, or the threshold or workload changes.
2. A workload with documented sharing structure: agent tool loops, multi-session shared documents in canonical position, calibrated idle gaps, real decode lengths. Ideally recorded traces.
3. Arms that isolate each claim:
   - H0 leaf-LRU (control);
   - S0 session-aware LRU (open tails protected);
   - R1 RCSP value without geometry;
   - R1H RCSP with value-driven hyperbolic placement.
   A geometry claim needs R1H > R1.
4. Fresh test seeds (101–130 are spent), a fresh-context adversarial review of the preregistration before freezing (a separate reviewer agent, which needs owner approval), and the owner's bench-before-production gate.

# Commands

`cargo run --release --features rt-engine --example rt_ctx_trie_ab -- audit evidence/ctx-trie-ab/audit` (dev seeds 1–5, P25/P50, arms H0, H0t, H1, LRU-no-leaf-rule, ORACLE-leaf); unit checks `cargo test --lib rt::ctx_` (13 passed).
