// GPU gate for rt_paged_attention.metal against rt_attention_reference.cpp.
// Evidence label when it passes: COMPONENT-TESTED (one kernel, one GPU).
//
// Gates fixed before the first GPU run (2026-11-18):
//   G1  the kernel compiles offline with -Wall -Werror and fast-math disabled
//       (run_metal_tests.sh); this binary loads that metallib (RT_METALLIB).
//   G2  every output element: |gpu - cpu| <= 1e-5 * (1 + |cpu|), the same bound
//       test_attention.cpp uses against its dense double-precision oracle.
//   G3  the same dispatch twice gives bitwise-identical output.
//   G4  batch invariance on the GPU: a sequence's rows are bitwise identical
//       alone and inside a plan with other sequences before and after it.
//   Bitwise CPU == GPU is NOT a gate: FMA contraction and exp implementations
//   may legitimately differ between clang and the Metal compiler. The observed
//   maximum error is printed for every case.
#import <Foundation/Foundation.h>
#import <Metal/Metal.h>

#include "../rt_attention_reference.h"
#include "rt_test.h"

#include <algorithm>
#include <cmath>
#include <cstring>
#include <numeric>

namespace {

struct Params {  // must match RtPagedAttentionParams in rt_paged_attention.metal
    uint32_t seq_count, total_q, q_heads, kv_heads, head_dim, page_tokens, window;
    float scale;
    uint64_t page_floats;
    uint64_t layer_base;
};
static_assert(sizeof(Params) == 48, "Metal param struct layout");

uint64_t g_state = 0x9E3779B97F4A7C15ull;
float rnd() {
    g_state = g_state * 6364136223846793005ull + 1442695040888963407ull;
    return float((g_state >> 40) * (1.0 / 16777216.0)) * 2.0f - 1.0f;
}

struct SeqSpec { uint32_t context, query; };
struct Cfg {
    uint32_t q_heads = 4, kv_heads = 2, head_dim = 8, page_tokens = 4;
    uint32_t attention_layers = 1, layer = 0, window = 0;
    uint32_t other_kv_heads = 0, other_head_dim = 0;  // geometry of the other slots (0 = same)
};

id<MTLDevice> g_dev;
id<MTLComputePipelineState> g_pso;
id<MTLCommandQueue> g_queue;

bool init_metal() {
    const char* path = std::getenv("RT_METALLIB");
    if (!path) { std::fprintf(stderr, "RT_METALLIB not set\n"); return false; }
    g_dev = MTLCreateSystemDefaultDevice();
    if (!g_dev) { std::fprintf(stderr, "no Metal device\n"); return false; }
    NSError* err = nil;
    id<MTLLibrary> lib = [g_dev newLibraryWithURL:[NSURL fileURLWithPath:@(path)] error:&err];
    if (!lib) { std::fprintf(stderr, "load metallib: %s\n", err.description.UTF8String); return false; }
    id<MTLFunction> fn = [lib newFunctionWithName:@"rt_paged_varlen_attention"];
    if (!fn) { std::fprintf(stderr, "kernel not found\n"); return false; }
    g_pso = [g_dev newComputePipelineStateWithFunction:fn error:&err];
    if (!g_pso) { std::fprintf(stderr, "pipeline: %s\n", err.description.UTF8String); return false; }
    g_queue = [g_dev newCommandQueue];
    std::printf("device: %s, max threads/threadgroup %lu\n", g_dev.name.UTF8String,
                (unsigned long)g_pso.maxTotalThreadsPerThreadgroup);
    return true;
}

// One attention problem: pages in a pool, a plan, q. Sequences get shuffled,
// non-contiguous pages; K/V for every position < context + query is random.
rt::KvLayout make_layout(const Cfg& c) {
    rt::KvLayout L;
    L.page_tokens = c.page_tokens;
    uint64_t base = 0;
    for (uint32_t i = 0; i < c.attention_layers; ++i) {
        const uint32_t kvh = (i == c.layer || !c.other_kv_heads) ? c.kv_heads : c.other_kv_heads;
        const uint32_t hd = (i == c.layer || !c.other_head_dim) ? c.head_dim : c.other_head_dim;
        L.slots.push_back(rt::KvSlot{base, kvh, hd, i});
        L.layer_slot.push_back(int32_t(i));
        base += 2ull * c.page_tokens * kvh * hd;
    }
    return L;
}

struct Problem {
    Cfg cfg;
    rt::KvLayout L;
    rt::PagePool pool;
    rt::OwnedPlan plan;
    std::vector<float> q;
    std::vector<std::vector<rt_page_ref>> seq_pages;
    std::vector<std::vector<float>> seq_q;  // per sequence query rows

