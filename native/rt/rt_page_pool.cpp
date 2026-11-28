// Generation-tagged KV page pool with host spill slots. PROPOSED.
// Implements rt_page_pool.h. Not thread-safe; the engine mutex guards calls.
#include "rt_page_pool.h"

#include <algorithm>
#include <limits>
#include <unordered_map>
#include <unordered_set>

namespace rt {
namespace {

constexpr uint32_t kGenMax = std::numeric_limits<uint32_t>::max();

std::string page_name(const char* what, rt_page_ref p) {
    return std::string(what) + " page {index " + std::to_string(p.index) + ", generation " +
           std::to_string(p.generation) + "}";
}

std::string at(uint32_t i) { return "pages[" + std::to_string(i) + "]: "; }

// Second bump of the generation rule (free / spill / host restore). Leaves the
// slot retired when the next hand-out would wrap the generation to 0.
template <typename SlotT>
void bump_on_release(SlotT& s) {
    if (s.generation == kGenMax) {
        s.retired = true;
        return;
    }
    ++s.generation;
    if (s.generation == kGenMax) s.retired = true;
}

}  // namespace

PagePool::PagePool(uint32_t page_count, uint32_t host_slots, uint64_t page_floats)
    : page_floats_(page_floats), slots_(page_count), host_(host_slots) {
#ifdef RT_HAVE_MLX_EXECUTOR
    if (page_count > 0 && page_floats > 0) {
        device_pool_ = mlx::core::zeros({int(page_count), int(page_floats)}, mlx::core::float32, mlx::core::Device::gpu);
        mlx::core::eval(device_pool_);
        mlx::core::synchronize(mlx::core::default_stream(mlx::core::Device::gpu));
    }
#endif
}

PagePool::Slot& PagePool::checked(rt_page_ref page) {
    return const_cast<Slot&>(static_cast<const PagePool*>(this)->checked(page));
}

const PagePool::Slot& PagePool::checked(rt_page_ref page) const {
    if (page.generation == 0 || page.index >= slots_.size()) {
        fail(RT_STALE_REF, page_name("unknown", page));
    }
    const Slot& s = slots_[page.index];
    if (!s.allocated || s.generation != page.generation) {
        fail(RT_STALE_REF, page_name("stale", page) + " (slot generation " +
                               std::to_string(s.generation) + ")");
    }
    return s;
}

std::vector<rt_page_ref> PagePool::alloc(uint32_t count) {
    // Check before reserving: `count` is caller-controlled (up to 2^32 - 1).
    if (count > free_count()) {
        fail(RT_OUT_OF_PAGES, "alloc: count " + std::to_string(count) + " > free pages " +
                                  std::to_string(free_count()));
    }
    std::vector<rt_page_ref> out;
    out.reserve(count);
    for (uint32_t i = 0; i < slots_.size() && out.size() < count; ++i) {
        Slot& s = slots_[i];
        if (s.allocated || s.retired) continue;
        ++s.generation;  // never wraps: bump_on_release retires at kGenMax
        s.allocated = true;
#ifdef RT_HAVE_MLX_EXECUTOR
        if (page_floats_ > 0) {
            std::fill_n(device_pool_.data<float>() + uint64_t(i) * page_floats_, page_floats_, 0.0f);
        }
#else
        s.data.assign(page_floats_, 0.0f);
#endif
        out.push_back({i, s.generation});
    }
    return out;
}

void PagePool::free(const rt_page_ref* pages, uint32_t count) {
    if (count == 0) return;
    if (pages == nullptr) fail(RT_INVALID_ARGUMENT, "free: pages is NULL with count " + std::to_string(count));
    std::unordered_set<uint32_t> seen;
    for (uint32_t i = 0; i < count; ++i) {
        const Slot* s = nullptr;
        try {
            s = &checked(pages[i]);
        } catch (const Failure& f) {
            fail(f.status, at(i) + f.what());
        }
        if (s->pins > 0) fail(RT_BUSY, at(i) + page_name("pinned", pages[i]));
        if (!seen.insert(pages[i].index).second) {
            fail(RT_INVALID_ARGUMENT, at(i) + page_name("duplicate", pages[i]));
        }
    }
    for (uint32_t i = 0; i < count; ++i) {
        Slot& s = slots_[pages[i].index];
        s.allocated = false;
        bump_on_release(s);
#ifndef RT_HAVE_MLX_EXECUTOR
        if (s.retired) std::vector<float>().swap(s.data);
#endif
    }
}

void PagePool::copy(rt_page_ref src, rt_page_ref dst) {
    Slot* sp = nullptr;
    Slot* dp = nullptr;
    try {
        sp = &checked(src);
    } catch (const Failure& f) {
        fail(f.status, std::string("copy src: ") + f.what());
    }
    try {
        dp = &checked(dst);
    } catch (const Failure& f) {
        fail(f.status, std::string("copy dst: ") + f.what());
    }
    if (src.index == dst.index) fail(RT_INVALID_ARGUMENT, "copy: src == dst (" + page_name("", src) + ")");
    if (sp->pins > 0) fail(RT_BUSY, "copy src: " + page_name("pinned", src));
    if (dp->pins > 0) fail(RT_BUSY, "copy dst: " + page_name("pinned", dst));
#ifdef RT_HAVE_MLX_EXECUTOR
    if (page_floats_ > 0) {
        float* base = device_pool_.data<float>();
        std::copy_n(base + uint64_t(src.index) * page_floats_, page_floats_, base + uint64_t(dst.index) * page_floats_);
    }
#else
    std::copy(sp->data.begin(), sp->data.end(), dp->data.begin());
#endif
}

rt_host_ref PagePool::spill(rt_page_ref page) {
    Slot* sp = nullptr;
    try {
        sp = &checked(page);
    } catch (const Failure& f) {
        fail(f.status, std::string("spill: ") + f.what());
    }
    if (sp->pins > 0) fail(RT_BUSY, "spill: " + page_name("pinned", page));
    uint32_t h = 0;
    for (; h < host_.size(); ++h) {
        if (!host_[h].used && !host_[h].retired) break;
    }
    if (h == host_.size()) fail(RT_OUT_OF_PAGES, "spill: no free host slot");

    HostSlot& hs = host_[h];
    ++hs.generation;  // never wraps: bump_on_release retires at kGenMax
    hs.used = true;
#ifdef RT_HAVE_MLX_EXECUTOR
    if (page_floats_ > 0) {
        const float* p = device_pool_.data<float>() + uint64_t(page.index) * page_floats_;
        hs.data.assign(p, p + page_floats_);
    } else {
        hs.data.clear();
    }
#else
    hs.data = std::move(sp->data);
    sp->data.clear();
#endif
    sp->allocated = false;
    bump_on_release(*sp);
    return {h, hs.generation};
}

rt_page_ref PagePool::restore(rt_host_ref host) {
    if (host.generation == 0 || host.slot >= host_.size() || !host_[host.slot].used ||
        host_[host.slot].generation != host.generation) {
        fail(RT_STALE_REF, "restore: stale host ref {slot " + std::to_string(host.slot) +
                               ", generation " + std::to_string(host.generation) + "}");
    }
    uint32_t i = 0;
    for (; i < slots_.size(); ++i) {
        if (!slots_[i].allocated && !slots_[i].retired) break;
    }
    if (i == slots_.size()) fail(RT_OUT_OF_PAGES, "restore: no free device page");

    HostSlot& hs = host_[host.slot];
    Slot& s = slots_[i];
    ++s.generation;
    s.allocated = true;
#ifdef RT_HAVE_MLX_EXECUTOR
    if (page_floats_ > 0) {
        std::copy_n(hs.data.data(), page_floats_, device_pool_.data<float>() + uint64_t(i) * page_floats_);
    }
    hs.data.clear();
#else
    s.data = std::move(hs.data);
    hs.data.clear();
#endif
    hs.used = false;
    bump_on_release(hs);
    return {i, s.generation};
}

void PagePool::check(rt_page_ref page) const { (void)checked(page); }

void PagePool::pin(const std::vector<rt_page_ref>& pages) {
    std::unordered_map<uint32_t, uint32_t> adds;
    for (uint32_t i = 0; i < pages.size(); ++i) {
        try {
            (void)checked(pages[i]);
        } catch (const Failure& f) {
            fail(f.status, "pin " + at(i) + f.what());
        }
        ++adds[pages[i].index];
    }
    for (const auto& [index, n] : adds) {
        if (slots_[index].pins > kGenMax - n) {
            fail(RT_INTERNAL, "pin: pin count overflow on page " + std::to_string(index));
        }
    }
    for (const auto& [index, n] : adds) slots_[index].pins += n;
}

void PagePool::unpin(const std::vector<rt_page_ref>& pages) {
    std::unordered_map<uint32_t, uint32_t> subs;
    for (uint32_t i = 0; i < pages.size(); ++i) {
        try {
            (void)checked(pages[i]);
        } catch (const Failure& f) {
            fail(f.status, "unpin " + at(i) + f.what());
        }
        ++subs[pages[i].index];
    }
    for (const auto& [index, n] : subs) {
        if (slots_[index].pins < n) {
            fail(RT_INVALID_ARGUMENT, "unpin: page " + std::to_string(index) + " has " +
                                          std::to_string(slots_[index].pins) + " pins, unpinning " +
                                          std::to_string(n));
        }
    }
    for (const auto& [index, n] : subs) slots_[index].pins -= n;
}

void PagePool::check_unpinned(rt_page_ref page) const {
    if (checked(page).pins > 0) fail(RT_BUSY, page_name("pinned", page));
}

float* PagePool::data(rt_page_ref page) {
#ifdef RT_HAVE_MLX_EXECUTOR
    (void)checked(page);
    return page_floats_ ? (device_pool_.data<float>() + uint64_t(page.index) * page_floats_) : nullptr;
#else
    return checked(page).data.data();
#endif
}
const float* PagePool::data(rt_page_ref page) const {
#ifdef RT_HAVE_MLX_EXECUTOR
    (void)checked(page);
    return page_floats_ ? (device_pool_.data<float>() + uint64_t(page.index) * page_floats_) : nullptr;
#else
    return checked(page).data.data();
#endif
}

uint64_t PagePool::page_floats() const { return page_floats_; }
uint32_t PagePool::page_count() const { return uint32_t(slots_.size()); }

uint32_t PagePool::free_count() const {
    return uint32_t(std::count_if(slots_.begin(), slots_.end(),
                                  [](const Slot& s) { return !s.allocated && !s.retired; }));
}
uint32_t PagePool::used_count() const {
    return uint32_t(std::count_if(slots_.begin(), slots_.end(), [](const Slot& s) { return s.allocated; }));
}
uint32_t PagePool::pinned_count() const {
    return uint32_t(std::count_if(slots_.begin(), slots_.end(), [](const Slot& s) { return s.pins > 0; }));
}
uint32_t PagePool::host_free_count() const {
    return uint32_t(std::count_if(host_.begin(), host_.end(),
                                  [](const HostSlot& h) { return !h.used && !h.retired; }));
}

#ifdef RT_TESTING
void PagePool::debug_set_generation(uint32_t index, uint32_t generation) {
    if (index >= slots_.size() || slots_[index].allocated || slots_[index].retired)
        fail(RT_INVALID_ARGUMENT, "debug_set_generation: slot must exist and be free");
    slots_[index].generation = generation;
}

void PagePool::debug_set_host_generation(uint32_t slot, uint32_t generation) {
    if (slot >= host_.size() || host_[slot].used || host_[slot].retired)
        fail(RT_INVALID_ARGUMENT, "debug_set_host_generation: slot must exist and be free");
    host_[slot].generation = generation;
}
#endif

}  // namespace rt
