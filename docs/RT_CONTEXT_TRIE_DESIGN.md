---
title: "Recurrent context relational typed graph trie (RCT) for K/V placement"
document_type: "architecture"
version: "0.2.1"
date: "2026-11-25T00:00:00Z"
implementation_date: null
author: "Claude for Stewart Barteau"
reviewers: []
status: "COMPONENT-TESTED; placement A/B result WITHDRAWN (owner denied for cause); method under audit"
related_files:
  - {path: "src/rt/pages.rs", lines: null, role: "primary"}
  - {path: "src/rt/scheduler.rs", lines: null, role: "primary"}
  - {path: "src/rt/policy.rs", lines: null, role: "primary"}
  - {path: "src/rt/store/kv_tier.rs", lines: null, role: "primary"}
related_issues: []
related_documents: ["RT_STORES_INTEGRATION_DESIGN.md", "RT_SCHEDULER_DESIGN.md", "RT_CONTEXT_TRIE_PLACEMENT_PREREGISTRATION.md"]
tags: ["kv-cache", "trie", "hyperbolic", "typed-ir", "placement-policy"]
---

# Context

Owner request (2026-11-25): structure how K/V is placed as a typed, AST-like graph, specifically a *recurrent context relational typed graph trie*. Stores slice 1 already keeps an exact prefix trie (page chain hashes) and gives every cached block an `atom_address` on H3×T2, but the address direction is a hash and the trie is untyped. This document defines the structure. The placement A/B that tests it is preregistered separately ([RT_CONTEXT_TRIE_PLACEMENT_PREREGISTRATION.md](RT_CONTEXT_TRIE_PLACEMENT_PREREGISTRATION.md)).

# The invariant that fixes the shape

With causal attention, K/V at position i is a function of every token before i (through all layers) and of i's position; recurrent layers carry a state that is a function of the same prefix. So stored bytes are exact **only under the exact path that produced them**. Therefore:

- Byte reuse is authorized by **one** structure: a path in a trie from the root.
- Nothing else (types, edges, geometry, similarity) may authorize reuse. Such mechanisms exist (modular / position-independent caching) but change outputs; they belong to a separate, approximate arm with quality gates, not this design.

# Four layers

| Layer | Structure | Authorizes byte reuse? | Used for |
|---|---|---|---|
| L0 recurrence | prefix trie of pages; node state S_v = F(S_parent, tokens_v) | **yes** (only this) | exact reuse, restart |
| L1 typed nodes | typed spans over L0 (each a contiguous token range on one path) | no | boundaries, snapshot points, priors, identity |
| L2 relations | typed edges between nodes, may cycle | no | recall, scout, placement features |
| L3 geometry | immutable `atom_address` per typed node in H3×T2 | no | placement / eviction policy |

## L0: the recurrence (exists)

Unchanged from slice 1: page chain hash `h_k = SHA256(h_{k-1} ‖ "rt-block-v1" ‖ salt ‖ tokens_k)`, pages hold attention K/V, block-aligned snapshots hold recurrent state. The trie is the memoized fold of the model's recurrence over the token stream; growing a conversation appends a path; nothing is ever re-parented.

## L1: typed nodes

A **node** is a maximal typed span `[start, end)` on one path, produced at the model boundary by the semantic lexical transducer (never inside the engine).

