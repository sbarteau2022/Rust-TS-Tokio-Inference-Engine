# RT Exact Integer Geometry — Design and Preregistration (v1.0.0)

**Status:** PROPOSED. **Date:** 2026-12-07. **Module:** `src/rt/free_address.rs`.
**Geometry version:** `rt-free-sl2z-v1`.
This document is frozen when first committed. Changes are made by dated amendment only;
hypotheses, gates and falsifiers below are fixed before the module's tests are run.

## 1. Problem

Three defects in the current hyperbolic addressing. The numbers are scratch pre-checks run
outside the repository; they are **not evidence**. Anything this design relies on is
re-established by the Rust tests in §4.

1. **Saturating radius.** `src/rt/ctx_trie.rs` assigns `r(d) = 10 (1 − e^{−d/8})`, which
   approaches 10. The Q32.31 radius stops increasing at depth 40 and f64 `cosh r` at depth
   157 (both documented by the existing `floor_behaviour_is_as_documented` test). Deep
   nodes share one sphere and are separated only by a cone angle that shrinks by 0.7 per
   level. Cause: the address stores `(cosh r, sinh r)` in Q32.31, which overflows near
   `r ≈ 22.18`, so the law was capped. Hyperbolic tree embeddings want radius *linear* in
   depth.
2. **Cancellation in distance.** The law of cosines
   `cosh d = cosh u₁ cosh u₂ − sinh u₁ sinh u₂ cos α` subtracts two numbers of size
   `≈ e^{u₁+u₂}`. Pre-check: two points at `u = 40`, `α = 1e-9` are `d = 37.17` apart, and
   the formula returns `d = 0` — a false collision.
3. **Float accumulation.** `native/rt/rt_position.cpp` (`TppeTable::at`) builds position `p`
   from `p` accumulated f64 additions: not exactly reversible and not bit-identical across
   hosts. **Out of scope here** (see §5).

This module addresses (1) and (2) for trie addressing.

## 2. Representation

### 2.1 Group

Sanov (1947): `A = [[1,2],[0,1]]` and `B = [[1,0],[2,1]]` generate a **free** subgroup of
SL(2, ℤ). Letters: `a, a⁻¹, b, b⁻¹`.

### 2.2 Address = reduced word

An address is a reduced word (no letter adjacent to its inverse). Freeness ⇒ distinct
reduced words are distinct matrices ⇒ addresses cannot alias. The word is stored; the
integer matrix is derived on demand, so nothing stored grows with depth.

### 2.3 Child-index code

Children of a node are indexed `j = 0, 1, 2, …`. After a letter `p` (or at the root) the
allowed next letters are the four letters minus `p⁻¹`, in the fixed order
`a, a⁻¹, b, b⁻¹`; the first three are assigned the roles **digit 0, digit 1, terminator**.
Child `j` is encoded as the binary digits of `j + 1` with the leading 1 dropped, followed by
the terminator:

| j | code |
|---|---|
| 0 | `T` |
| 1 | `0 T` |
| 2 | `1 T` |
| 3 | `0 0 T` |

Each letter's role is read relative to the letter before it. The code is self-delimiting
(prefix-free), so a concatenation of codes decodes uniquely: any fan-out is supported,
adding children never changes an existing address, and every emitted word is reduced by
construction. Child `j` costs `⌊log₂(j+1)⌋ + 1` letters.

### 2.4 Arithmetic

`Mat2` holds `i128` entries. Every product is checked; overflow returns
`AddrError::Overflow` and never wraps (matching the existing `reject_not_clamp` contract).
The inverse is exactly `[[d, −b], [−c, a]]` because `det = 1`.

### 2.5 Distance key

For `g` acting on the upper half-plane, `‖g⁻¹h‖²_F = 2 cosh d(g·i, h·i)`. This integer is
an **exact, monotone ranking key**; decisions never use floating point. The longest common
prefix cancels exactly in a free group (`g = p·s, h = p·t ⇒ g⁻¹h = s⁻¹t`), so the key's size
depends on the **tree distance** between two addresses, not their depth.

### 2.6 Boundary

Pure Rust. No floating point in any decision path, no JSON, no Python. `ts-rs` is not added.
Angles elsewhere follow `src/cordic.rs`'s binary-angle convention (`2^31 = π`).

## 3. Budget

