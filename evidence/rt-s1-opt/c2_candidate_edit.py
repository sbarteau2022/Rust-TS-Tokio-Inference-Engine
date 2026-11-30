import pathlib, sys
p = pathlib.Path(sys.argv[1]) / "native/rt/rt_paged_sdpa.cpp"
s = p.read_text()
old_start = "    for (int t = 0; t < TK; t++) {\n      const device T* kp = rt_paged_kv_fast<T, PT, OFF32>(kv_pool, new_k, block_table, i + t * blocks, kv_head_idx,"
a = s.index(old_start)
b = s.index("    for (int t = 0; t < TK; t++) {\n      int ii = i + t * blocks;", a)
new = '''    // S1-opt C2: one block-table load per key, shared by K and V (the V row is the K row
    // plus P*Hkv*D in the same page); all TK table loads issue before any K/V load.
    // Integer addressing only; K/V register contents and their order are unchanged.
    const device T* kp_t[TK];
    const device T* vp_t[TK];
    for (int t = 0; t < TK; t++) {
      const int ii = i + t * blocks;
      if (ii < ctx) {
        const uint ui = uint(ii);
        const uint blk = PT > 0 ? ui / uint(PT) : ui / uint(P);
        const uint pos = PT > 0 ? ui % uint(PT) : ui - blk * uint(P);
        const uint pg = uint(block_table[blk]);
        if (OFF32) {
          const uint off = pg * uint(page_floats) + uint(k_lane_base) + pos * uint(Hkv * D);
          kp_t[t] = kv_pool + off;
          vp_t[t] = kv_pool + (off + uint(P * Hkv * D));
        } else {
          const ulong off = ulong(pg) * ulong(page_floats) + ulong(k_lane_base) + ulong(pos) * ulong(Hkv * D);
          kp_t[t] = kv_pool + off;
          vp_t[t] = kv_pool + (off + ulong(P * Hkv * D));
        }
      } else {
        const ulong off = (ulong(kv_head_idx) * ulong(L) + ulong(ii - ctx)) * ulong(D);
        kp_t[t] = new_k + off;
        vp_t[t] = new_v + off;
      }
    }
    for (int t = 0; t < TK; t++) {
      const device T* kp = kp_t[t] + simd_lid * qk_per_thread;
      for (int j = 0; j < qk_per_thread; j++) {
        k_reg[t][j] = kp[j];
      }
    }
    for (int t = 0; t < TK; t++) {
      const device T* vp = vp_t[t] + simd_lid * v_per_thread;
      for (int j = 0; j < v_per_thread; j++) {
        v_reg[t][j] = vp[j];
      }
    }

'''
s = s[:a] + new + s[b:]
p.write_text(s)
print("ok")
