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