Pre-check worst case: about 1.25 bits of entry growth per letter. `i128` matrix entries
overflow around 100 letters; the `u128` key needs entries below `2^64`, about 50 letters of
**tree distance** between the two compared addresses. Exceeding either returns `Err`.

## 4. Preregistration — hypotheses, gates, falsifiers

Gate command: `cargo test free_address` (default features), and the full default-feature
`cargo test` suite green. Each hypothesis is one test.

| id | hypothesis | gate | falsifier |
|---|---|---|---|
| H1 | Injectivity | All reduced words of length ≤ 10 (118,097 including the root) give distinct matrices | Any two words share a matrix |
| H2 | Exactness | `det = 1` and `M·M⁻¹ = I` exactly, for every word in H1 | Any violation |
| H3 | Distance identity | `key·n₁·n₂ = 2·n₁·n₂ + (p₁n₂ − p₂n₁)² + (n₂ − n₁)²` in integers, where `n = c² + d²`, `p = ac + bd` (so `g·i = (p + i)/n`), over > 30,000 pairs of words of length ≤ 5 | Any mismatch |
| H4 | Ranking | Ordering all words of length ≤ 6 by key against a fixed query never inverts the independent half-plane order (`X₁·n₂ ≤ X₂·n₁`) | Any inversion |
| H5 | Prefix cancellation | `key(p·s, p·t) = key(s, t) =` the key from full matrix products | Any mismatch |
| H6 | Codec | `decode(encode(path)) = path` for all paths of depth ≤ 3 with indices 0..11 plus wide indices up to `u64::MAX − 1`; distinct paths give distinct matrices; a word cut mid-code returns `Truncated` | Any failure |
| H7 | Linear displacement | Max key at length 1 is 6; for length L+1 vs L (L ≥ 1) the max key grows by ≥ 4× (theory: ratio → 3 + 2√2 ≈ 5.83, i.e. +1.763 in `d` per letter) | Ratio < 4 at any L ≤ 9 |
| H8 | Fail closed | A 400-letter word returns `Overflow` from `to_matrix` and from `distance_key`; never a wrapped value or a panic | `Ok` or panic |

Passing all eight is **COMPONENT-TESTED**. It is not LIVE-MEASURED: the module is not wired to
`ctx_trie`, and no performance claim is made.

## 5. Out of scope for v1

- **Wiring into `ctx_trie`.** Requires a new `GEOMETRY_VERSION` there (currently
  `rt-ctx-trie-cones-v1`), a dated amendment to
  `docs/RT_CONTEXT_TRIE_PLACEMENT_PREREGISTRATION.md`, and the owner's sign-off. The schema
  already versions `atom_address` per geometry version.
- **H³.** This is H² / SL(2, ℤ). H³ needs SL(2, ℤ[i]) (the Picard group, Gaussian integers).
- **TPPE phases** (defect 3): binary angles in `rt_position` are a separate change.
- **Persistence** of word addresses, and **performance**.

## Amendment A1 (2026-12-07) — Codex review of PR #5

Source: Codex review of PR #5, two P2 findings. The v1.0.0 text above is unchanged; this
amendment supersedes it where they differ.

### A1.1 Finding 1 — `inverse()` trusted an invariant it did not enforce

`Mat2::new` and its fields were public, so a caller could build a matrix with `det ≠ 1`, and
`inverse()` returned the adjugate as if it were the inverse (`Mat2::new(2,0,0,1).inverse()`
multiplied back to `2I`). Latent — every matrix built from the generators has `det = 1` — but
real. **Fix:** fields and constructor are private, so a `Mat2` can only come from the
generators and checked products; `inverse()` also returns `NotUnimodular` unless `det = 1`.
Read access is via `entries()`.

### A1.2 Finding 2 — the headline claim was false for the codec's own paths, and H7 could not see it

v1.0.0 claimed displacement grows linearly with depth. That held for the *maximum* over all
reduced words, which is what H7 measured, but not for the words the child codec emits. The
first-child chain `[0; n]` encodes to `Bⁿ`, and `B` is parabolic: `d(Bⁿ) = 2·asinh(n)`,
logarithmic. The cause is geometric: Sanov's group is Γ(2), whose quotient is a
thrice-punctured sphere, and its cusps (conjugates of powers of `a`, `b` and `ab⁻¹`) move
points only logarithmically. Pre-check: 480 of 13,120 reduced words of length ≤ 8 are
parabolic, and over all 21,844 codec paths of depth ≤ 7 (child indices 0–3) the worst-case
displacement per tree level falls from 1.763 to 0.755.

