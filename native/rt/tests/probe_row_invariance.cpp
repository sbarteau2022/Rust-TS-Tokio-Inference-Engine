// M1 scoping diagnostic: which decode/verify-path ops are already row-invariant?
// For each op and M in {1,2,3,4,5,8,9,16,32}: is row r of the M-row call bitwise equal to the same row
// computed alone (M = 1)?  Compares raw bf16 bit patterns (memcpy to uint16_t), never floats.
//
//   A  quantized_matmul (4-bit affine g64, real model shapes), gather_qmm (MoE up/down, engine's sort rule)
//   B  mx::fast::scaled_dot_product_attention, rt::paged_sdpa, rt::paged_sdpa_grouped (N = 1024/8192/32768)
//   C  rms_norm, softmax over the expert axis, top-k expert indices, fast::rope
//
// Attention reference for row r: the M = 1 call over keys [0, N + r + 1) (what sequential decode does).
// Also emits a cost record per op at M = 4 and 8: wall time of one M-row call vs M repeated M = 1 calls
// (chained, one eval per sample). Measurement only: no engine behaviour is touched.
//
// Usage: probe_row_invariance [--smoke] [--no-cost]        Output: JSON lines, then a summary table.
#include <algorithm>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <functional>
#include <map>
#include <memory>
#include <numeric>
#include <random>
#include <string>
#include <utility>
#include <variant>
#include <vector>

#include "rt_paged_sdpa.h"

namespace mx = mlx::core;
using clk = std::chrono::steady_clock;

