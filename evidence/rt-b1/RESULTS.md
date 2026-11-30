# B1 SSD KV tier results (Qwen3.6Cyber, 32768-token prefix, 16-token pages; LIVE-MEASURED unless noted)
Loop receipts: round 1 b1ec8de9ab790d5fc3a060b926765c406a30c37642f831da06033bb0a63d56f9 (kept), round 2
8e9af4e0c6d0392a492e43ebb5417d9e4b7edbd5544c07fe8d182cab4c0c7a87 (kept); campaign status complete (loop_results.json).
- eid: 17/17 per-step logits sha256 equal (restore 6144 tokens from SSD, recompute last chunk + 16 decode).
- corrupt: byte flipped in block 130 rejected (page_digest mismatch), prefix cut to 2048-token snapshot, run ok, logits equal.
- restore ratio, round 1 (software SHA-256, 8 workers): 0.02402, 0.02170, 0.02284 (restore ~655 ms vs recompute 27-30 s).
- restore ratio, round 2 loop samples: 0.0049, 0.00458, 0.00115; overlapped B2 GPU activity, superseded.
- restore ratio, re-measured after amendment A1 (GPU-idle quiet): 0.00439 (150.96 ms vs 34,390 ms), 0.00524 (151.1 ms vs 28,852 ms); first attempt
  ENV-INVALID (machine busy). Cold = F_NOCACHE reads; every restored page bit-identical to the computed page. Page-cache
  residency of freshly written files is not controlled. Restore reads 1.41 GB at ~9.3 GB/s.

## Phase 2 (owner fixes: bf16 storage, size cap + eviction, explicit dtype caps, scheduler E2E)
- suite: green (lib 135, store 22 + 7 ignored live, native 8/0, MLX PASS). eid PASS (restore 6144 tokens, 225.0 MB read, 17 steps equal).
  corrupt PASS (block 130 rejected by page digest, cut to 2048 tokens, logits equal). sched PASS (608-token prefix hit from SSD through
  the real scheduler path, tokens and per-step logits sha256 equal to recompute).
- restore (bf16 files, quiet machine): 104.0 ms cold vs 14,511 ms recompute = ratio 0.00717 (warm 77.5 ms, 0.00534); 705.8 MB read
  (2048 blocks of page data 671 MB + boundary snapshot), every restored page bit-identical. Ratio gate <= 0.05 holds.
