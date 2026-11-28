#!/usr/bin/env python3
"""Root-cause step 3 for failure ledger F1 (not a gate): count MoE top-k
expert-set flips between R1 (mlx-lm gated-delta kernel) and R1-fastGDN
(mx.fast.gated_delta_update) on the same one-shot forward, per prompt.
A flip on a prompt shows the kernel's numeric difference crossing a router
near-tie, which is the proposed mechanism for the G1a logit gaps.

Usage: python3 -I judges/rt_moe_rootcause_flips.py <checkpoint_dir> evidence/rt-moe-e2e
"""
import json
import pathlib
import sys

import mlx.core as mx
from mlx_lm import load
from mlx_lm.models import qwen3_5, qwen3_next

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
from rt_moe_rootcause_kernel import fast_gdu  # noqa: E402

ROUTES = []


def hook():
    orig = qwen3_next.Qwen3NextSparseMoeBlock.__call__

    def wrapped(self, x):
        gates = mx.softmax(self.gate(x), axis=-1, precise=True)
        inds = mx.argpartition(gates, kth=-self.top_k, axis=-1)[..., -self.top_k:]
        mx.eval(inds)
        ROUTES.append([tuple(sorted(r)) for r in inds.reshape(-1, self.top_k).tolist()])
        return orig(self, x)

    qwen3_next.Qwen3NextSparseMoeBlock.__call__ = wrapped


def routes(model, ids):
    ROUTES.clear()
    mx.eval(model(mx.array([ids]))[0, -1])
    return [list(r) for r in ROUTES]


def main():
    ckpt, ev = sys.argv[1], pathlib.Path(sys.argv[2])
    prompts = json.loads((ev / "prompts.json").read_text())["prompts"]
    hook()
    model, _ = load(ckpt)
    model.set_dtype(mx.float32)
    orig_gdu = qwen3_5.gated_delta_update
    rows = []
    for p in prompts:
        qwen3_5.gated_delta_update = orig_gdu
        a = routes(model, p["ids"])
        qwen3_5.gated_delta_update = fast_gdu
        b = routes(model, p["ids"])
        first = None
        flips = 0
        for layer, (la, lb) in enumerate(zip(a, b)):
            for tok, (x, y) in enumerate(zip(la, lb)):
                if x != y:
                    flips += 1
                    if first is None:
                        first = {"layer": layer, "token": tok}
        row = {"id": p["id"], "len": len(p["ids"]), "router_set_flips": flips,
               "decisions": sum(len(l) for l in a), "first_flip": first}
        rows.append(row)
        print(json.dumps(row), flush=True)
    (ev / "rootcause_flips.json").write_text(json.dumps({"diagnostic": "router flips R1 vs R1-fastGDN", "rows": rows}, indent=1) + "\n")


if __name__ == "__main__":
    main()
