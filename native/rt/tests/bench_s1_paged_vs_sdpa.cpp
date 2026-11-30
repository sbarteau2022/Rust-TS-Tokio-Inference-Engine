// Gate T kernel level (H-S1a), docs/RT_S1_PAGED_DECODE_PREREGISTRATION.md.
// Arms at the Qwen3.6Cyber decode shape (Hq 16, Hkv 2, D 256, L 1):
//   B0  mx::fast::scaled_dot_product_attention on resident contiguous K/V
//   B1  engine Arm B pattern: concatenate(past, new) for K and V, then SDPA, every call
//   S1K rt::paged_sdpa on a page pool with shuffled page placement (past) + new K/V
// Method identical to the frozen Split-KV throughput preregistration: same ctx list, warmup
// (20 single + 5 chain32 per arm), 5 rounds with rotated arm order, 40 single + 10 chain32 per
// arm per round; median/p10/p90; effective bf16 K/V GB/s at the median.
// Sanity per ctx: S1K output bitwise equal to B0 and B1 (U-BIT at this shape); otherwise INVALID.
// Exploratory (no hypothesis, labelled): prefill chunk L=2048 at ctx >= 8192, B0 vs B1 only,
// to size the gather+concatenate share of a prefill chunk.
//
// Usage: bench_s1_paged_vs_sdpa [--smoke | --gate]
//   --gate  frontier-loop gate: ctx 32768 only, chain32 for B0 and S1K, 3 rounds x 10 chains,
//           prints `ratio=<S1K/B0 chain32 median>`; exits 6 if S1K is not bitwise equal to B0.
#include <algorithm>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <cstring>
#include <numeric>
#include <random>
#include <string>
#include <variant>
#include <vector>

#include "rt_paged_sdpa.h"

namespace mx = mlx::core;
using clk = std::chrono::steady_clock;

namespace {

constexpr int kHq = 16, kHkv = 2, kD = 256, kP = 16;
constexpr uint32_t kChain = 32;

struct Stats { double med, p10, p90; size_t n; };
Stats stats(std::vector<double> v) {
    std::sort(v.begin(), v.end());
    auto q = [&](double p) {
        const double i = (v.size() - 1) * p;
        const size_t lo = size_t(i), hi = std::min(lo + 1, v.size() - 1);
        return v[lo] + (v[hi] - v[lo]) * (i - double(lo));
    };
    return {q(0.5), q(0.1), q(0.9), v.size()};
}
double us_since(clk::time_point t0) { return std::chrono::duration<double, std::micro>(clk::now() - t0).count(); }

std::string device_arch() {
    const auto& info = mx::device_info(mx::Device::gpu);
    auto it = info.find("architecture");
    if (it == info.end()) return {};
    if (const auto* s = std::get_if<std::string>(&it->second)) return *s;
    return {};
}

bool bitwise_equal(const mx::array& a, const mx::array& b) {
    if (a.size() != b.size()) return false;
    return std::memcmp(a.data<mx::bfloat16_t>(), b.data<mx::bfloat16_t>(), a.nbytes()) == 0;
}

}  // namespace

