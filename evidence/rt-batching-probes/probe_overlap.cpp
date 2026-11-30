// Probe 2: do a compute-bound prefill-like GEMM and a bandwidth-bound decode SDPA overlap
// when issued on two MLX GPU streams (two Metal command queues)?
#include <chrono>
#include <cstdio>
#include <vector>
#include <algorithm>
#include "mlx/mlx.h"
namespace mx = mlx::core;
using clk = std::chrono::steady_clock;
static double ms(clk::time_point a) { return std::chrono::duration<double, std::milli>(clk::now() - a).count(); }
static double med(std::vector<double> v) { std::sort(v.begin(), v.end()); return v[v.size() / 2]; }
int main() {
  auto gpu = mx::Device(mx::Device::gpu);
  auto s1 = mx::new_stream(gpu), s2 = mx::new_stream(gpu);
  // prefill-like: 2048 tokens x hidden 5120 -> 17408 (MLP up), bf16
  auto X = mx::astype(mx::random::normal({2048, 5120}), mx::bfloat16);
  auto W = mx::astype(mx::random::normal({5120, 17408}), mx::bfloat16);
  // decode-like: SDPA L=1, Hq16 Hkv2 D256, ctx 32768
  auto q = mx::astype(mx::random::normal({1, 16, 1, 256}), mx::bfloat16);
  auto K = mx::astype(mx::random::normal({1, 2, 32768, 256}), mx::bfloat16);
  auto V = mx::astype(mx::random::normal({1, 2, 32768, 256}), mx::bfloat16);
  mx::eval({X, W, q, K, V});
  const int NA = 4, NB = 64;  // A: 4 GEMMs; B: chain of 64 decode attentions
  auto runA = [&](mx::StreamOrDevice s) { std::vector<mx::array> o; for (int i = 0; i < NA; ++i) o.push_back(mx::matmul(X, W, s)); return o; };
  auto runB = [&](mx::StreamOrDevice s) { mx::array y = q; for (int i = 0; i < NB; ++i) y = mx::fast::scaled_dot_product_attention(y, K, V, 1.0f / 16, -1, "", std::nullopt, std::nullopt, false, s); return std::vector<mx::array>{y}; };
  for (int w = 0; w < 3; ++w) { mx::eval(runA(s1)); mx::eval(runB(s2)); }
  std::vector<double> ta, tb, tseq, tpar;
  for (int r = 0; r < 7; ++r) {
    auto t = clk::now(); mx::eval(runA(s1)); ta.push_back(ms(t));
    t = clk::now(); mx::eval(runB(s2)); tb.push_back(ms(t));
    t = clk::now(); mx::eval(runA(s1)); mx::eval(runB(s1)); tseq.push_back(ms(t));
    t = clk::now(); auto a = runA(s1); auto b = runB(s2); a.insert(a.end(), b.begin(), b.end()); mx::eval(a); tpar.push_back(ms(t));
  }
  const double A = med(ta), B = med(tb), S = med(tseq), P = med(tpar);
  std::printf("{\"A_gemm_ms\":%.2f,\"B_decode_ms\":%.2f,\"sequential_ms\":%.2f,\"two_stream_ms\":%.2f,\"overlap_saving\":%.3f,\"ideal_max_ms\":%.2f}\n",
              A, B, S, P, 1.0 - P / S, std::max(A, B));
  return 0;
}