    Problem(const Cfg& c, const std::vector<SeqSpec>& seqs, uint32_t page_count)
        : cfg(c), L(make_layout(c)), pool(page_count, 0, L.page_floats()) {
        std::vector<rt_page_ref> all = pool.alloc(page_count);
        // deterministic shuffle so block tables are non-contiguous and out of order
        for (size_t i = all.size(); i > 1; --i) {
            g_state = g_state * 6364136223846793005ull + 1442695040888963407ull;
            std::swap(all[i - 1], all[(g_state >> 33) % i]);
        }
        size_t next = 0;
        const uint64_t qrow = uint64_t(c.q_heads) * c.head_dim;
        for (const SeqSpec& s : seqs) {
            const uint32_t span = s.context + s.query;
            const uint32_t blocks = (span + c.page_tokens - 1) / c.page_tokens;
            std::vector<rt_page_ref> pages(all.begin() + next, all.begin() + next + blocks);
            next += blocks;
            for (uint32_t t = 0; t < span; ++t) {
                float* base = pool.data(pages[t / c.page_tokens]);
                for (uint32_t kv = 0; kv < 2; ++kv)
                    for (uint32_t h = 0; h < c.kv_heads; ++h) {
                        float* dst = base + L.offset(c.layer, kv, t % c.page_tokens, h);
                        for (uint32_t d = 0; d < c.head_dim; ++d) dst[d] = rnd();
                    }
            }
            std::vector<float> qs(uint64_t(s.query) * qrow);
            for (float& x : qs) x = rnd();
            seq_pages.push_back(pages);
            seq_q.push_back(qs);
        }
    }

    // Build a plan over a subset of sequences (in the given order).
    void build(const std::vector<size_t>& order, const std::vector<SeqSpec>& seqs) {
        plan = rt::OwnedPlan{};
        plan.mode = RT_MODE_DETERMINISTIC;
        plan.cu_seqlens.push_back(0);
        q.clear();
        for (size_t idx : order) {
            const SeqSpec& s = seqs[idx];
            rt_seq_plan sp{};
            sp.seq_id = idx + 1;
            sp.query_len = s.query;
            sp.context_len = s.context;
            sp.first_position = s.context;
            sp.block_offset = uint32_t(plan.block_table.size());
            sp.block_count = uint32_t(seq_pages[idx].size());
            plan.seqs.push_back(sp);
            for (uint32_t r = 0; r < s.query; ++r) plan.tokens.push_back(1);
            plan.cu_seqlens.push_back(uint32_t(plan.tokens.size()));
            plan.block_table.insert(plan.block_table.end(), seq_pages[idx].begin(), seq_pages[idx].end());
            q.insert(q.end(), seq_q[idx].begin(), seq_q[idx].end());
        }
    }

    rt::AttentionParams params() const {
        rt::AttentionParams p;
        p.layout = L;
        p.slot = cfg.layer;
        p.q_heads = cfg.q_heads;
        p.window = cfg.window;
        p.scale = 1.0f / std::sqrt(float(cfg.head_dim));
        return p;
    }

    std::vector<float> cpu() const {
        std::vector<float> out(q.size());
        rt::paged_attention_reference(q.data(), out.data(), params(), plan, pool);
        return out;
    }