int main(int argc, char** argv) {
    const bool smoke = argc > 1 && std::string(argv[1]) == "--smoke";
    const bool gate = argc > 1 && std::string(argv[1]) == "--gate";
    const std::string arch = device_arch();
    const std::vector<uint32_t> ctxs = smoke ? std::vector<uint32_t>{2048}
                                       : gate  ? std::vector<uint32_t>{32768}
                                               : std::vector<uint32_t>{512, 2048, 8192, 32768, 131072};
    const int rounds = smoke ? 1 : gate ? 3 : 5, singles = smoke ? 3 : gate ? 0 : 40, chains = smoke ? 1 : 10,
              warm_s = smoke ? 1 : gate ? 0 : 20, warm_c = smoke ? 1 : 5;
    const float scale = 1.0f / std::sqrt(float(kD));
    std::printf("{\"schema\":\"rt-s1-kernel-throughput-v1\",\"smoke\":%s,\"arch\":\"%s\",\"Hq\":%d,\"Hkv\":%d,\"D\":%d,"
                "\"page_tokens\":%d,\"chain\":%u}\n",
                smoke ? "true" : "false", arch.c_str(), kHq, kHkv, kD, kP, kChain);
    int exit_code = 0;

    for (uint32_t ctx : ctxs) {
        mx::random::seed(0xC0FFEEull + ctx);
        mx::array q0 = mx::astype(mx::random::normal({1, kHq, 1, kD}), mx::bfloat16);
        mx::array K = mx::astype(mx::random::normal({1, kHkv, int(ctx), kD}), mx::bfloat16);
        mx::array V = mx::astype(mx::random::normal({1, kHkv, int(ctx), kD}), mx::bfloat16);
        mx::eval({q0, K, V});
        const int past = int(ctx) - 1;
        mx::array pk = mx::copy(mx::slice(K, {0, 0, 0, 0}, {1, kHkv, past, kD}));
        mx::array nk = mx::copy(mx::slice(K, {0, 0, past, 0}, {1, kHkv, int(ctx), kD}));
        mx::array pv = mx::copy(mx::slice(V, {0, 0, 0, 0}, {1, kHkv, past, kD}));
        mx::array nv = mx::copy(mx::slice(V, {0, 0, past, 0}, {1, kHkv, int(ctx), kD}));
        mx::eval({pk, nk, pv, nv});

        // Page pool: past tokens in shuffled pages, engine layout [page][slot_base + (plane*P + pos)*Hkv*D + h*D].
        const int nb = (past + kP - 1) / kP, pages = nb + 2, slot_base = 0, page_floats = 2 * kP * kHkv * kD;
        std::vector<int> order(nb);
        std::iota(order.begin(), order.end(), 0);
        std::shuffle(order.begin(), order.end(), std::mt19937(ctx));
        std::vector<uint32_t> table(std::max(nb, 1), 0);
        for (int b = 0; b < nb; ++b) table[b] = uint32_t(order[b] + 1);
        std::vector<mx::bfloat16_t> pool(size_t(pages) * page_floats, mx::bfloat16_t(0.0f));
        const auto* kp = K.data<mx::bfloat16_t>();
        const auto* vp = V.data<mx::bfloat16_t>();
        for (int t = 0; t < past; ++t)
            for (int h = 0; h < kHkv; ++h) {
                const size_t src = (size_t(h) * ctx + t) * kD, page = table[t / kP], pos = t % kP;
                std::memcpy(&pool[page * page_floats + slot_base + (0 * kP + pos) * kHkv * kD + size_t(h) * kD], kp + src,
                            kD * sizeof(mx::bfloat16_t));
                std::memcpy(&pool[page * page_floats + slot_base + (1 * kP + pos) * kHkv * kD + size_t(h) * kD], vp + src,
                            kD * sizeof(mx::bfloat16_t));
            }
        mx::array pool_arr(pool.data(), mx::Shape{pages, page_floats}, mx::bfloat16);
        mx::array bt_arr(table.data(), mx::Shape{int(table.size())}, mx::uint32);
        mx::array nk3 = mx::reshape(nk, {kHkv, 1, kD}), nv3 = mx::reshape(nv, {kHkv, 1, kD});
        mx::eval({pool_arr, bt_arr, nk3, nv3});
        const auto sel = rt::paged_sdpa_select(arch, int(ctx), kHq, kHkv, 1, kD);
        const rt::PagedKvView view{&pool_arr, &bt_arr, uint32_t(past), uint32_t(kP), uint32_t(page_floats),
                                   uint32_t(slot_base)};

        auto sdpa = [&](const mx::array& q, const mx::array& k, const mx::array& v) {
            return mx::fast::scaled_dot_product_attention(q, k, v, scale);
        };
        auto b1_call = [&](const mx::array& q) {
            return sdpa(q, mx::concatenate({pk, nk}, 2), mx::concatenate({pv, nv}, 2));
        };
        auto s1_call = [&](const mx::array& q) {
            return mx::reshape(rt::paged_sdpa(mx::reshape(q, {kHq, 1, kD}), nk3, nv3, view, scale, sel), {1, kHq, 1, kD});
        };

        // Sanity: S1K bitwise equal to B0 and B1 on identical values.
        mx::array y0 = sdpa(q0, K, V), y1 = b1_call(q0), ys = s1_call(q0);
        mx::eval({y0, y1, ys});
        const bool sane = bitwise_equal(y0, ys) && bitwise_equal(y1, ys);
        std::printf("{\"ctx\":%u,\"sanity\":{\"s1k_bitwise_b0\":%s,\"s1k_bitwise_b1\":%s,\"kind\":\"%s\",\"blocks\":%d,"
                    "\"valid\":%s}}\n",
                    ctx, bitwise_equal(y0, ys) ? "true" : "false", bitwise_equal(y1, ys) ? "true" : "false",
                    sel.kind == rt::PagedSdpaSelect::kVector1Pass ? "1pass" : "2pass", sel.blocks,
                    sane ? "true" : "false");
        if (!sane) { exit_code = 6; continue; }

        auto single = [&](auto f) { auto t0 = clk::now(); auto y = f(q0); mx::eval(y); return us_since(t0); };
        auto chain = [&](auto f) {
            auto t0 = clk::now(); mx::array y = q0;
            for (uint32_t i = 0; i < kChain; ++i) y = f(y);
            mx::eval(y); return us_since(t0) / kChain;
        };
        auto b0f = [&](const mx::array& q) { return sdpa(q, K, V); };

        for (int i = 0; i < warm_s; ++i) { single(b0f); single(b1_call); single(s1_call); }
        for (int i = 0; i < warm_c; ++i) { chain(b0f); chain(b1_call); chain(s1_call); }
        std::vector<double> s[3], c[3];
        for (int r = 0; r < rounds; ++r)
            for (int a = 0; a < 3; ++a) {
                const int arm = (a + r) % 3;
                for (int i = 0; i < singles; ++i)
                    s[arm].push_back(arm == 0 ? single(b0f) : arm == 1 ? single(b1_call) : single(s1_call));
                for (int i = 0; i < chains; ++i)
                    c[arm].push_back(arm == 0 ? chain(b0f) : arm == 1 ? chain(b1_call) : chain(s1_call));
            }
        if (smoke) {
            std::printf("{\"ctx\":%u,\"smoke\":\"wiring ok; timings withheld\"}\n", ctx);
        } else if (gate) {
            const Stats b0 = stats(c[0]), s1 = stats(c[2]);
            std::printf("{\"ctx\":%u,\"B0_chain32_us\":%.2f,\"S1K_chain32_us\":%.2f,\"S1K_GBps\":%.1f}\n", ctx, b0.med,
                        s1.med, 2.0 * kHkv * ctx * kD * 2.0 / (s1.med * 1e3));
            std::printf("ratio=%.4f\n", s1.med / b0.med);
        } else {
            const double bytes = 2.0 * kHkv * ctx * kD * 2.0;
            const char* names[3] = {"B0", "B1", "S1K"};
            for (int arm = 0; arm < 3; ++arm)
                for (int m = 0; m < 2; ++m) {
                    const Stats st = stats(m == 0 ? s[arm] : c[arm]);
                    std::printf("{\"ctx\":%u,\"arm\":\"%s\",\"mode\":\"%s\",\"n\":%zu,\"median_us\":%.2f,\"p10_us\":%.2f,"
                                "\"p90_us\":%.2f,\"kv_GBps_at_median\":%.1f}\n",
                                ctx, names[arm], m == 0 ? "single" : "chain32", st.n, st.med, st.p10, st.p90,
                                bytes / (st.med * 1e3));
                }
        }

        // Exploratory: prefill chunk of 2048 query rows (causal) at ctx >= 8192, B0 vs B1.
        if (!smoke && !gate && ctx >= 8192) {
            const int Lq = 2048;
            mx::array qp = mx::astype(mx::random::normal({1, kHq, Lq, kD}), mx::bfloat16);
            mx::array Kp = mx::concatenate({K, mx::astype(mx::random::normal({1, kHkv, Lq, kD}), mx::bfloat16)}, 2);
            mx::array Vp = mx::concatenate({V, mx::astype(mx::random::normal({1, kHkv, Lq, kD}), mx::bfloat16)}, 2);
            mx::array nkp = mx::copy(mx::slice(Kp, {0, 0, int(ctx), 0}, {1, kHkv, int(ctx) + Lq, kD}));
            mx::array nvp = mx::copy(mx::slice(Vp, {0, 0, int(ctx), 0}, {1, kHkv, int(ctx) + Lq, kD}));
            mx::eval({qp, Kp, Vp, nkp, nvp});
            auto pb0 = [&]() { auto t0 = clk::now(); auto y = mx::fast::scaled_dot_product_attention(qp, Kp, Vp, scale, -1, "causal"); mx::eval(y); return us_since(t0); };
            auto pb1 = [&]() {
                auto t0 = clk::now();
                auto y = mx::fast::scaled_dot_product_attention(qp, mx::concatenate({K, nkp}, 2), mx::concatenate({V, nvp}, 2), scale, -1, "causal");
                mx::eval(y); return us_since(t0);
            };
            for (int i = 0; i < 3; ++i) { pb0(); pb1(); }
            std::vector<double> e0, e1;
            for (int i = 0; i < 10; ++i) { if (i % 2) { e0.push_back(pb0()); e1.push_back(pb1()); } else { e1.push_back(pb1()); e0.push_back(pb0()); } }
            const Stats a = stats(e0), b = stats(e1);
            std::printf("{\"ctx\":%u,\"exploratory\":\"prefill_chunk_L2048\",\"B0_median_us\":%.1f,\"B1_median_us\":%.1f,"
                        "\"copy_share\":%.3f}\n",
                        ctx, a.med, b.med, (b.med - a.med) / b.med);
        }
    }
    return exit_code;
}
