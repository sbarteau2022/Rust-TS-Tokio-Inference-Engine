#!/usr/bin/env python3
"""Summarise RT_PROFILE lines (preregistration P0): medians per context of
the decode steps (L == 1) that follow each RT_PROFILE_BEGIN marker.
Usage: scripts/rt_profile_summary.py <log> [out.json]"""
import json
import re
import statistics
import sys

PHASES = ["gather_kv_ms", "read_state_ms", "build_ms", "eval_ms", "writeback_ms", "sample_ms"]


def main():
    groups, cur = [], None
    for line in open(sys.argv[1]):
        if line.startswith("RT_PROFILE_BEGIN"):
            cur = {"context": int(line.split("=")[1]), "rows": []}
            groups.append(cur)
        elif line.startswith("RT_PROFILE ") and cur is not None:
            kv = dict(re.findall(r"(\w+)=([\d.]+)", line))
            if kv["L"] == "1":
                cur["rows"].append({k: float(v) for k, v in kv.items()})
    out = []
    for g in groups:
        rows = g["rows"]
        med = {p: statistics.median(r[p] for r in rows) for p in PHASES}
        total = sum(med.values())
        rec = {"prompt_tokens": g["context"], "decode_steps": len(rows),
               "median_ms": {p: round(v, 3) for p, v in med.items()}, "median_total_ms": round(total, 3),
               "share": {p: round(v / total, 3) for p, v in med.items()},
               "host_bytes_in": int(statistics.median(r["host_bytes_in"] for r in rows)),
               "host_bytes_out": int(statistics.median(r["host_bytes_out"] for r in rows))}
        out.append(rec)
        print(json.dumps(rec))
    if len(sys.argv) > 2:
        json.dump({"protocol": "P0", "rows": out}, open(sys.argv[2], "w"), indent=1)


if __name__ == "__main__":
    main()