    std::vector<float> gpu() const {
        const uint32_t total_q = uint32_t(plan.tokens.size());
        Params P{uint32_t(plan.seqs.size()), total_q, cfg.q_heads, cfg.kv_heads, cfg.head_dim,
                 cfg.page_tokens, cfg.window, 1.0f / std::sqrt(float(cfg.head_dim)),
                 L.page_floats(), L.slots[cfg.layer].base};
        std::vector<float> pool_buf(uint64_t(pool.page_count()) * L.page_floats(), 0.0f);
        for (const auto& pages : seq_pages)
            for (rt_page_ref r : pages)
                std::memcpy(&pool_buf[uint64_t(r.index) * L.page_floats()], pool.data(r),
                            L.page_floats() * sizeof(float));
        std::vector<uint32_t> table, ctx, boff;
        for (rt_page_ref r : plan.block_table) table.push_back(r.index);
        for (const auto& s : plan.seqs) { ctx.push_back(s.context_len); boff.push_back(s.block_offset); }

        auto buf = [&](const void* data, size_t bytes) {
            return [g_dev newBufferWithBytes:data length:std::max<size_t>(bytes, 4)
                                     options:MTLResourceStorageModeShared];
        };
        id<MTLBuffer> bq = buf(q.data(), q.size() * 4);
        id<MTLBuffer> bout = [g_dev newBufferWithLength:std::max<size_t>(q.size() * 4, 4)
                                                options:MTLResourceStorageModeShared];
        id<MTLBuffer> bpool = buf(pool_buf.data(), pool_buf.size() * 4);
        id<MTLBuffer> btab = buf(table.data(), table.size() * 4);
        id<MTLBuffer> bcu = buf(plan.cu_seqlens.data(), plan.cu_seqlens.size() * 4);
        id<MTLBuffer> bctx = buf(ctx.data(), ctx.size() * 4);
        id<MTLBuffer> boffb = buf(boff.data(), boff.size() * 4);

        id<MTLCommandBuffer> cb = [g_queue commandBuffer];
        id<MTLComputeCommandEncoder> enc = [cb computeCommandEncoder];
        [enc setComputePipelineState:g_pso];
        [enc setBuffer:bq offset:0 atIndex:0];
        [enc setBuffer:bout offset:0 atIndex:1];
        [enc setBuffer:bpool offset:0 atIndex:2];
        [enc setBuffer:btab offset:0 atIndex:3];
        [enc setBuffer:bcu offset:0 atIndex:4];
        [enc setBuffer:bctx offset:0 atIndex:5];
        [enc setBuffer:boffb offset:0 atIndex:6];
        [enc setBytes:&P length:sizeof(P) atIndex:7];
        [enc dispatchThreadgroups:MTLSizeMake(total_q, cfg.q_heads, 1)
            threadsPerThreadgroup:MTLSizeMake(cfg.head_dim, 1, 1)];
        [enc endEncoding];
        [cb commit];
        [cb waitUntilCompleted];
        if (cb.status != MTLCommandBufferStatusCompleted)
            rt::fail(RT_INTERNAL, "GPU command buffer failed");
        std::vector<float> out(q.size());
        std::memcpy(out.data(), bout.contents, q.size() * 4);
        return out;
    }
};

double g_worst = 0.0;

void gate_case(const char* name, Cfg cfg, std::vector<SeqSpec> seqs) {
    uint32_t pages = 0;
    for (auto& s : seqs) pages += (s.context + s.query + cfg.page_tokens - 1) / cfg.page_tokens;
    Problem pr(cfg, seqs, pages + 3);
    std::vector<size_t> order(seqs.size());
    std::iota(order.begin(), order.end(), 0);
    pr.build(order, seqs);
    const auto c = pr.cpu();
    const auto g1 = pr.gpu();
    const auto g2 = pr.gpu();
    double worst = 0.0, worst_ratio = 0.0;
    for (size_t i = 0; i < c.size(); ++i) {
        const double e = std::fabs(double(g1[i]) - c[i]);
        worst = std::max(worst, e);
        worst_ratio = std::max(worst_ratio, e / (1e-5 * (1.0 + std::fabs(c[i]))));
    }
    g_worst = std::max(g_worst, worst);
    std::printf("  %-28s rows %zu  max|gpu-cpu| %.3g  (%.2f of bound)\n", name,
                c.size() / cfg.head_dim, worst, worst_ratio);
    CHECK(worst_ratio <= 1.0);                                       // G2
    CHECK(std::memcmp(g1.data(), g2.data(), g1.size() * 4) == 0);    // G3
}

}  // namespace

