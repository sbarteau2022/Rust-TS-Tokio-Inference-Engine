#pragma once
#include <cstdint>

namespace rt {

struct Metal4TensorOpsCaps {
    bool supported = false;
    bool has_mtl_tensor = false;
    bool compiled_4_1 = false;
    char error[256] = {0};
};

// Probes whether the active Metal device supports macOS 27 Metal 4.1 TensorOps
// (MTLTensor + MPPTensorOpsMatMul2d) and compiles all Metal 4.1 kernels.
Metal4TensorOpsCaps rt_metal4_probe();

// Benchmarks block-scaled (int4 + FP8 E8M0 scale plane) matmul2d.
double rt_metal4_bench_block_scaled_int4(uint32_t M, uint32_t N, uint32_t K, uint32_t block_k);

// Benchmarks M > 1 MoE Gate+Up -> in-register SwiGLU -> Down postfix fusion.
double rt_metal4_bench_moe_postfix(uint32_t M, uint32_t H, uint32_t I, uint32_t block_k);

// Benchmarks M > 1 Metal 4.1 2-stage Split-KV using MTLTensor (int4 + FP8 E8M0 scale plane).
double rt_metal4_bench_splitkv(uint32_t M_gqa, uint32_t ctx, uint32_t D, uint32_t block_k, bool minkowski_4d);

// Benchmarks M > 1 Chunkwise NAX GDN scan (C tokens per chunk, Dk, Dv).
double rt_metal4_bench_gdn_chunkwise(uint32_t C, uint32_t Dk, uint32_t Dv);

// Runs CPU float32 parity verification for MatMul2d (int4+E8M0), MoE Postfix (int4+E8M0),
// 2-Stage Split-KV (int4+E8M0; ctx=192 full splits and ctx=150 masked tail) and Chunkwise
// NAX GDN. Small fixed shapes only (see the .mm for shapes and tolerances).
// Returns 1 if all checks pass, 0 on failure.
int rt_metal4_verify_parity(char* report_buf, uint32_t report_cap);

}  // namespace rt

extern "C" {
int rt_m4_ffi_probe(char* err_buf, uint32_t err_cap);
double rt_m4_ffi_bench_int4_matmul(uint32_t M, uint32_t N, uint32_t K, uint32_t block_k);
double rt_m4_ffi_bench_moe_postfix(uint32_t M, uint32_t H, uint32_t I, uint32_t block_k);
double rt_m4_ffi_bench_splitkv(uint32_t M_gqa, uint32_t ctx, uint32_t D, uint32_t block_k, int minkowski_4d);
double rt_m4_ffi_bench_gdn_chunkwise(uint32_t C, uint32_t Dk, uint32_t Dv);
int rt_m4_ffi_verify_parity(char* report_buf, uint32_t report_cap);
}