namespace {

const int kMs[] = {1, 2, 3, 4, 5, 8, 9, 16, 32};
constexpr int kMaxM = 32;
constexpr int kH = 2048, kInter = 512, kExperts = 256, kTopK = 8, kVocab = 248320;
constexpr int kHq = 16, kHkv = 2, kD = 256, kP = 16;

bool g_smoke = false, g_cost = true;
std::string g_arch;

// ---- bit-level comparison -------------------------------------------------------------------
struct Bits {
    std::vector<uint32_t> v;
    bool bf16 = true;
};

Bits get_bits(mx::array a) {
    Bits b;
    if (a.dtype() == mx::bfloat16) {
        a = mx::contiguous(a);
        a.eval();
        const auto* p = a.data<mx::bfloat16_t>();
        b.v.resize(a.size());
        for (size_t i = 0; i < a.size(); ++i) {
            uint16_t u;
            std::memcpy(&u, &p[i], sizeof(u));
            b.v[i] = u;
        }
    } else {
        b.bf16 = false;
        a = mx::contiguous(mx::astype(a, mx::uint32));
        a.eval();
        const auto* p = a.data<uint32_t>();
        b.v.assign(p, p + a.size());
    }
    return b;
}

int64_t ord16(uint32_t u) { return (u & 0x8000u) ? -int64_t(u & 0x7fffu) : int64_t(u); }
int64_t ulp_dist(const Bits& x, size_t i, const Bits& y, size_t j) {
    if (x.v[i] == y.v[j]) return 0;
    if (!x.bf16) return std::llabs(int64_t(x.v[i]) - int64_t(y.v[j]));
    return std::llabs(ord16(x.v[i]) - ord16(y.v[j]));
}

struct Cmp { bool eq; int64_t max_ulp; int first_row; size_t n_diff, n_total; int rows_diff; };

// full: M rows of rl values; refs[r]: row r computed alone. ulp is the bf16 ordinal distance, so an output
// that cancels to near zero can show a large ulp from a tiny absolute error; n_diff gives the extent.
Cmp compare_rows(const Bits& full, const std::vector<Bits>& refs, int M) {
    const size_t rl = full.v.size() / size_t(M);
    Cmp c{true, 0, -1, 0, full.v.size(), 0};
    for (int r = 0; r < M; ++r) {
        if (refs[r].v.size() != rl) { c.eq = false; c.max_ulp = INT32_MAX; if (c.first_row < 0) c.first_row = r; ++c.rows_diff; continue; }
        bool row_diff = false;
        for (size_t i = 0; i < rl; ++i) {
            const int64_t d = ulp_dist(full, size_t(r) * rl + i, refs[r], i);
            if (d) { c.max_ulp = std::max(c.max_ulp, d); ++c.n_diff; row_diff = true; }
        }
        if (row_diff) { c.eq = false; ++c.rows_diff; if (c.first_row < 0) c.first_row = r; }
    }
    return c;
}

// ---- inputs -----------------------------------------------------------------------------------
mx::array bf(const mx::array& a) { return mx::astype(a, mx::bfloat16); }
mx::array rnd(mx::Shape s, float sc = 1.0f) {
    auto a = bf(mx::multiply(mx::random::normal(s), mx::array(sc)));
    a.eval();
    return a;
}

struct QW { mx::array w, s, b; };
// 4-bit affine, group 64, weight [lead..., N, K/8 words]. Values arbitrary but valid and deterministic.
QW make_qw(mx::Shape lead, int N, int K) {
    mx::Shape ws = lead, ss = lead;
    ws.push_back(N); ws.push_back(K / 8);
    ss.push_back(N); ss.push_back(K / 64);
    QW q{mx::random::bits(ws, 4), bf(mx::add(mx::multiply(mx::abs(mx::random::normal(ss)), mx::array(0.01f)), mx::array(0.002f))),
         bf(mx::multiply(mx::random::normal(ss), mx::array(0.02f)))};
    mx::eval({q.w, q.s, q.b});
    return q;
}

// Pre-evaluated contiguous slices along one axis, cached, so timing excludes slice copies.
struct Slices {
    mx::array a;
    int axis;
    std::map<std::pair<int, int>, mx::array> m;
    mx::array get(int r0, int r1) {
        auto k = std::make_pair(r0, r1);
        auto it = m.find(k);
        if (it != m.end()) return it->second;
        mx::Shape st(a.ndim(), 0), en = a.shape();
        st[axis] = r0; en[axis] = r1;
        mx::array c = mx::copy(mx::slice(a, st, en));
        c.eval();
        return m.emplace(k, c).first->second;
    }
};

// ---- op registry -----------------------------------------------------------------------------
struct Op {
    std::string op, shape;
    std::function<mx::array(int)> full;  // [M, rl]
    std::function<mx::array(int)> ref;   // [1, rl], row r alone
    std::function<bool(int)> supported = [](int) { return true; };
    int chain = 16;
    int nref = kMaxM;
};

struct Row { std::string op, shape; std::map<int, Cmp> res; std::map<int, bool> unsup; };
std::vector<Row> g_rows;
struct Cost { std::string op, shape; int M; double t_mrow, t_m1rep; };
std::vector<Cost> g_costs;

double median(std::vector<double> v) { std::sort(v.begin(), v.end()); return v[v.size() / 2]; }

double time_chain(const std::function<void(std::vector<mx::array>&)>& build, int chain, int samples) {
    std::vector<double> t;
    for (int s = -2; s < samples; ++s) {
        auto t0 = clk::now();
        std::vector<mx::array> outs;
        for (int c = 0; c < chain; ++c) build(outs);
        mx::eval(outs);
        const double us = std::chrono::duration<double, std::micro>(clk::now() - t0).count() / chain;
        if (s >= 0) t.push_back(us);
    }
    return median(t);
}

void run_op(Op op) {
    Row row{op.op, op.shape, {}, {}};
    std::vector<Bits> refs;
    for (int r = 0; r < op.nref; ++r) refs.push_back(get_bits(op.ref(r)));
    for (int M : kMs) {
        if (g_smoke && M > 8) continue;
        if (!op.supported(M)) {
            row.unsup[M] = true;
            std::printf("{\"op\":\"%s\",\"shape\":\"%s\",\"M\":%d,\"unsupported\":true}\n", op.op.c_str(), op.shape.c_str(), M);
            continue;
        }
        const Cmp c = compare_rows(get_bits(op.full(M)), refs, M);
        row.res[M] = c;
        std::printf("{\"op\":\"%s\",\"shape\":\"%s\",\"M\":%d,\"rows_bitwise_equal_to_M1\":%s,\"max_ulp\":%lld,"
                    "\"first_diverging_row\":%s,\"rows_diverging\":%d,\"elems_diverging\":%zu,\"elems_total\":%zu}\n",
                    op.op.c_str(), op.shape.c_str(), M, c.eq ? "true" : "false", (long long)c.max_ulp,
                    c.first_row < 0 ? "null" : std::to_string(c.first_row).c_str(), c.rows_diff, c.n_diff, c.n_total);
        std::fflush(stdout);
    }
    if (g_cost) {
        for (int M : {4, 8}) {
            if (!op.supported(M)) continue;
            const int samples = g_smoke ? 3 : 15;
            double a = 0, b = 0;
            // alternate order to cancel drift: A B B A averaged per variant
            auto fa = [&] { return time_chain([&](std::vector<mx::array>& o) { o.push_back(op.full(M)); }, op.chain, samples); };
            auto fb = [&] {
                return time_chain([&](std::vector<mx::array>& o) { for (int r = 0; r < M; ++r) o.push_back(op.ref(r)); },
                                  op.chain, samples);
            };
            a = fa(); b = fb(); const double b2 = fb(), a2 = fa();
            a = (a + a2) / 2; b = (b + b2) / 2;
            g_costs.push_back({op.op, op.shape, M, a, b});
            std::printf("{\"cost\":true,\"op\":\"%s\",\"shape\":\"%s\",\"M\":%d,\"t_mrow_us\":%.2f,\"t_m1_repeated_us\":%.2f,"
                        "\"ratio_repeated_over_mrow\":%.3f}\n",
                        op.op.c_str(), op.shape.c_str(), M, a, b, b / a);
            std::fflush(stdout);
        }
    }
    g_rows.push_back(std::move(row));
}

// ---- A: quantized_matmul ---------------------------------------------------------------------
void qmm_op(int K, int N, int chain) {
    auto q = make_qw({}, N, K);
    auto sl = std::make_shared<Slices>(Slices{rnd({kMaxM, K}), 0, {}});
    auto f = [q, sl](int r0, int r1) {
        return mx::quantized_matmul(sl->get(r0, r1), q.w, q.s, q.b, true, 64, 4, "affine");
    };
    Op op{"quantized_matmul", "x[M," + std::to_string(K) + "] w4g64[" + std::to_string(N) + "," + std::to_string(K) + "]",
          [f](int M) { return f(0, M); }, [f](int r) { return f(r, r + 1); }};
    op.chain = chain;
    run_op(std::move(op));
}

// ---- A: gather_qmm, replicating the engine's moe() (sort when L*k >= 64) -----------------------
mx::array moe_proj(const mx::array& xin, const mx::array& inds, const QW& W, bool per_expert, int L, int Kd) {
    const int k = kTopK;
    const bool sort = L * k >= 64;
    if (!sort) {
        auto xe = per_expert ? mx::reshape(xin, {L, k, 1, Kd}) : mx::expand_dims(xin, {-2, -3});
        auto y = mx::gather_qmm(xe, W.w, W.s, W.b, std::nullopt, inds, true, 64, 4, "affine", {}, false);
        return mx::reshape(y, {L, -1});
    }
    auto f = mx::reshape(inds, {L * k});
    auto order = mx::argsort(f, 0);
    auto inv = mx::argsort(order, 0);
    auto xs = per_expert ? mx::take(mx::reshape(xin, {L * k, 1, Kd}), order, 0)
                         : mx::take(mx::reshape(xin, {L, 1, Kd}), mx::floor_divide(order, mx::array(uint32_t(k))), 0);
    auto idx = mx::take(f, order, 0);
    auto y = mx::gather_qmm(xs, W.w, W.s, W.b, std::nullopt, idx, true, 64, 4, "affine", {}, true);
    return mx::reshape(mx::take(y, inv, 0), {L, -1});
}

void moe_op(const std::string& name, int N, int Kd, bool per_expert, const mx::array& inds_all, int chain) {
    auto W = make_qw({kExperts}, N, Kd);
    auto xs = std::make_shared<Slices>(Slices{per_expert ? rnd({kMaxM, kTopK, Kd}) : rnd({kMaxM, Kd}), 0, {}});
    auto is = std::make_shared<Slices>(Slices{inds_all, 0, {}});
    auto f = [=](int r0, int r1) { return moe_proj(xs->get(r0, r1), is->get(r0, r1), W, per_expert, r1 - r0, Kd); };
    Op op{name, "x[M," + std::string(per_expert ? "8," : "") + std::to_string(Kd) + "] experts[256," + std::to_string(N) + "," +
                    std::to_string(Kd) + "] top8" + (per_expert ? " per-expert-x" : ""),
          [f](int M) { return f(0, M); }, [f](int r) { return f(r, r + 1); }};
    op.chain = chain;
    run_op(std::move(op));
}

// ---- B: attention ------------------------------------------------------------------------------
mx::array rowify4(const mx::array& y, int M) { return mx::reshape(mx::transpose(y, {0, 2, 1, 3}), {M, -1}); }

mx::array sdpa_call(const mx::array& q, const mx::array& k, const mx::array& v, bool causal) {
    const float scale = 1.0f / std::sqrt(float(kD));
#if defined(MLX_VERSION_NUMERIC) && MLX_VERSION_NUMERIC >= 32005
    return mx::fast::scaled_dot_product_attention(q, k, v, scale, -1, causal ? "causal" : "", std::nullopt, std::nullopt, false);
#else
    return mx::fast::scaled_dot_product_attention(q, k, v, scale, causal ? "causal" : "", std::nullopt, std::nullopt, false);
#endif
}

void sdpa_op(int N, int chain) {
    const int T = N + kMaxM;
    auto Kf = rnd({1, kHkv, T, kD}), Vf = rnd({1, kHkv, T, kD});
    auto qs = std::make_shared<Slices>(Slices{rnd({1, kHq, kMaxM, kD}), 2, {}});
    auto ks = std::make_shared<Slices>(Slices{Kf, 2, {}}), vs = std::make_shared<Slices>(Slices{Vf, 2, {}});
    // Cache only prefixes near N so the 32k case stays within memory; larger ones are transient copies.
    auto prefix = [=](Slices& s, int n) {
        if (n <= N + 8) return s.get(0, n);
        mx::Shape st(4, 0), en = s.a.shape(); en[2] = n;
        auto c = mx::copy(mx::slice(s.a, st, en)); c.eval(); return c;
    };
    Op op{"sdpa", "q[1,16,M,256] kv[1,2,N+M,256] N=" + std::to_string(N),
          [=](int M) { return rowify4(sdpa_call(qs->get(0, M), prefix(*ks, N + M), prefix(*vs, N + M), M > 1), M); },
          [=](int r) { return rowify4(sdpa_call(qs->get(r, r + 1), prefix(*ks, N + r + 1), prefix(*vs, N + r + 1), false), 1); }};
    op.chain = chain;
    run_op(std::move(op));
}

void paged_ops(int N, int chain) {
    const int T = N + kMaxM;
    auto Kf = rnd({1, kHkv, T, kD}), Vf = rnd({1, kHkv, T, kD});
    const int nb = (T + kP - 1) / kP, pages = nb + 2, page_floats = 2 * kP * kHkv * kD;
    std::vector<int> order(nb);
    std::iota(order.begin(), order.end(), 0);
    std::shuffle(order.begin(), order.end(), std::mt19937(uint32_t(N)));
    std::vector<uint32_t> table(nb);
    for (int b = 0; b < nb; ++b) table[b] = uint32_t(order[b] + 1);
    std::vector<mx::bfloat16_t> pool(size_t(pages) * page_floats, mx::bfloat16_t(0.0f));
    const auto* kp = Kf.data<mx::bfloat16_t>();
    const auto* vp = Vf.data<mx::bfloat16_t>();
    for (int t = 0; t < T; ++t)
        for (int h = 0; h < kHkv; ++h) {
            const size_t src = (size_t(h) * T + t) * kD, page = table[t / kP], pos = t % kP;
            std::memcpy(&pool[page * page_floats + (0 * kP + pos) * kHkv * kD + size_t(h) * kD], kp + src, kD * sizeof(mx::bfloat16_t));
            std::memcpy(&pool[page * page_floats + (1 * kP + pos) * kHkv * kD + size_t(h) * kD], vp + src, kD * sizeof(mx::bfloat16_t));
        }
    auto pool_arr = std::make_shared<mx::array>(pool.data(), mx::Shape{pages, page_floats}, mx::bfloat16);
    auto bt_arr = std::make_shared<mx::array>(table.data(), mx::Shape{nb}, mx::uint32);
    mx::eval({*pool_arr, *bt_arr});
    // q [Hq, 32, D]; new K/V as [Hkv, T, D] so new tokens ctx.. are slices on axis 1.
    auto qs = std::make_shared<Slices>(Slices{rnd({kHq, kMaxM, kD}), 1, {}});
    auto Kn = std::make_shared<Slices>(Slices{mx::reshape(Kf, {kHkv, T, kD}), 1, {}});
    auto Vn = std::make_shared<Slices>(Slices{mx::reshape(Vf, {kHkv, T, kD}), 1, {}});
    auto view = [=](int ctx) {
        return rt::PagedKvView{pool_arr.get(), bt_arr.get(), uint32_t(ctx), uint32_t(kP), uint32_t(page_floats), 0u};
    };
    const float scale = 1.0f / std::sqrt(float(kD));
    auto rowify3 = [](const mx::array& y, int M) { return mx::reshape(mx::transpose(y, {1, 0, 2}), {M, -1}); };
    // call(ctx, r0, L): queries r0..r0+L, new keys [ctx, ctx+L) of the same stream (query row i sits at ctx+i-r0).
    auto plain = [=](int ctx, int r0, int L) {
        const auto sel = rt::paged_sdpa_select(g_arch, ctx + L, kHq, kHkv, L, kD);
        return rowify3(rt::paged_sdpa(qs->get(r0, r0 + L), Kn->get(ctx, ctx + L), Vn->get(ctx, ctx + L), view(ctx), scale, sel), L);
    };
    auto grouped = [=](int ctx, int r0, int L) {
        return rowify3(rt::paged_sdpa_grouped(qs->get(r0, r0 + L), Kn->get(ctx, ctx + L), Vn->get(ctx, ctx + L), view(ctx), scale, g_arch), L);
    };
    const std::string shp = "q[16,M,256] paged-pool N=" + std::to_string(N);
    Op p{"paged_sdpa", shp, [=](int M) { return plain(N, 0, M); }, [=](int r) { return plain(N + r, r, 1); },
         [=](int M) { return rt::paged_sdpa_select(g_arch, N + M, kHq, kHkv, M, kD).kind != rt::PagedSdpaSelect::kUnsupported; }};
    p.chain = chain;
    run_op(std::move(p));
    Op g{"paged_sdpa_grouped", shp, [=](int M) { return grouped(N, 0, M); }, [=](int r) { return grouped(N + r, r, 1); }};
    g.chain = chain;
    run_op(std::move(g));
}

// ---- C: elementwise / norm ----------------------------------------------------------------------
void elementwise_ops(const mx::array& scores_all) {
    {
        auto w = rnd({kH}, 0.5f);
        auto sl = std::make_shared<Slices>(Slices{rnd({kMaxM, kH}), 0, {}});
        auto f = [=](int a, int b) { return mx::fast::rms_norm(sl->get(a, b), w, 1e-6f); };
        run_op(Op{"rms_norm", "x[M,2048] w[2048]", [f](int M) { return f(0, M); }, [f](int r) { return f(r, r + 1); }});
    }
    {
        auto w = rnd({kD}, 0.5f);
        auto sl = std::make_shared<Slices>(Slices{rnd({1, kHq, kMaxM, kD}), 2, {}});
        auto f = [=](int a, int b) { return rowify4(mx::fast::rms_norm(sl->get(a, b), w, 1e-6f), b - a); };
        run_op(Op{"rms_norm_head", "x[1,16,M,256] w[256]", [f](int M) { return f(0, M); }, [f](int r) { return f(r, r + 1); }});
    }
    {
        auto sl = std::make_shared<Slices>(Slices{scores_all, 0, {}});
        auto f = [=](int a, int b) { return mx::softmax(sl->get(a, b), -1, true); };
        run_op(Op{"softmax_experts", "x[M,256] precise", [f](int M) { return f(0, M); }, [f](int r) { return f(r, r + 1); }});
        auto g = [=](int a, int b) {
            auto gates = mx::softmax(sl->get(a, b), -1, true);
            return mx::slice(mx::argpartition(gates, kExperts - kTopK, -1), {0, kExperts - kTopK}, {b - a, kExperts});
        };
        run_op(Op{"topk_expert_indices(u32)", "softmax+argpartition x[M,256] k=8", [g](int M) { return g(0, M); },
                  [g](int r) { return g(r, r + 1); }});
    }
    for (int dims : {64, 256}) {
        auto sl = std::make_shared<Slices>(Slices{rnd({1, kHq, kMaxM, kD}), 2, {}});
        const int off = 4096;
        auto f = [=](int a, int b, int o) { return rowify4(mx::fast::rope(sl->get(a, b), dims, false, 1.0e7f, 1.0f, o, std::nullopt), b - a); };
        run_op(Op{"rope", "q[1,16,M,256] dims=" + std::to_string(dims) + " offset=4096+r", [=](int M) { return f(0, M, off); },
                  [=](int r) { return f(r, r + 1, off + r); }});
    }
}

// ---- summary ---------------------------------------------------------------------------------
void summary() {
    std::printf("\nSUMMARY (= bitwise equal to M=1 rows, X(ulp)@row = first diverging row, '-' not run, 'n/a' unsupported)\n");
    std::printf("%-26s %-52s", "op", "shape");
    for (int M : kMs) std::printf(" %7d", M);
    std::printf("\n");
    for (const auto& r : g_rows) {
        std::printf("%-26s %-52s", r.op.c_str(), r.shape.c_str());
        for (int M : kMs) {
            char cell[32];
            auto it = r.res.find(M);
            if (r.unsup.count(M)) std::snprintf(cell, sizeof cell, "n/a");
            else if (it == r.res.end()) std::snprintf(cell, sizeof cell, "-");
            else if (it->second.eq) std::snprintf(cell, sizeof cell, "=");
            else std::snprintf(cell, sizeof cell, "X%lld@%d", (long long)it->second.max_ulp, it->second.first_row);
            std::printf(" %7s", cell);
        }
        std::printf("\n");
    }
    if (!g_costs.empty()) {
        std::printf("\nCOST (us per op instance, chained): M-row call vs M repeated M=1 calls\n");
        std::printf("%-26s %-52s %3s %10s %10s %7s\n", "op", "shape", "M", "M-row", "M x M=1", "ratio");
        for (const auto& c : g_costs)
            std::printf("%-26s %-52s %3d %10.1f %10.1f %7.2f\n", c.op.c_str(), c.shape.c_str(), c.M, c.t_mrow, c.t_m1rep,
                        c.t_m1rep / c.t_mrow);
    }
}

}  // namespace