RT_TEST(g1_metal_library_loads) { CHECK(g_pso != nil); }

RT_TEST(g2_g3_single_prefill) { gate_case("single prefill", Cfg{}, {{0, 13}}); }
RT_TEST(g2_g3_decode_with_context) { gate_case("decode ctx 37", Cfg{}, {{37, 1}}); }
RT_TEST(g2_g3_three_varlen_sequences) { gate_case("3 varlen seqs", Cfg{}, {{0, 5}, {9, 3}, {2, 1}}); }
RT_TEST(g2_g3_gqa_ratios) {
    for (uint32_t kvh : {4u, 2u, 1u}) {
        Cfg c; c.q_heads = 4; c.kv_heads = kvh;
        gate_case(kvh == 4 ? "GQA 1" : kvh == 2 ? "GQA 2" : "GQA 4", c, {{6, 4}, {0, 7}});
    }
}
RT_TEST(g2_g3_sliding_window) {
    for (uint32_t w : {1u, 5u, 64u}) {
        Cfg c; c.window = w;
        gate_case(w == 1 ? "window 1" : w == 5 ? "window 5" : "window 64", c, {{20, 6}, {3, 2}});
    }
}
RT_TEST(g2_g3_page_tokens_1_and_16) {
    Cfg a; a.page_tokens = 1; gate_case("page_tokens 1", a, {{7, 3}});
    Cfg b; b.page_tokens = 16; gate_case("page_tokens 16", b, {{30, 5}, {0, 17}});
}
RT_TEST(g2_g3_layer_offset) {
    Cfg c; c.attention_layers = 3; c.layer = 2; gate_case("layer 2 of 3", c, {{11, 4}});
}
RT_TEST(g2_g3_abi_v2_heterogeneous_slots) {
    // Gemma-4-like page: slots with other geometry before and after this layer.
    Cfg c; c.q_heads = 8; c.kv_heads = 2; c.head_dim = 64; c.page_tokens = 16;
    c.attention_layers = 3; c.layer = 1; c.other_kv_heads = 1; c.other_head_dim = 256;
    gate_case("v2 mixed slots, middle", c, {{40, 3}, {0, 21}});
}

RT_TEST(g2_g3_qwen_like_head_dim_256_long_context) {
    Cfg c; c.q_heads = 16; c.kv_heads = 2; c.head_dim = 256; c.page_tokens = 16;
    gate_case("Qwen3.6 dims, ctx 1000", c, {{1000, 1}, {0, 24}, {300, 8}});
}

RT_TEST(g4_gpu_batch_invariance_bitwise) {
    for (uint32_t w : {0u, 7u}) {
        Cfg c; c.window = w; c.q_heads = 8; c.kv_heads = 2; c.head_dim = 32;
        std::vector<SeqSpec> seqs = {{12, 5}, {40, 3}, {0, 9}};  // B, A, C
        uint32_t pages = 0;
        for (auto& s : seqs) pages += (s.context + s.query + c.page_tokens - 1) / c.page_tokens;
        Problem pr(c, seqs, pages);
        pr.build({1}, seqs);
        const auto alone = pr.gpu();
        pr.build({0, 1, 2}, seqs);
        const auto batched = pr.gpu();
        const size_t row = size_t(c.q_heads) * c.head_dim;
        const size_t a_first = size_t(seqs[0].query) * row;
        CHECK(std::memcmp(alone.data(), batched.data() + a_first, alone.size() * 4) == 0);
    }
}

int main() {
    @autoreleasepool {
        if (!init_metal()) return 2;
        const int rc = rt_test::run_all();
        std::printf("worst max|gpu-cpu| over all cases: %.3g\n", g_worst);
        return rc;
    }
}
