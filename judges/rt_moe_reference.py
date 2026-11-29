#!/usr/bin/env python3
"""Reference R1 for docs/RT_MOE_E2E_DESIGN.md section 4 (offline judge only).

mlx-lm loads the checkpoint, every floating parameter is cast to float32, and
for each frozen prompt it records (a) the last-position logits of a single
full-prompt forward and (b) 32 greedy tokens with its own KV cache, plus the
top-2 logit margin at each greedy step.

Usage (inside the mlx-lm venv named in the preregistration):
  python3 judges/rt_moe_reference.py <checkpoint_dir> evidence/rt-moe-e2e
Reads  <evidence>/prompts.json (written by `rt_moe_gates tokenize`).
Writes <evidence>/r1/<id>.logits.f32 (little-endian float32, vocab entries)
       <evidence>/r1/reference.json
"""
import hashlib
import importlib.metadata as md
import json
import pathlib
import struct
import sys
import time

import mlx.core as mx
from mlx_lm import load
from mlx_lm.models.cache import make_prompt_cache

GREEDY_STEPS = 32


def f32_bytes(a: mx.array) -> bytes:
    vals = a.astype(mx.float32).tolist()
    return struct.pack("<%df" % len(vals), *vals)


def main() -> None:
    ckpt, ev = sys.argv[1], pathlib.Path(sys.argv[2])
    prompts = json.loads((ev / "prompts.json").read_text())
    out_dir = ev / "r1"
    out_dir.mkdir(parents=True, exist_ok=True)
    t0 = time.time()
    model, _ = load(ckpt)
    model.set_dtype(mx.float32)
    load_s = time.time() - t0
    results = []
    for p in prompts["prompts"]:
        ids = p["ids"]
        logits = model(mx.array([ids]))[0, -1].astype(mx.float32)
        mx.eval(logits)
        raw = f32_bytes(logits)
        (out_dir / f"{p['id']}.logits.f32").write_bytes(raw)

        # Chunk-7 variability: one-shot vs 7-token chunked prefill
        cache_c = make_prompt_cache(model)
        lg_c = None
        for i in range(0, len(ids), 7):
            chunk = ids[i:i+7]
            lg_c = model(mx.array([chunk]), cache=cache_c)[0, -1].astype(mx.float32)
            mx.eval(lg_c)
        diff = mx.array(lg_c) - logits
        chunk7_nrmse = float(mx.sqrt(mx.sum(diff * diff)).item() / (mx.sqrt(mx.sum(logits * logits)).item() + 1e-12))

        cache = make_prompt_cache(model)
        lg = model(mx.array([ids]), cache=cache)[0, -1].astype(mx.float32)
        tokens, margins = [], []
        for _ in range(GREEDY_STEPS):
            top2 = mx.sort(lg)[-2:]
            t = int(mx.argmax(lg).item())
            tokens.append(t)
            margins.append(float((top2[1] - top2[0]).item()))
            lg = model(mx.array([[t]]), cache=cache)[0, -1].astype(mx.float32)
        results.append({
            "id": p["id"],
            "prompt_len": len(ids),
            "logits_sha256": hashlib.sha256(raw).hexdigest(),
            "argmax": int(mx.argmax(logits).item()),
            "greedy_tokens": tokens,
            "greedy_top2_margins": margins,
            "chunk7_nrmse": chunk7_nrmse,
        })
        print(p["id"], len(ids), "argmax", results[-1]["argmax"], "greedy", tokens[:8], flush=True)
    (out_dir / "reference.json").write_text(json.dumps({
        "reference": "R1",
        "mlx_lm": md.version("mlx-lm"),
        "mlx": md.version("mlx"),
        "python": sys.version.split()[0],
        "checkpoint": ckpt,
        "prompts_sha256": prompts["ids_sha256"],
        "activation_dtype": "float32 (model.set_dtype(mx.float32))",
        "load_seconds": load_s,
        "results": results,
    }, indent=1) + "\n")


if __name__ == "__main__":
    main()
