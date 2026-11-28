#!/usr/bin/env python3
"""Root-cause step 2 for failure ledger F1 (not a gate).

R1 uses mlx-lm's own gated-delta Metal kernel; M1 uses MLX's
mx.fast.gated_delta_update. This re-runs R1 one-shot with mlx-lm's
gated_delta_update swapped for a wrapper around mx.fast.gated_delta_update
(same compute_g / sigmoid(beta) / zero initial state) -> "R1-fastGDN", and
compares M1 (evidence/rt-moe-e2e/m1/*.logits.f32 from `rt_moe_gates dump`)
against both R1 and R1-fastGDN.

If M1 vs R1-fastGDN collapses to the R1 internal-variability level, the G1a
gap is the kernel's numeric path amplified by MoE routing near-ties, not a
formula defect in M1.

Usage: python3 -I judges/rt_moe_rootcause_kernel.py <checkpoint_dir> evidence/rt-moe-e2e
"""
import json
import pathlib
import struct
import sys

import mlx.core as mx
from mlx_lm import load
from mlx_lm.models import gated_delta, qwen3_5


def fast_gdu(q, k, v, a, b, A_log, dt_bias, state=None, mask=None, *, use_kernel=True, lower_bound=None,
             allow_neg_eigval=False):
    assert lower_bound is None and not allow_neg_eigval
    beta = mx.sigmoid(b)
    g = gated_delta.compute_g(A_log, a, dt_bias)
    if state is None:
        B, _, _, Dk = q.shape
        Hv, Dv = v.shape[-2:]
        state = mx.zeros((B, Hv, Dv, Dk), dtype=mx.float32)
    out, st = mx.fast.gated_delta_update(q, k, v, g, beta, state, mask)
    return out, st


def f32(path):
    b = path.read_bytes()
    return mx.array(list(struct.unpack("<%df" % (len(b) // 4), b)), dtype=mx.float32)


def nrmse(a, b):
    return mx.sqrt(mx.sum((a - b) ** 2)).item() / max(mx.sqrt(mx.sum(b ** 2)).item(), 1e-30)


def main():
    ckpt, ev = sys.argv[1], pathlib.Path(sys.argv[2])
    prompts = json.loads((ev / "prompts.json").read_text())["prompts"]
    qwen3_5.gated_delta_update = fast_gdu
    model, _ = load(ckpt)
    model.set_dtype(mx.float32)
    rows = []
    for p in prompts:
        lg = model(mx.array([p["ids"]]))[0, -1].astype(mx.float32)
        mx.eval(lg)
        m1 = f32(ev / "m1" / f"{p['id']}.logits.f32")
        r1 = f32(ev / "r1" / f"{p['id']}.logits.f32")
        row = {"id": p["id"], "len": len(p["ids"]),
               "m1_vs_r1": nrmse(m1, r1), "m1_vs_r1_fastgdn": nrmse(m1, lg), "r1_fastgdn_vs_r1": nrmse(lg, r1),
               "top1": [int(mx.argmax(m1).item()), int(mx.argmax(lg).item()), int(mx.argmax(r1).item())]}
        rows.append(row)
        print(json.dumps(row), flush=True)
    (ev / "rootcause_kernel.json").write_text(json.dumps({"diagnostic": "R1 with mx.fast.gated_delta_update", "rows": rows}, indent=1) + "\n")


if __name__ == "__main__":
    main()
