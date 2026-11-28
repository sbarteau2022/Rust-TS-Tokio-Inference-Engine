// Generation-tagged recurrent-state snapshot slots. PROPOSED.
// Implements rt_snapshot_store.h with the PagePool generation rule:
// alloc() bumps and hands out the generation; free() bumps again; a slot whose
// next hand-out would wrap to 0 is retired permanently.
#include "rt_snapshot_store.h"

#include <algorithm>
#include <limits>
#include <unordered_map>
#include <unordered_set>

namespace rt {
namespace {

constexpr uint32_t kGenMax = std::numeric_limits<uint32_t>::max();

std::string snap_name(const char* what, rt_snapshot_ref s) {
    return std::string(what) + " snapshot {index " + std::to_string(s.index) + ", generation " +
           std::to_string(s.generation) + "}";
}

std::string at(uint32_t i) { return "snaps[" + std::to_string(i) + "]: "; }

}  // namespace

SnapshotStore::SnapshotStore(uint32_t count, uint64_t floats_per_snapshot)
    : floats_(floats_per_snapshot), slots_(count) {
#ifdef RT_HAVE_MLX_EXECUTOR
    if (count > 0 && floats_per_snapshot > 0) {
        device_pool_ = mlx::core::zeros({int(count), int(floats_per_snapshot)}, mlx::core::float32, mlx::core::Device::gpu);
        mlx::core::eval(device_pool_);
        mlx::core::synchronize(mlx::core::default_stream(mlx::core::Device::gpu));
    }
#endif
}

SnapshotStore::Slot& SnapshotStore::checked(rt_snapshot_ref snap) {
    return const_cast<Slot&>(static_cast<const SnapshotStore*>(this)->checked(snap));
}

const SnapshotStore::Slot& SnapshotStore::checked(rt_snapshot_ref snap) const {
    if (snap.generation == 0 || snap.index >= slots_.size()) {
        fail(RT_STALE_REF, snap_name("unknown", snap));
    }
    const Slot& s = slots_[snap.index];
    if (!s.allocated || s.generation != snap.generation) {
        fail(RT_STALE_REF, snap_name("stale", snap) + " (slot generation " +
                               std::to_string(s.generation) + ")");
    }
    return s;
}

std::vector<rt_snapshot_ref> SnapshotStore::alloc(uint32_t count) {
    // Check before reserving: `count` is caller-controlled (up to 2^32 - 1).
    if (count > free_count()) {
        fail(RT_OUT_OF_PAGES, "snapshot alloc: count " + std::to_string(count) +
                                  " > free snapshots " + std::to_string(free_count()));
    }
    std::vector<rt_snapshot_ref> out;
    out.reserve(count);
    for (uint32_t i = 0; i < slots_.size() && out.size() < count; ++i) {
        Slot& s = slots_[i];
        if (s.allocated || s.retired) continue;
        ++s.generation;  // never wraps: free() retires at kGenMax
        s.allocated = true;
#ifdef RT_HAVE_MLX_EXECUTOR
        if (floats_ > 0) {
            std::fill_n(device_pool_.data<float>() + uint64_t(i) * floats_, floats_, 0.0f);
        }
#else
        s.data.assign(floats_, 0.0f);
#endif
        out.push_back({i, s.generation});
    }
    return out;
}

void SnapshotStore::free(const rt_snapshot_ref* snaps, uint32_t count) {
    if (count == 0) return;
    if (snaps == nullptr) {
        fail(RT_INVALID_ARGUMENT, "snapshot free: snaps is NULL with count " + std::to_string(count));
    }
    std::unordered_set<uint32_t> seen;
    for (uint32_t i = 0; i < count; ++i) {
        const Slot* s = nullptr;
        try {
            s = &checked(snaps[i]);
        } catch (const Failure& f) {
            fail(f.status, at(i) + f.what());
        }
        if (s->pins > 0) fail(RT_BUSY, at(i) + snap_name("pinned", snaps[i]));
        if (!seen.insert(snaps[i].index).second) {
            fail(RT_INVALID_ARGUMENT, at(i) + snap_name("duplicate", snaps[i]));
        }
    }
    for (uint32_t i = 0; i < count; ++i) {
        Slot& s = slots_[snaps[i].index];
        s.allocated = false;
        if (s.generation == kGenMax) {
            s.retired = true;
        } else if (++s.generation == kGenMax) {
            s.retired = true;
        }
#ifndef RT_HAVE_MLX_EXECUTOR
        if (s.retired) std::vector<float>().swap(s.data);
#endif
    }
}

void SnapshotStore::check(rt_snapshot_ref snap) const { (void)checked(snap); }

void SnapshotStore::pin(const std::vector<rt_snapshot_ref>& snaps) {
    std::unordered_map<uint32_t, uint32_t> adds;
    for (uint32_t i = 0; i < snaps.size(); ++i) {
        try {
            (void)checked(snaps[i]);
        } catch (const Failure& f) {
            fail(f.status, "pin " + at(i) + f.what());
        }
        ++adds[snaps[i].index];
    }
    for (const auto& [index, n] : adds) {
        if (slots_[index].pins > kGenMax - n) {
            fail(RT_INTERNAL, "pin: pin count overflow on snapshot " + std::to_string(index));
        }
    }
    for (const auto& [index, n] : adds) slots_[index].pins += n;
}

void SnapshotStore::unpin(const std::vector<rt_snapshot_ref>& snaps) {
    std::unordered_map<uint32_t, uint32_t> subs;
    for (uint32_t i = 0; i < snaps.size(); ++i) {
        try {
            (void)checked(snaps[i]);
        } catch (const Failure& f) {
            fail(f.status, "unpin " + at(i) + f.what());
        }
        ++subs[snaps[i].index];
    }
    for (const auto& [index, n] : subs) {
        if (slots_[index].pins < n) {
            fail(RT_INVALID_ARGUMENT, "unpin: snapshot " + std::to_string(index) + " has " +
                                          std::to_string(slots_[index].pins) + " pins, unpinning " +
                                          std::to_string(n));
        }
    }
    for (const auto& [index, n] : subs) slots_[index].pins -= n;
}

void SnapshotStore::check_unpinned(rt_snapshot_ref snap) const {
    if (checked(snap).pins > 0) fail(RT_BUSY, snap_name("pinned", snap));
}

float* SnapshotStore::data(rt_snapshot_ref snap) {
#ifdef RT_HAVE_MLX_EXECUTOR
    (void)checked(snap);
    return floats_ ? (device_pool_.data<float>() + uint64_t(snap.index) * floats_) : nullptr;
#else
    return checked(snap).data.data();
#endif
}
const float* SnapshotStore::data(rt_snapshot_ref snap) const {
#ifdef RT_HAVE_MLX_EXECUTOR
    (void)checked(snap);
    return floats_ ? (device_pool_.data<float>() + uint64_t(snap.index) * floats_) : nullptr;
#else
    return checked(snap).data.data();
#endif
}

uint64_t SnapshotStore::floats_per_snapshot() const { return floats_; }
uint32_t SnapshotStore::count() const { return uint32_t(slots_.size()); }
uint32_t SnapshotStore::free_count() const {
    return uint32_t(std::count_if(slots_.begin(), slots_.end(),
                                  [](const Slot& s) { return !s.allocated && !s.retired; }));
}

#ifdef RT_TESTING
void SnapshotStore::debug_set_generation(uint32_t index, uint32_t generation) {
    if (index >= slots_.size() || slots_[index].allocated || slots_[index].retired)
        fail(RT_INVALID_ARGUMENT, "debug_set_generation: slot must exist and be free");
    slots_[index].generation = generation;
}
#endif

}  // namespace rt
