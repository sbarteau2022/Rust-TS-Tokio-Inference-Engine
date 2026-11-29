use rust_server::rt::metal4;

fn main() {
    let (ok, msg) = metal4::probe();
    println!("Metal 4.1 TensorOps supported={ok} note='{msg}'");
    if !ok {
        return;
    }

    println!("\n=== CPU float32 Parity Verification ===");
    let (pok, preport) = metal4::verify_parity();
    println!("{preport}");
    if !pok {
        eprintln!("PARITY FAILED");
    }

    println!("=== Block-scaled int4 + FP8 E8M0 matmul2d (N=4096, K=2048, block_k=32) ===");
    for &m in &[1u32, 16, 64, 256] {
        let ms = metal4::bench_int4_matmul(m, 4096, 2048, 32);
        println!("  M={m:<3} -> {ms:.3} ms");
    }

    println!("\n=== MoE Postfix SwiGLU-in-registers (H=2048, I=1024, block_k=32) ===");
    for &m in &[1u32, 16, 64, 256] {
        let ms = metal4::bench_moe_postfix(m, 2048, 1024, 32);
        println!("  M={m:<3} -> {ms:.3} ms");
    }

    println!("\n=== Metal 4.1 2-Stage Split-KV MTLTensor int4+E8M0 (M_gqa=16, D=128, block_k=32) ===");
    for &ctx in &[256u32, 1024, 4096, 8192] {
        let ms_euc = metal4::bench_splitkv(16, ctx, 128, 32, false);
        let ms_m4d = metal4::bench_splitkv(16, ctx, 128, 32, true);
        println!("  ctx={ctx:<4} -> euclidean={ms_euc:.3} ms  minkowski_4d={ms_m4d:.3} ms");
    }

    println!("\n=== Metal 4.1 Chunkwise NAX GDN Scan (Dk=128, Dv=128) ===");
    for &c in &[16u32, 64] {
        let ms = metal4::bench_gdn_chunkwise(c, 128, 128);
        println!("  C={c:<3} -> {ms:.3} ms");
    }
}
