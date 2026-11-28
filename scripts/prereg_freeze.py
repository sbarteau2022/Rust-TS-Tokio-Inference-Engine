#!/usr/bin/env python3
"""Freeze or check one section of a preregistration document.

The frozen bytes run from the line starting with START up to (not including)
the next line starting with END.

  scripts/prereg_freeze.py freeze DOC START END OUT.json   # refuses to overwrite
  scripts/prereg_freeze.py check  DOC START END OUT.json   # exit 1 if changed
"""
import datetime
import hashlib
import json
import pathlib
import sys


def section(doc: pathlib.Path, start: str, end: str) -> bytes:
    lines = doc.read_text(encoding="utf-8").splitlines(keepends=True)
    a = next(i for i, l in enumerate(lines) if l.startswith(start))
    b = next(i for i, l in enumerate(lines) if i > a and l.startswith(end))
    return "".join(lines[a:b]).encode("utf-8")


def main() -> None:
    if len(sys.argv) != 6 or sys.argv[1] not in ("freeze", "check"):
        sys.exit(__doc__)
    mode, doc, start, end, out = sys.argv[1], pathlib.Path(sys.argv[2]), sys.argv[3], sys.argv[4], pathlib.Path(sys.argv[5])
    digest = hashlib.sha256(section(doc, start, end)).hexdigest()
    if mode == "freeze":
        if out.exists():
            sys.exit(f"{out} exists; amendments append new arm IDs instead of re-freezing")
        out.parent.mkdir(parents=True, exist_ok=True)
        out.write_text(json.dumps({"document": str(doc), "section_start": start, "sha256": digest,
                                   "frozen_utc": datetime.datetime.now(datetime.timezone.utc).isoformat()}, indent=2) + "\n")
        print("frozen", digest)
    else:
        frozen = json.loads(out.read_text())["sha256"]
        print("ok" if frozen == digest else f"CHANGED: frozen {frozen} now {digest}")
        sys.exit(0 if frozen == digest else 1)


if __name__ == "__main__":
    main()