**H7 was a preregistration error:** it measured the wrong population for the claim it was
meant to support. It is kept as a regression check, not as evidence of linearity.

### A1.3 Generators changed

`X = AB = [[5,2],[2,1]]`, `Y = BA = [[1,2],[2,5]]`.

- **Free of rank 2, freely generated by X, Y.** A 2-generated non-cyclic subgroup of a free
  group is free of rank 2, and a generating set whose size equals the rank of a free group of
  finite rank is a basis (free groups of finite rank are Hopfian). Injectivity (H1) is
  preserved.
- **No parabolic elements.** Abelianising `⟨a, b⟩` sends `ab` and `ba` to `(1, 1)`, so
  `⟨X, Y⟩` maps into the diagonal `{(n, n)}`. Every parabolic element of Γ(2) is conjugate to
  a nonzero power of `a`, `b` or `ab⁻¹`, with images `(k, 0)`, `(0, k)`, `(k, −k)`, none on the
  diagonal.
- **Linear displacement for every word.** A finitely generated Fuchsian group without
  parabolics is convex cocompact, so its orbit map is a quasi-isometric embedding.
- Pre-check (scratch Rust): 0 parabolic among 13,120 short words; every codec path of depth
  ≤ 7 (indices 0–3) displaces at least 3.525 per tree level; the first-child chain is `Yⁿ`
  with `d = n · 2·acosh 3` exactly.
- `GEOMETRY_VERSION` becomes `rt-free-lox-v1`. No `rt-free-sl2z-v1` address was ever
  persisted (PR #5 unmerged).

### A1.4 Cost

Entry growth rises from about 1.25 to about 2.54 bits per letter (the largest singular value
of `X` is `3 + 2√2`). `i128` entries overflow near 50 letters (was about 100); the `u128` key
covers about 25 letters of tree distance (was about 50). Beyond that: `Err`, by design.

### A1.5 Gates added and changed

| id | change |
|---|---|
| H9 (new) | The first-child chain `[0; n]` is `Yⁿ`, and its keys satisfy `K_{n+1} = 34·Kₙ − K_{n−1}` with `K₀ = 2`, `K₁ = 34`, for n ≤ 15. That recurrence holds exactly iff `Kₙ = 2 cosh(nℓ)`, i.e. displacement is exactly linear. Every codec path of depth ≤ 7 with indices 0–3 (21,844 paths) has a key ≥ the chain's key at the same depth. Falsifier: any failure. |
| H10 (new) | Every nontrivial reduced word of length ≤ 8 has `|trace| > 2` (no parabolic or elliptic element). Falsifier: any exception. |
| F1 (new) | `inverse()` refuses non-unimodular matrices. |
| H4 | Words of length ≤ 5 against a length-3 query (was ≤ 6 against length 5): the faster entry growth overflows the test's independent `i128` comparison beyond that. |
| H6 | The `u64::MAX − 1` path (64 letters) must round-trip as a word and return `Overflow` as a matrix (fail closed), instead of joining the injectivity check. |
| H7 | Kept as a regression check; its length-1 maximum is 34 (was 6). Not evidence of linearity (A1.2). |

**Disclosure.** The first draft of H9 asserted that each level multiplies the chain's key by
at least 33. That is false at n = 1 — the ratio is 34/2 = 17, because the key is `2 cosh d`,
not `e^d` — and the test failed. Before this amendment was committed it was replaced by the
exact recurrence above, which is strictly stronger.

### A1.6 Results

Standalone `rustc --test` (rustc 1.97.0, debug build, so any `i128` overflow inside a test
panics): **11/11 passed**. Mutation checks: restoring Sanov's cusped generators fails H9, H10,
H7 and H6 (H10 names `Word([X])`, trace 2); disabling the determinant check fails F1. The
tested file was hash-identical afterwards.

**Pending:** in-crate `cargo test free_address` and the full default-feature suite. The test
laptop was not linked when this amendment was written. PR #5 must not merge until that run is
green.

Label: COMPONENT-TESTED (standalone).
