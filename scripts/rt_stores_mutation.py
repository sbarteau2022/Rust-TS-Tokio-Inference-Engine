import pathlib, subprocess, shutil, sys
root = pathlib.Path(__file__).resolve().parents[1]
M = [
  ("M1 restore swaps K into V slot", "src/rt/store/kv_tier.rs",
   "insert(&mut page, sl, c.page_tokens, 1, h, &bytes_f32(&v)?);",
   "insert(&mut page, sl, c.page_tokens, 0, h, &bytes_f32(&v)?);"),
  ("M2 page rows not nested under the block atom", "src/rt/store/kv_tier.rs",
   "address: {addr}, trajectory_atoms: [{atom}], receipt_digest",
   "address: {addr}, trajectory_atoms: [], receipt_digest"),
  ("M3 driver never drains persistence IO", "src/rt/scheduler.rs",
   "drain_io(&mut core, &engine, s.as_mut())?;",
   "let _ = (&s, &engine);"),
  ("M4 restore adopts without writing page bytes", "src/rt/scheduler.rs",
   'engine.write_page(page, &b.page).map_err(|e| SchedError(format!("restore write_page: {e}")))?;',
   "let _ = page;"),
  ("M5 restore drops recurrent state bytes", "src/rt/store/kv_tier.rs",
   "Some(bytes_f32(&b)?)",
   "{ let _ = b; None }"),
  ("M6 load skips the K/V digest check", "src/rt/store/kv_tier.rs",
   "if kd.as_str() != ps(\"key_digest\")? || vd.as_str() != ps(\"value_digest\")? {",
   "if false && kd.as_str() != ps(\"key_digest\")? {"),
]
results = []
for name, f, old, new in M:
    p = root / f
    orig = p.read_text()
    if orig.count(old) != 1:
        sys.exit(f"{name}: anchor count {orig.count(old)}")
    bak = p.with_suffix(p.suffix + ".bak")
    shutil.copy(p, bak)
    try:
        p.write_text(orig.replace(old, new))
        r = subprocess.run([str(root / "scripts/rt_stores_gate.sh")], cwd=root, capture_output=True, text=True, timeout=900)
        out = r.stdout + r.stderr
        failed = [l for l in out.splitlines() if l.startswith("test ") and l.endswith("FAILED")]
        build_err = "error[" in out or "could not compile" in out
        verdict = "CAUGHT" if (r.returncode != 0 and (failed or build_err)) else "SURVIVED"
        results.append((name, verdict, "build error" if build_err else ", ".join(l.split("::")[-1].replace(" ... FAILED","") for l in failed)))
    finally:
        shutil.move(bak, p)
for r in results:
    print(" | ".join(r))
