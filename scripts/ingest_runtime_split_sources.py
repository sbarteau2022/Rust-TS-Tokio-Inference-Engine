#!/usr/bin/env python3
"""Archive and index the public sources cited by docs/RUNTIME_SPLIT_DESIGN.md.

Uses the PLE harness's own archive_file / Rag.ingest so the canonical Qdrant Edge
shard, its .ple-edge.lock and its payload-only text points are respected.
Run with the harness venv:
  <harness>/.venv/bin/python scripts/ingest_runtime_split_sources.py --harness <harness>
Writes a receipt to evidence/research-ingest/.
"""
import argparse, hashlib, html.parser, json, pathlib, subprocess, sys, time, urllib.request

SOURCES = [
    {"key": "2023-09__Kwon__2309.06180__PagedAttention-vLLM.pdf",
     "fetch": "https://arxiv.org/pdf/2309.06180", "url": "https://arxiv.org/abs/2309.06180",
     "title": "Efficient Memory Management for Large Language Model Serving with PagedAttention",
     "year": "2023", "kind": "pdf",
     "note": "Kwon et al., SOSP 2023. Paged KV blocks, block tables, copy-on-write prefix sharing. Basis of vLLM and vllm-metal paging; cited by RUNTIME_SPLIT_DESIGN.md.",
     "query": "PagedAttention KV cache blocks block table memory fragmentation"},
    {"key": "2025-09__He-ThinkingMachines__defeating-nondeterminism-in-llm-inference.html",
     "fetch": "https://thinkingmachines.ai/blog/defeating-nondeterminism-in-llm-inference/",
     "url": "https://thinkingmachines.ai/blog/defeating-nondeterminism-in-llm-inference/",
     "title": "Defeating Nondeterminism in LLM Inference", "year": "2025", "kind": "html",
     "note": "Horace He / Thinking Machines Lab blog. Batch-invariant kernels (RMSNorm, matmul, attention) as the source of run-to-run determinism. Grounds the deterministic engine mode.",
     "query": "batch invariance nondeterminism inference kernels"},
    {"key": "2026-09__vLLM__announcing-vllm-metal-v0-28-0.html",
     "fetch": "https://vllm.ai/blog/2026-09-22-vllm-metal-v0-28-0",
     "url": "https://vllm.ai/blog/2026-09-22-vllm-metal-v0-28-0",
     "title": "Announcing vllm-metal: Concurrent Serving on Apple Silicon", "year": "2026", "kind": "html",
     "note": "vLLM project blog. Paged varlen Metal attention over packed queries, align-mode GDN state at block boundaries, benchmarks vs mlx_lm/llama.cpp. Basis of baseline arm B0.",
     "query": "vllm-metal Apple Silicon paged attention Metal kernel"},
]
VERIFY_ONLY = [
    {"key": "2023-12__Unknown__2312.07104__RadixAttention-SGLang-2312-07104.pdf",
     "sha256": "161e0a0123a89cd8a57d68734ae704680b0e577fee41e1e7e1029c37a9d99b57",
     "title": "SGLang: Efficient Execution of Structured Language Model Programs (RadixAttention)",
     "query": "RadixAttention radix tree KV cache reuse SGLang"},
]


class _Text(html.parser.HTMLParser):
    SKIP = {"script", "style", "noscript", "svg", "head"}

    def __init__(self):
        super().__init__()
        self.depth, self.parts = 0, []

    def handle_starttag(self, tag, attrs):
        if tag in self.SKIP:
            self.depth += 1

    def handle_endtag(self, tag):
        if tag in self.SKIP and self.depth:
            self.depth -= 1
        elif tag in {"p", "div", "li", "h1", "h2", "h3", "h4", "pre", "tr", "br"}:
            self.parts.append("\n")

    def handle_data(self, data):
        if not self.depth:
            self.parts.append(data)


def extract(path: pathlib.Path, kind: str) -> str:
    if kind == "pdf":
        out = subprocess.run(["pdftotext", "-layout", str(path), "-"], capture_output=True, timeout=120, check=True)
        return out.stdout.decode("utf-8", errors="replace")
    parser = _Text()
    parser.feed(path.read_bytes().decode("utf-8", errors="replace"))
    lines = [" ".join(line.split()) for line in "".join(parser.parts).splitlines()]
    return "\n".join(line for line in lines if line)


