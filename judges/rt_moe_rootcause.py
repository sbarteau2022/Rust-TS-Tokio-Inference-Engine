#!/usr/bin/env python3
"""Root-cause diagnostic for the G1a/G2 failures in docs/RT_MOE_E2E_DESIGN.md
(failure ledger F1). Not a gate. Runs only the reference R1 (mlx-lm, float32).

Question: how far do R1's OWN last-position logits move between numerically
different but mathematically equal paths (one-shot prefill vs 7-token chunked
prefill with its KV cache), and do MoE top-k expert selections flip between
those paths?

Usage: python3 -I judges/rt_moe_rootcause.py <checkpoint_dir> evidence/rt-moe-e2e
Writes <evidence>/rootcause.json
"""
import json
import math
import pathlib
import sys

import mlx.core as mx
from mlx_lm import load
from mlx_lm.models import qwen3_next
from mlx_lm.models.cache import make_prompt_cache

ROUTES = []  # per MoE call: (layer_call_index, inds[L, k] as sorted lists, gates[L, E] top-(k+1) gap)


def patch_router():
    orig = qwen3_next.Qwen3NextSparseMoeBlock.__call__

    def wrapped(self, x):
        gates = mx.softmax(self.gate(x), axis=-1, precise=True)
        k = self.top_k
        inds = mx.argpartition(gates, kth=-k, axis=-1)[..., -k:]
        srt = mx.sort(gates, axis=-1)
        gap = srt[..., -k] - srt[..., -k - 1]  # k-th minus (k+1)-th probability
        mx.eval(inds, gap)
        ROUTES.append((sorted_sets(inds), gap.reshape(-1).tolist()))
        return orig(self, x)

    qwen3_next.Qwen3NextSparseMoeBlock.__call__ = wrapped


def sorted_sets(inds):
    flat = inds.reshape(-1, inds.shape[-1]).tolist()
    return [tuple(sorted(r)) for r in flat]


def nrmse(a, b):
    d = mx.sqrt(mx.sum((a - b) ** 2)).item()
    r = mx.sqrt(mx.sum(b ** 2)).item()
    return d / max(r, 1e-30)


def run(model, ids, chunk):
    """Returns last-position logits and per-layer routing for every prompt token."""
    ROUTES.clear()
    if chunk is None:
        logits = model(mx.array([ids]))[0, -1]
    else:
        cache = make_prompt_cache(model)
        for s in range(0, len(ids), chunk):
            logits = model(mx.array([ids[s:s + chunk]]), cache=cache)[0, -1]
    mx.eval(logits)
    n_layers = len(model.language_model.model.layers)
    # Reassemble per layer: calls come in layer order per forward call.
    per_layer = [[] for _ in range(n_layers)]
    gaps = [[] for _ in range(n_layers)]
    for i, (sets, gap) in enumerate(ROUTES):
        per_layer[i % n_layers].extend(sets)
        gaps[i % n_layers].extend(gap)
    return logits.astype(mx.float32), per_layer, gaps


def main():
    ckpt, ev = sys.argv[1], pathlib.Path(sys.argv[2])
    prompts = {p["id"]: p["ids"] for p in json.loads((ev / "prompts.json").read_text())["prompts"]}
    patch_router()
    model, _ = load(ckpt)
    model.set_dtype(mx.float32)
    out = {"reference": "R1 (mlx-lm, float32)", "prompts": []}
    for pid in ["P1", "P2", "P3", "P5", "P7", "P8"]:
        ids = prompts[pid]
        one, r_one, g_one = run(model, ids, None)
        ch7, r_ch7, _ = run(model, ids, 7)
        flips = sum(1 for la, lb in zip(r_one, r_ch7) for a, b in zip(la, lb) if a != b)
        total = sum(len(la) for la in r_one)
        all_gaps = [g for layer in g_one for g in layer]
        min_gap = min(all_gaps)
        tiny = sum(1 for g in all_gaps if g < 1e-5)
        rec = {"id": pid, "len": len(ids), "r1_internal_nrmse_chunk7_vs_oneshot": nrmse(ch7, one),
               "top1_same": int(mx.argmax(one).item()) == int(mx.argmax(ch7).item()),
               "router_set_flips": flips, "router_decisions": total,
               "min_kth_gap": min_gap, "kth_gaps_below_1e-5": tiny}
        # Same stored logits R1 wrote for G1a: confirm the one-shot path is the same.
        stored = (ev / "r1" / f"{pid}.logits.f32").read_bytes()
        rec["stored_r1_bitwise_equal"] = bytes(memoryview(one)) == stored if hasattr(one, "__buffer__") else None
        out["prompts"].append(rec)
        print(json.dumps(rec), flush=True)
    (ev / "rootcause.json").write_text(json.dumps(out, indent=1) + "\n")


if __name__ == "__main__":
    main()
