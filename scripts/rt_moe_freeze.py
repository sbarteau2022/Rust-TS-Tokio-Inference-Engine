#!/usr/bin/env python3
"""Freeze or check the preregistration section of docs/RT_MOE_E2E_DESIGN.md.

The frozen bytes are everything from the line starting '# 4. Preregistration'
up to (not including) the line starting '# 5.'. Usage:
  scripts/rt_moe_freeze.py freeze   # writes evidence/rt-moe-e2e/FREEZE.json (refuses to overwrite)
  scripts/rt_moe_freeze.py check    # exits 1 if the section changed
"""
import hashlib, json, pathlib, sys, datetime

root = pathlib.Path(__file__).resolve().parent.parent
doc = root / "docs" / "RT_MOE_E2E_DESIGN.md"
out = root / "evidence" / "rt-moe-e2e" / "FREEZE.json"

def section() -> bytes:
    lines = doc.read_text(encoding="utf-8").splitlines(keepends=True)
    start = next(i for i, l in enumerate(lines) if l.startswith("# 4. Preregistration"))
    end = next(i for i, l in enumerate(lines) if i > start and l.startswith("# 5."))
    return "".join(lines[start:end]).encode("utf-8")

digest = hashlib.sha256(section()).hexdigest()
if sys.argv[1:] == ["freeze"]:
    if out.exists():
        sys.exit(f"{out} exists; amendments append new arm IDs instead of re-freezing")
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(json.dumps({"document": "docs/RT_MOE_E2E_DESIGN.md", "section": "4. Preregistration",
                               "sha256": digest, "frozen_utc": datetime.datetime.now(datetime.timezone.utc).isoformat()}, indent=2) + "\n")
    print("frozen", digest)
elif sys.argv[1:] == ["check"]:
    frozen = json.loads(out.read_text())["sha256"]
    print("ok" if frozen == digest else f"CHANGED: frozen {frozen} now {digest}")
    sys.exit(0 if frozen == digest else 1)
else:
    sys.exit(__doc__)