- **Kinds (closed set, v1):** `system`, `tool_schema`, `document`, `user_turn`, `assistant_turn`, `tool_call`, `tool_result`, `code`, `media_ref`, `span` (untyped fallback). `code` may carry an AST path as metadata (`module/class/fn`); the kind set is closed so the A/B cannot grow arms silently.
- **Identity:** `n_v = SHA256(n_parent ‖ "rt-node-v1" ‖ kind ‖ salt ‖ tokens[start..end])`. It is still a chain, so it is exact; the same text under a different kind or parent is a different node.
- **Pages and nodes:** pages stay fixed-size (engine contract). A node covers the pages whose tokens it contains; a page straddling a node boundary belongs to the node containing its *last* token (the state at the page end is that node's). No padding is inserted to align nodes; padding changes tokens and therefore outputs. Templates that already align spans to pages get exact node-boundary snapshots for free.
- **Recurrent snapshots:** in align mode the scheduler prefers snapshot points at the first page boundary at or after each node end (in addition to the existing block boundaries), so a hit can resume at a node boundary.
- **Model agnostic:** kinds come from the checkpoint's own chat template (discovered from `tokenizer_config.json`), or from the caller; raw-text requests become one `span` node. The engine sees only page boundaries; types live in Rust and the stores.

## L2: relations

Typed edges between nodes, stored as hypermind `atom_edge` rows (kinds already in the schema: `part_of`, `next`, `references`, `derived_from`, `supports`, `contradicts`, `semantic`, `causal`, `temporal`). Examples: a `tool_result` `derived_from` its `tool_call`; a `document` `references` another; the same document text appearing under two different prefixes is two L1 nodes linked by `semantic` (same content digest), and that edge says "recall this", never "reuse these bytes". Cycles are allowed. L2 is not used by the first A/B (keeps it clean); it is the input of the later recall-first scout.

## L3: geometry (hyperbolic placement of the trie)

Trees embed in hyperbolic space with low distortion, which is the reason to use H3 at all. Each typed node v gets an immutable address (0006), computed online when the node is created, from its parent's address only:

- **Radius (bounded):** `r(v) = R · (1 − exp(−d(v)/λ))`, d = node depth (root = 0), R = 10, λ = 8. Strictly increasing in depth in exact arithmetic; in f64 the Lorentz time component cosh r stays strictly increasing only through depth 271 (measured, `STRICT_DEPTH_LIMIT`), and deeper nodes share the rim radius, so beyond 271 typed levels ancestor order rests on cone containment alone. The radius is bounded, so Lorentz coordinates stay ≤ cosh(10) ≈ 1.1e4, −⟨x,y⟩ ≤ cosh²10 + sinh²10 ≈ 2.4e8, and its f64 absolute error stays ≲ 1e-7 (4-ulp allowance). Since −⟨x,y⟩ ≈ 1 + d²/2 for small d, distances below ~5e-4 are not resolved. The construction does produce separations below that: past the θ_min floor, siblings at equal depth get ψ = 0 and **identical** addresses, and just above the floor ψ can be arbitrarily small (small h₁). H1 then falls back to its tie-break (H0 order), and S-G4 reports how often this happens per depth band; it is a stated limitation, not a bug hidden by the bound. (Unbounded radius growth, e.g. Sarkar-style constant steps per level, would overflow or lose all precision within a few hundred levels.) Depth is counted in *typed nodes*, not pages (a 128K-token context is hundreds of nodes, not 8K pages).
- **Direction (cones):** each node owns a cone on S² (axis u_v, half-angle θ_v). Root: θ = π. Depth-1 nodes: axis uniform on S² from the node hash, θ = π/4. Deeper: θ_child = max(κ·θ_parent, θ_min) with κ = 0.7, θ_min = 1e-6, and the child axis is the parent axis rotated by ψ = (θ_parent − θ_child)·√h₁ toward azimuth 2π·h₂ (h₁, h₂ from the node hash). By the spherical triangle inequality, every child cone lies inside its parent cone, so **every subtree is a nested region of H3** (subtree containment).
- **Lorentz point:** `x_v = (cosh r, sinh r · u_v)`, checked on the hyperboloid before writing (slice-1 check).
- **T2:** φ₁ = 2π·(kind_index + 0.5)/|kinds| (kind as a phase), φ₂ = 2π·h₃. Not used by the first A/B except via the kind.
- **Versioning:** `geometry_version = "rt-ctx-trie-cones-v1"`. Slice 1's per-block `rt-kv-depth-prior-v1` addresses stay as they are; nodes get their own atoms; blocks point to their node.

Honest limits: κ-shrinking cones hit θ_min after about 39 levels; beyond that, siblings share a direction and are ordered only by radius. Distortion against tree distance is therefore *measured* (prereg gate S-G4), not claimed as a theorem. Published low-distortion constructions (Sarkar-style, and the precision/distortion tradeoff work) are background only; they must be archived and verified in the Edge vault before anything relies on them.

# Policy use (what the A/B tests)

Eviction stays among refcount-0 pages, with one new shared rule for **all** arms: **leaf-first**. Evicting a cached page whose child pages are cached orphans the children (lookup stops at the first miss), so only cached leaves of the L0 trie are candidates. Today's LRU does not enforce this: a parent is usually touched before its children, so LRU tends to evict parents first. The fix is applied to every arm, including the control, so the A/B measures placement and not this bug.

Arms (formulas frozen in the preregistration):
- **H0** LRU over leaves.
- **H0t** type priority over leaves (scratch kinds first: `tool_result`, `assistant_turn`, …; `system`, `tool_schema` last), then LRU. Types without geometry.
- **H1** hyperbolic: evict the leaf whose node is farthest (Lorentz distance arcosh(−⟨x,y⟩)) from the **active frontier**, the nodes currently at the tails of running or waiting requests; with no active request, farthest from the origin. Geometry, with types entering only through the tree shape.

A geometry claim needs H1 to beat both H0 and H0t (otherwise the types alone, or nothing, explain the gain).

# Storage (additive migration `rt_0002_context_trie`, not yet written)

- `rt_ctx_node`: workspace, node_hash, parent (option<record<rt_ctx_node>>), kind, depth, token_start, token_end, salt digest, atom, address; unique (workspace, model_digest, node_hash). READONLY identity.
- `rt_kv_block.node`: option<record<rt_ctx_node>> (the node owning the block's last token). Added with `DEFINE FIELD IF NOT EXISTS`, so slice-1 rows stay valid.
- Node atoms: `content_kind` from kind (`code` → 'code', else 'text'/'mixed'), `domain = 'rt.ctx.<kind>'`; `part_of` edges node → parent; `next` edges along the path.
- Restore rebuilds L1 from `rt_ctx_node` rows (identity recomputed from tokens, as for blocks); L3 addresses are read, never recomputed.

# Interfaces (Rust, sans-IO)

- `pages.rs`: `NodeId`, `NodeKind`, `ContextTrie { insert_node(parent, kind, start, end, tokens, salt) -> NodeId, node_of_page, leaves(), path(node) }`.
- `scheduler.rs`: `Request.spans: Vec<(NodeKind, Range<u32>)>` (empty means one `span` node); `PageMeta` gains `node`, `kind`, `is_leaf`; snapshot preference at node ends.
- `policy.rs`: `PagePolicy::choose_victims` receives leaf candidates only, plus the active frontier's addresses; new `TypedLruPolicy` (H0t) and `TrieHyperbolicPolicy` (H1). The existing toy `HyperbolicPolicy` stays for history; it is not an arm.
- `store`: `persist_node`, `IoAction::PersistNode`.

# Gates before any claim

Structural (must all pass before the A/B runs): see S-G1…S-G6 in the preregistration: node identity exactness, kind cannot change bytes, outputs equal cold under every arm, leaf-first conservation, address validity + subtree containment + ancestor radius order, restart rebuilds L1 exactly.

# Changelog

0.2.1 — 2026-11-26 — A/B results (see the preregistration's Results): H1 and H0t recompute more than leaf-LRU on 30/30 test seeds at every budget; HP1, HP2 and HP4 falsified; HP3 holds; leaf-first kept. The typed trie stays as structure (identity, restart, L2 relations for the recall scout); it is not a placement policy.
0.2.0 — 2026-11-25 — Implemented: typed trie + cone geometry (`ctx_trie.rs`), `submit_typed`, page→node ownership, leaf-first eviction (default on), active frontier, `TypedLruPolicy` (H0t), `TrieHyperbolicPolicy` (H1), restart export/import, generator and harness (`ctx_ab.rs`), runner (`examples/rt_ctx_trie_ab.rs`). Not yet: `rt_0002_context_trie` Surreal migration (nodes are not persisted; restored blocks are untyped), transducer from chat templates. Gate status: `evidence/ctx-trie-ab/DEV-GATES.json`.
0.1.1 — 2026-11-25 — Corrected two numeric claims after measuring them in code: precision bounds (siblings can share an address) and strict radial order (holds through depth 271 in f64).
0.1.0 — 2026-11-25 — Design written on owner request; nothing implemented.
