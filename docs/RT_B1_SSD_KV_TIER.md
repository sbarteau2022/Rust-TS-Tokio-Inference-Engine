# B1: SSD KV tier (persistent fast path)

Version 0.2.0, 2026-11-30 (owner fixes: bf16 storage, size cap + eviction, explicit dtype caps, scheduler E2E). Track B1 of `docs/RT_BATCHING_TRACKS_DESIGN.md`. Feature `rt-stores`.
Evidence labels: **COMPONENT-TESTED** = unit tests in `src/rt/store/ssd.rs`; **LIVE-MEASURED** = the gates on
Qwen3.6Cyber below (frontier-loop campaign "B1 SSD KV tier", `scripts/frontier/b1_gates.sh`).

## What it is
Content-addressed page files on local SSD, keyed by the scheduler's chained block hash
(`SHA-256(parent || "rt-block-v1" || salt || tokens)`):

| file | content | integrity |
|---|---|---|
| `<hash>.rtkv` | K/V of every attention layer for one 16-token block (stored in the pool's native dtype: bf16 = 2 bytes/element; the Rust boundary stays f32 and bf16 -> f32 -> bf16 is exact, a non-bf16-representable value is refused) | SHA-256 page digest + receipt over model, layout, hash, parent, index, tokens, salt |
| `<hash>.rtst` | the block-aligned gated-DeltaNet snapshot, where the scheduler kept one | SHA-256 state digest |

Format is the existing `DiskBlobStore` (FlatBuffers, atomic write + fsync + rename). New pieces:

- `SsdSink` (`PersistSink`): write-behind on its own thread, plugs into the existing `IoAction::PersistBlock/PersistSnapshot`
  path (`driver::spawn_with`). No SurrealDB. Optional SQLite receipt log (`ReceiptLog`).
- `SsdTier::restore_prefix(tokens, salt, visit)`: chain-hash the prompt, read the files in parallel (up to 8 workers, optional
  macOS `F_NOCACHE`), verify identity, FlatBuffers structure, SHA-256 and receipt, and hand each verified block to `visit`, which
  writes it straight into `PagePool` pages (`Engine::write_page`) and the boundary snapshot slot (`write_snapshot`).
  `SsdTier::load_prefix` collects the same blocks for `driver::Persistence::restore`.
- Usable prefix = longest verified run that ends on a block with a verified snapshot (a hybrid model cannot roll recurrent state
  back). A missing, truncated, tampered or mismatching file is a miss: the suffix is recomputed through the normal path.
- Store root: `$RT_KV_SSD_ROOT`, default `<cwd>/db/rt-kv-ssd` (`/db/` is git-ignored). Roots inside iCloud folders
  (`Mobile Documents`, `CloudDocs`) are refused. Workers: all cores, or `$RT_KV_SSD_WORKERS`. The gate harness keeps its stores in
  `<tmp>/rt-b1-gates/<mode>` (or `$RT_B1_STORE`), outside the repository tree, wiped at the start of each gate.

- Size cap: `RT_KV_SSD_MAX_BYTES` (decimal bytes, default 16 GiB) is a hard cap on page + snapshot file bytes, enforced on write
  (space is reserved before the file is written; an in-memory index of the chain-hash tree is rebuilt from block headers at open).
  Eviction is leaf-first over the prefix tree (a block with cached descendants is never evicted; least recently used leaf first,
  recency refreshed by restore and rewrite); a snapshot file is evicted with its boundary block. A child whose parent is not in the
  tier is not written (it could never be restored). An evicted prefix restores as a clean miss (`PrefixReport::first_miss`, no rejection)
  and the suffix is recomputed. `SsdTier::stats()` reports bytes, evictions and refused writes.
- Explicit dtype: `rt_engine_caps` carries `page_dtype` and `snapshot_dtype` (`RT_DTYPE_F32|BF16`; ABI struct 72 bytes). `KvTierConfig`
  takes them from the engine and they are part of the layout digest and of each file (blob version 2); a file whose dtype differs
  from the engine's is rejected (miss). Native raw copy entry points (`rt_page_read_raw/write_raw`, `rt_snapshot_read_raw/write_raw`) move native-dtype bytes.

SurrealDB and SQLite keep identity, digests and receipts as in `RT_STORES_INTEGRATION_DESIGN.md`; the SSD tier needs neither on
the read path.

## Defects found and fixed on the way
1. `Engine::read_page/write_page/read_snapshot/write_snapshot` sized buffers as `caps.page_bytes / 4`, but with the bf16 pool
   `page_bytes` counts 2-byte elements, so real-weight engines rejected every page/snapshot copy (size mismatch). Phase 1 inferred the
   element width from the KV slot layout; the engine caps now report the dtype explicitly (`Engine::page_dtype/snapshot_dtype`). Found by the first live gate run; nothing persisted from a real-weight engine before this.
2. `decode_block_blob/decode_state_blob` panicked (flatbuffers assertion) on files shorter than a header; they now return an error.
3. The `sha2` crate's software SHA-256 runs at 0.39 GB/s per core here and dominated restore (1.41 GB to verify). `sha256_digest`
   (disk_blob.rs) calls CommonCrypto on macOS (hardware SHA-2; identical output, unit-tested against `sha2`). With it and all cores
   as workers, the 32k restore went from about 620 ms (8 workers, software SHA) to about 120 ms (dev measurement).

## Gates (Qwen3.6Cyber, MLX, 16-token pages, 2048-token prefill chunks)
- E-ID: LC8k prompt; scratch arm persists 512 blocks + 4 snapshots; a fresh engine restores the first 6144 tokens (384 blocks,
  225.0 MB read with bf16 files) and recomputes the last chunk + 16 decode steps: logits sha256 equal on all 17 steps.
- corrupt: one byte flipped in block 130's data region is rejected with `page_digest mismatch`; the prefix is cut to the 2048-token
  snapshot boundary; the rest is recomputed; the run's 17 logits hashes equal scratch.
- restore: the 32768-token prefix (2048 blocks + boundary snapshot, 705.8 MB with bf16 files) is restored with F_NOCACHE reads into engine pages
  and compared with a same-process chunked recompute; every restored page is bit-identical to the computed page. Results are in
  `evidence/rt-b1/RESULTS.md` (LIVE-MEASURED, frontier-loop receipts).

- sched (new): `rt_b1_gates sched`, LC8k first 6200 tokens through the real driver (`spawn_full`, scheduler persistence on). Run 1
  recomputes and persists through `SsdSink`; run 2 is a fresh engine whose prefix comes from `SsdTier::load_prefix` ->
  `Persistence.restore` -> `adopt_block` -> pool pages, then decodes 16 tokens. Prefix hit 608 tokens (38 blocks), generated tokens
  equal, final-row logits sha256 equal on every step of run 2 (365/365 equal to the matching tail of run 1).

## Limitations
- The hybrid scheduler snapshots every block boundary but keeps at most `snapshot_count` recurrent snapshots (about 34 MB each), so a
  scheduler-driven prefix hit is bounded by that count (38 blocks here with 40 slots); the direct-engine gates snapshot at 2048-token
  chunk ends and restore the full prefix. This is scheduler behavior, not a tier limit.
- Restore through `Persistence.restore` holds the prefix as f32 in host memory (about 2x the file bytes); the direct path streams.
- Cold-cache reads use `F_NOCACHE`; page-cache residency of freshly written files is not controlled (no purge without sudo).
- Eviction state is an in-memory index rebuilt at open (header peek, no digest check); one writer process per store root is assumed.
- Writes are fsync'd per file.
