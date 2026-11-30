# B1 SSD KV tier: design

Status: PROPOSED. Evidence labels: COMPONENT-TESTED (unit tests), LIVE-MEASURED (gates on Qwen3.6Cyber).

## Format and keys
Reuse the existing content-addressed store (`src/rt/store/disk_blob.rs`): `<root>/<model16>/<layout16>/<chain-hash-hex>.rtkv` (block page: K/V of every attention layer, SHA-256 page digest, receipt bound to model, layout, chain hash, parent, index, tokens, salt) and `.rtst` (GDN snapshot at that block boundary, own SHA-256). Atomic write (tmp, fsync, rename). Key = the scheduler's chained block hash (SHA-256 over parent, "rt-block-v1", salt, tokens).

## New code (src/rt/store/ssd.rs, feature rt-stores)
1. `SsdTier`: wraps DiskBlobStore; `default_root()` = env `RT_KV_SSD_ROOT` or `<cwd>/db/rt-kv-ssd`; refuses roots containing `Mobile Documents` or `CloudDocs`.
2. `SsdSink` (PersistSink): write-behind worker thread, DiskBlobStore writes, optional SQLite receipts (`ReceiptLog`). No SurrealDB. Failures are counted, never affect generation.
3. `SsdTier::restore_prefix(tokens, salt, visit)`: chain-hash the prompt block by block, load files in parallel (std::thread::scope, N = min(8, cores)), each worker reads (optionally F_NOCACHE), verifies FlatBuffers + SHA-256 + receipt + hash-matches-filename, and hands the verified block to `visit(index, RestoredBlock)`. The valid prefix is the longest run of verified blocks that ends on a block with a verified `.rtst` (hybrid models cannot roll back recurrent state); blocks past it are reported `rejected`/`skipped`. A `Vec<RestoredBlock>` wrapper feeds `driver::Persistence.restore` unchanged.
4. A rejected block (digest mismatch, truncated, missing) is a miss: the suffix is recomputed by the normal path; the run succeeds.

## Gate harness (examples/rt_b1_gates.rs, features rt-mlx rt-stores)
Direct-engine plans (no scheduler), 16-token pages, 2048-token prefill chunks, final-row logits sha256 per step.
- `eid`: LC8k prompt. Scratch arm: prefill+16 greedy decode, persisting every block and the chunk-boundary snapshots through `SsdSink`. Restore arm: fresh engine, `restore_prefix` into freshly allocated pages and a snapshot slot at the 6144-token boundary, recompute the last 2048 tokens, decode 16. Pass iff every step's logits sha256 and tokens are equal.
- `corrupt`: same store; flip one byte at mid-file of block 130's `.rtkv` (data region); restore reports exactly that block rejected by digest, prefix cut to the 2048-token snapshot boundary, the rest recomputed, final logits sha256 equals scratch.
- `restore`: LC32k. Recompute = 16 chunked prefill steps, timed. Persist pages (+ final snapshot) to the store, untimed. Restore = timed `restore_prefix` of all 2048 blocks + the 32768 snapshot into pages (F_NOCACHE reads, parallel verify). Prints `ratio=restore_ms/recompute_ms` plus warm-cache ratio and sizes.

## Numbers (checked)
- KV 20,480 B/token bf16; 32768 tokens = 671,088,640 B = 671 MB; f32 files 1.342 GB; 2048 files x 655,360 B.
- Budget: 27 s / 20 = 1.35 s. Raw read 1.342 GB / 12 GB/s = 112 ms. SHA-256 1.342 GB at ~2 GB/s/core = 0.67 s single, 8 workers about 0.1 s. bf16 conversion 671M elements at ~2 G/s = 0.3 s single, parallel about 0.05 s. Expected 0.3-0.5 s, i.e. ratio about 0.015, margin 3x. Falsifier: ratio > 0.05.
- Lossless: bf16->f32->bf16 is exact, so E-ID must be bitwise.

## Engine fix required (found in development)
`Engine::page_floats()/snapshot_floats()` use `caps.*_bytes / 4`; for the bf16 pool the caps count 2-byte elements, so real-weight copies fail. Fix in `src/rt/engine.rs`: derive the element width from the KV slot layout (page_bytes == 2 x slot floats means bf16) and use it in read/write page/snapshot; `KvTierConfig::from_engine` uses the engine's element counts. `decode_*_blob` also gets a header-length guard (a 4-byte file panicked flatbuffers).

## Limitations (stated up front)
Pages persist as f32 (2x bytes of the bf16 pool); `rt_page_*` conversion is the existing ABI. Cold-cache reads are approximated with F_NOCACHE (no purge without sudo). Scheduler-driven restore of the SSD tier is wired through `Persistence.restore` but the gates exercise it through Direct plans (COMPONENT-TESTED for the scheduler path).