def sha(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def read_all(rag, source: str) -> list[str]:
    texts, start = [], 0
    while True:
        batch = rag.open_document(source, start_chunk=start, limit_chunks=12)
        texts += [p["text"] for p in batch]
        if len(batch) < 12:
            return texts
        start += 12


def bm25(rag, query: str, source: str, title: str) -> dict:
    hits = rag.search(query, k=10)
    for rank, hit in enumerate(hits, 1):
        if hit.get("source") == source or hit.get("title") == title:
            return {"query": query, "rank": rank, "score": hit.get("score"), "pass": rank <= 5}
    return {"query": query, "rank": None, "score": None, "pass": False,
            "top": [(h.get("title"), h.get("score")) for h in hits[:3]]}


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--harness", type=pathlib.Path, required=True)
    ap.add_argument("--receipt-dir", type=pathlib.Path,
                    default=pathlib.Path(__file__).resolve().parents[1] / "evidence" / "research-ingest")
    args = ap.parse_args()
    sys.path.insert(0, str(args.harness))
    sys.path.insert(0, str(args.harness / "scripts"))
    from frontier.n3 import Rag, research_chunks
    import migrate_research_library_to_edge as m

    target, preprints = m.DEFAULT_TARGET, m.DEFAULT_PREPRINTS
    preprints.mkdir(exist_ok=True)
    rag = Rag(target)
    receipt = {"started": time.strftime("%Y-%m-%dT%H:%M:%S%z"), "shard": str(target),
               "archive_version": m.ARCHIVE_VERSION, "sources": [], "verified_existing": []}
    ok = True
    for src in SOURCES:
        path = preprints / src["key"]
        req = urllib.request.Request(src["fetch"], headers={"User-Agent": "Mozilla/5.0 (research-archive)"})
        with urllib.request.urlopen(req, timeout=60) as resp:
            data, final_url = resp.read(), resp.geturl()
        if path.exists() and path.read_bytes() != data:
            raise SystemExit(f"refusing to overwrite differing local copy: {path}")
        path.write_bytes(data)
        key = m.archive_key(preprints, path)
        with rag._open() as shard:
            archived = m.archive_file(shard, preprints, path, key=key)
            restored = m.restore_file(shard, key)
        text = extract(path, src["kind"])
        note = f"{src['note']} archive_key={key} sha256={archived['sha256']}"
        chunks = rag.ingest(src["url"], src["title"], text, year=src["year"], note=note)
        back = read_all(rag, src["url"])
        expected = research_chunks(text)
        entry = {
            "title": src["title"], "url": src["url"], "fetched_from": final_url, "year": src["year"],
            "evidence_note": src["note"], "archive_key": key, "archive_status": archived["status"],
            "bytes": len(data), "sha256": sha(data),
            "bytes_readback_sha256": sha(restored), "bytes_readback_ok": restored == data,
            "text_chars": len(text), "text_sha256": sha(text.encode()), "text_chunks": chunks,
            "text_readback_sha256": sha("".join(back).encode()),
            "text_readback_ok": back == expected,
            "bm25": bm25(rag, src["query"], src["url"], src["title"]),
        }
        entry["pass"] = entry["bytes_readback_ok"] and entry["text_readback_ok"] and entry["bm25"]["pass"] and len(text) > 2000
        ok &= entry["pass"]
        receipt["sources"].append(entry)
    for src in VERIFY_ONLY:
        with rag._open() as shard:
            restored = m.restore_file(shard, src["key"])
        entry = {"title": src["title"], "archive_key": src["key"], "sha256": sha(restored),
                 "sha_matches_record": sha(restored) == src["sha256"],
                 "bm25": bm25(rag, src["query"], "", src["title"])}
        receipt["verified_existing"].append(entry)
    receipt["finished"] = time.strftime("%Y-%m-%dT%H:%M:%S%z")
    receipt["pass"] = ok
    args.receipt_dir.mkdir(parents=True, exist_ok=True)
    out = args.receipt_dir / f"runtime-split-sources-{time.strftime('%Y%m%d-%H%M%S')}.json"
    out.write_text(json.dumps(receipt, indent=2) + "\n")
    print(json.dumps(receipt, indent=2))
    print("receipt:", out)
    return 0 if ok else 1


if __name__ == "__main__":
    raise SystemExit(main())