int main(int argc, char** argv) {
    for (int i = 1; i < argc; ++i) {
        if (std::string(argv[i]) == "--smoke") g_smoke = true;
        if (std::string(argv[i]) == "--no-cost") g_cost = false;
    }
    const auto& info = mx::device_info(mx::Device::gpu);
    auto it = info.find("architecture");
    if (it != info.end())
        if (const auto* s = std::get_if<std::string>(&it->second)) g_arch = *s;
    std::printf("{\"schema\":\"rt-m1-row-invariance-v1\",\"smoke\":%s,\"arch\":\"%s\",\"mlx_version_numeric\":%d}\n",
                g_smoke ? "true" : "false", g_arch.c_str(),
#ifdef MLX_VERSION_NUMERIC
                int(MLX_VERSION_NUMERIC)
#else
                0
#endif
    );
    mx::random::seed(0x4D31ull);

    // Shared expert routing: scores for 32 tokens -> fixed top-8 indices (same rows used at every M).
    auto scores = rnd({kMaxM, kExperts});
    auto gates = mx::softmax(scores, -1, true);
    auto inds = mx::slice(mx::argpartition(gates, kExperts - kTopK, -1), {0, kExperts - kTopK}, {kMaxM, kExperts});
    inds.eval();

    // C first (cheap), then A, then B.
    elementwise_ops(scores);
    qmm_op(kH, kH, 16);
    qmm_op(kH, kInter, 16);
    qmm_op(kH, kExperts, 16);  // router gate
    qmm_op(kInter, kH, 16);    // shared-expert down
    if (!g_smoke) qmm_op(kH, kVocab, 4);  // lm_head
    moe_op("gather_qmm_up", kInter, kH, false, inds, 8);
    moe_op("gather_qmm_down", kH, kInter, true, inds, 8);
    for (int N : g_smoke ? std::vector<int>{1024} : std::vector<int>{1024, 8192, 32768}) {
        sdpa_op(N, 8);
        paged_ops(N, 8);
    }
    summary();
    return 0;
}
