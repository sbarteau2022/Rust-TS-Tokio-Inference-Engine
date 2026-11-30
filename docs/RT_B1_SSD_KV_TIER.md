# B1: SSD KV tier (persistent fast path)

Version 0.1.0, 2026-11-30. Track B1 of `docs/RT_BATCHING_TRACKS_DESIGN.md`. Feature `rt-stores`.
Evidence labels: **COMPONENT-TESTED** = unit tests in `src/rt/store/ssd.rs`; **LIVE-MEASURED** = the gates on
Qwen3.6Cyber below (frontier-loop campaign "B1 SSD KV tier", `scripts/frontier/b1_gates.sh`).

## What it is
Content-addressed page files on local SSD, keyed by the scheduler's chained block hash
(`SHA-256(parent || "rt-block-v1" || salt || tokens)`):

| file | content | integrity |
|---|---|---|
| `<hash>.rtkv` | K/V of every attention layer for one 16-token block (f32 at the persistence boundary; the pool is bf16 and bf16 -> f32 -> bf16 is exact) | SHA-256 page digest + receipt over model, layout, hash, parent, index, tokens, salt |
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

SurrealDB and SQLite keep identity, digests and receipts as in `RT_STORES_INTEGRATION_DESIGN.md`; the SSD tier needs neither on
the read path.

## Defects found and fixed on the way
1. `Engine::read_page/write_page/read_snapshot/write_snapshot` sized buffers as `caps.page_bytes / 4`, but with the bf16 pool
   `page_bytes` counts 2-byte elements, so real-weight engines rejected every page/snapshot copy (size mismatch). The engine now
   derives the element width from the KV slot layout (`Engine::page_floats/snapshot_floats`), and `KvTierConfig::from_engine` uses
   them. Found by the first live gate run; nothing persisted from a real-weight engine before this.
2. `decode_block_blob/decode_state_blob` panicked (flatbuffers assertion) on files shorter than a header; they now return an error.
3. The `sha2` crate's software SHA-256 runs at 0.39 GB/s per core here and dominated restore (1.41 GB to verify). `sha256_digest`
   (disk_blob.rs) calls CommonCrypto on macOS (hardware SHA-2; identical output, unit-tested against `sha2`). With it and all cores
   as workers, the 32k restore went from about 620 ms (8 workers, software SHA) to about 120 ms (dev measurement).

## Gates (Qwen3.6Cyber, MLX, 16-token pages, 2048-token prefill chunks)
- E-ID: LC8k prompt; scratch arm persists 512 blocks + 4 snapshots; a fresh engine restores the first 6144 tokens (384 blocks,
  449.6 MB read) and recomputes the last chunk + 16 decode steps: logits sha256 equal on all 17 steps.
- corrupt: one byte flipped in block 130's data region is rejected with `page_digest mismatch`; the prefix is cut to the 2048-token
  snapshot boundary; the rest is recomputed; the run's 17 logits hashes equal scratch.
- restore: the 32768-token prefix (2048 blocks + boundary snapshot, 1.41 GB) is restored with F_NOCACHE reads into engine pages
  and compared with a same-process chunked recompute; every restored page is bit-identical to the computed page. Results are in
  `evidence/rt-b1/RESULTS.md` (LIVE-MEASURED, frontier-loop receipts).

## Limitations
- Pages persist as f32 (2x the pool bytes): 1.34 GB per 32k prefix plus about 67 MB per snapshot.
- Cold-cache reads use `F_NOCACHE`; page-cache residency of freshly written files is not controlled (no purge without sudo).
- The gates drive the engine directly (`examples/rt_b1_gates.rs`); the scheduler wiring (`SsdSink`, `load_prefix` into
  `Persistence`) is COMPONENT-TESTED only at the unit level, not live end to end through `spawn_with`.
- No eviction or size cap on the store directory yet; writes are fsync'd per file.
