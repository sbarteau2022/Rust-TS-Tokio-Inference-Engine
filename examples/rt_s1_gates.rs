//! Harness for docs/RT_S1_PAGED_DECODE_PREREGISTRATION.md (gate E-ID and the engine part of T).
//!
//!   rt_s1_gates long-prompts <ckpt> <preprints_dir>  -> evidence/rt-s1/prompts_long.json (LC8k, LC32k; then fixed)
//!   rt_s1_gates trace <ckpt> <label> <short|long>    -> evidence/rt-s1/<label>/trace.json
//!   rt_s1_gates compare <a> <b>                      -> bitwise comparison of two traces (E-ID verdict)
//!   RT_MLX_PROFILE=1 rt_s1_gates timing <ckpt> <LC8k|LC32k>  -> one sequence: chunked prefill + 16 decode
//!                                                     steps; RT_PROFILE lines on stderr (gate T, H-S1b)
//!   rt_s1_gates verify <ckpt> <label> <short|long>   -> evidence/rt-s1/<label>/verify.json (amendment A2, E-V)
//!   rt_s1_gates compare-verify <a> <b>               -> E-V verdict (tokens, accepted, logits NRMSE <= 2e-3)
//!   RT_MLX_PROFILE=1 rt_s1_gates verify-timing <ckpt> <LC8k|LC32k>  -> prefill + 16 verify steps with D = 8
//!                                                     (drafts = 8 copies of the query token; gate T-V)
//!
//! Arms are selected by environment per process: arm B = RT_MLX_PAGED_METAL=0, arm S1 =
//! RT_MLX_PAGED_METAL=1 (S1 is the engine default since 2026-11-30; before that, unset meant B). A trace runs each prompt in its own sequence: chunked prefill (2048-token
//! chunks, identical in both arms) then greedy decode (32 steps for the short set, 16 for the long
//! set), with final-row logits emitted on every step and hashed.
#[path = "common/direct.rs"]
mod direct;

use direct::{hex, Direct, Res};
use rust_server::rt::discover::{discover, discover_weights, ModelDesc};
use rust_server::rt::engine::{Engine, ExecutorKind, PoolConfig};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

const EV: &str = "evidence/rt-s1";
const PREFILL_CHUNK: usize = 2048;
const LONG_SOURCE: &str = "2607.05147-DSpark.pdf";

fn engine(dir: &Path, pages: u32) -> Res<(Engine, ModelDesc)> {
    let model = discover(dir)?;
    let weights = discover_weights(dir)?;
    let pool = PoolConfig {
        page_tokens: 16,
        page_count: pages,
        host_page_count: 0,
        snapshot_count: 4,
        max_in_flight: 2,
        executor: ExecutorKind::Mlx,
    };
    let e = Engine::create_weighted(&model, &weights, &pool)?;
    Ok((e, model))
}

fn sha_ids(ids: &[u32]) -> String {
    let mut h = Sha256::new();
    h.update((ids.len() as u64).to_le_bytes());
    for t in ids {
        h.update(t.to_le_bytes());
    }
    hex(&h.finalize())
}

fn file_sha256(p: &Path) -> Res<String> {
    Ok(hex(&Sha256::digest(std::fs::read(p)?)))
}

/// LC8k / LC32k: pdftotext of the DSpark preprint, then further vault preprints in alphabetical
/// filename order until 32768 tokens, tokenized with the model tokenizer and truncated.
fn long_prompts(dir: &Path, preprints: &Path) -> Res<()> {
    let tok = tokenizers::Tokenizer::from_file(dir.join("tokenizer.json")).map_err(|e| format!("{e}"))?;
    let mut names: Vec<String> = std::fs::read_dir(preprints)?
        .filter_map(|e| e.ok().map(|e| e.file_name().to_string_lossy().to_string()))
        .filter(|n| n.ends_with(".pdf") && n != LONG_SOURCE)
        .collect();
    names.sort();
    names.insert(0, LONG_SOURCE.to_string());
    let mut text = String::new();
    let mut sources = Vec::new();
    let mut ids: Vec<u32> = Vec::new();
    for n in &names {
        let path = preprints.join(n);
        let out = std::process::Command::new("pdftotext").args(["-enc", "UTF-8"]).arg(&path).arg("-").output()?;
        if !out.status.success() {
            return Err(format!("pdftotext failed on {n}").into());
        }
        if !text.is_empty() {
            text.push_str("\n\n");
        }
        text.push_str(&String::from_utf8_lossy(&out.stdout));
        sources.push(json!({"file": n, "pdf_sha256": file_sha256(&path)?}));
        ids = tok.encode(text.as_str(), false).map_err(|e| format!("{e}"))?.get_ids().to_vec();
        if ids.len() >= 32768 {
            break;
        }
    }
    if ids.len() < 32768 {
        return Err(format!("only {} tokens available", ids.len()).into());
    }
    let lc8 = ids[..8192].to_vec();
    let lc32 = ids[..32768].to_vec();
    let v = json!({
        "built_by": "rt_s1_gates long-prompts",
        "tokenizer_sha256": file_sha256(&dir.join("tokenizer.json"))?,
        "sources": sources,
        "prompts": [
            {"id": "LC8k", "ids_sha256": sha_ids(&lc8), "ids": lc8},
            {"id": "LC32k", "ids_sha256": sha_ids(&lc32), "ids": lc32},
        ],
    });
    let path = Path::new(EV).join("prompts_long.json");
    if path.exists() {
        let old: Value = serde_json::from_str(&std::fs::read_to_string(&path)?)?;
        if old["prompts"] != v["prompts"] {
            return Err("prompts_long.json exists with different ids; ids are fixed".into());
        }
        println!("prompts_long.json unchanged");
        return Ok(());
    }
    std::fs::create_dir_all(EV)?;
    std::fs::write(&path, serde_json::to_string(&v)? + "\n")?;
    println!("wrote {} ({} sources), sha256 {}", path.display(), sources.len(), file_sha256(&path)?);
    Ok(())
}

fn prompt_set(which: &str) -> Res<(Vec<(String, Vec<u32>)>, usize)> {
    let mut out = Vec::new();
    if which == "short" {
        let p: Value = serde_json::from_str(&std::fs::read_to_string("evidence/rt-moe-e2e/prompts.json")?)?;
        for id in ["P1", "P2", "P3", "P4", "P5", "P6", "P7", "P8"] {
            let e = p["prompts"].as_array().ok_or("prompts")?.iter().find(|x| x["id"] == json!(id)).ok_or("id")?;
            out.push((id.to_string(), serde_json::from_value(e["ids"].clone())?));
        }
        let v3: Value = serde_json::from_str(&std::fs::read_to_string("evidence/rt-v3/prompts_v3.json")?)?;
        for id in ["P5x5", "P5x20"] {
            out.push((id.to_string(), serde_json::from_value(v3[id].clone())?));
        }
        Ok((out, 32))
    } else if which == "long" {
        let v: Value = serde_json::from_str(&std::fs::read_to_string(Path::new(EV).join("prompts_long.json"))?)?;
        for e in v["prompts"].as_array().ok_or("prompts")? {
            out.push((e["id"].as_str().ok_or("id")?.to_string(), serde_json::from_value(e["ids"].clone())?));
        }
        Ok((out, 16))
    } else {
        Err("set must be short or long".into())
    }
}

async fn trace(dir: &Path, label: &str, which: &str) -> Res<()> {
    let (prompts, decode_steps) = prompt_set(which)?;
    let max_ctx = prompts.iter().map(|(_, ids)| ids.len()).max().unwrap_or(0) + decode_steps + 16;
    let (e, model) = engine(dir, (max_ctx / 16 + 8) as u32)?;
    let mut d = Direct::new(&e, &model);
    let out_dir = PathBuf::from(EV).join(label);
    std::fs::create_dir_all(&out_dir)?;
    let mut recs = Vec::new();
    for (k, (id, ids)) in prompts.iter().enumerate() {
        let mut s = d.open(1000 + k as u64)?;
        let mut steps = Vec::new();
        let mut next: Vec<u32> = Vec::new();
        let chunks: Vec<Vec<u32>> = ids.chunks(PREFILL_CHUNK).map(|c| c.to_vec()).collect();
        let n_chunks = chunks.len();
        for (ci, c) in chunks.into_iter().enumerate() {
            let last = ci + 1 == n_chunks;
            let r = d.step(&mut [&mut s], &[c], last).await?;
            if last {
                let lg = r.logits[0].clone().unwrap_or_default();
                let bytes: Vec<u8> = lg.iter().flat_map(|x| x.to_le_bytes()).collect();
                steps.push(json!({"kind": "prefill", "tokens": r.tokens[0], "logits_sha256": hex(&Sha256::digest(&bytes))}));
                next = r.tokens[0].clone();
            }
        }
        let mut final_bytes = Vec::new();
        let save_all = std::env::var("RT_S1_SAVE_ALL_LOGITS").as_deref() == Ok("1");
        for di in 0..decode_steps {
            let r = d.step(&mut [&mut s], &[next.clone()], true).await?;
            let lg = r.logits[0].clone().unwrap_or_default();
            final_bytes = lg.iter().flat_map(|x| x.to_le_bytes()).collect();
            if save_all {
                std::fs::write(out_dir.join(format!("{id}.decode{di}.logits.f32")), &final_bytes)?;
            }
            steps.push(json!({"kind": "decode", "tokens": r.tokens[0], "logits_sha256": hex(&Sha256::digest(&final_bytes))}));
            next = r.tokens[0].clone();
        }
        std::fs::write(out_dir.join(format!("{id}.final_logits.f32")), &final_bytes)?;
        d.close(s)?;
        println!("{label} {id}: ctx {} + {decode_steps} decode", ids.len());
        recs.push(json!({"id": id, "prompt_ids_sha256": sha_ids(ids), "steps": steps}));
    }
    let meta = json!({
        "label": label,
        "set": which,
        "RT_MLX_PAGED_METAL": std::env::var("RT_MLX_PAGED_METAL").unwrap_or_default(),
        "prefill_chunk": PREFILL_CHUNK,
        "prompts": recs,
    });
    std::fs::write(out_dir.join("trace.json"), serde_json::to_string_pretty(&meta)? + "\n")?;
    Ok(())
}

/// Gate T engine workload (H-S1b): one prompt, chunked prefill, 16 greedy decode steps, no logits
/// emitted. Step timings come from the executor's RT_PROFILE lines; run_s1_timing.sh alternates arms
/// across processes and applies the environment gate.
async fn timing(dir: &Path, id: &str) -> Res<()> {
    let (prompts, _) = prompt_set("long")?;
    let ids = prompts.iter().find(|(p, _)| p == id).ok_or("prompt id")?.1.clone();
    let (e, model) = engine(dir, ((ids.len() + 64) / 16 + 8) as u32)?;
    let mut d = Direct::new(&e, &model);
    let mut s = d.open(4242)?;
    let mut next = Vec::new();
    let chunks: Vec<Vec<u32>> = ids.chunks(PREFILL_CHUNK).map(|c| c.to_vec()).collect();
    for c in chunks {
        let r = d.step(&mut [&mut s], &[c], false).await?;
        next = r.tokens[0].clone();
    }
    eprintln!("RT_S1_TIMING_DECODE_BEGIN id={id} ctx={}", ids.len());
    for _ in 0..16 {
        let r = d.step(&mut [&mut s], &[next.clone()], false).await?;
        next = r.tokens[0].clone();
    }
    eprintln!("RT_S1_TIMING_DECODE_END id={id}");
    d.close(s)?;
    Ok(())
}

/// Reference greedy sequence of arm B for one prompt: prefill token then decode tokens.
fn reference_tokens(which: &str, id: &str) -> Res<Vec<u32>> {
    let label = if which == "short" { "B_short" } else { "B_long" };
    let t: Value = serde_json::from_str(&std::fs::read_to_string(Path::new(EV).join(label).join("trace.json"))?)?;
    let p = t["prompts"].as_array().ok_or("prompts")?.iter().find(|p| p["id"] == json!(id)).ok_or("prompt")?;
    let mut out = Vec::new();
    for s in p["steps"].as_array().ok_or("steps")? {
        let toks: Vec<u32> = serde_json::from_value(s["tokens"].clone())?;
        out.push(*toks.last().ok_or("empty step")?);
    }
    Ok(out)
}

/// Gate E-V (amendment A2): verify steps with drafts from arm B's frozen greedy trace.
async fn verify(dir: &Path, label: &str, which: &str) -> Res<()> {
    let (prompts, _) = prompt_set(which)?;
    let ids: &[&str] = if which == "short" { &["P5", "P5x20"] } else { &["LC8k", "LC32k"] };
    let max_ctx = prompts.iter().map(|(_, ids)| ids.len()).max().unwrap_or(0) + 64;
    let (e, model) = engine(dir, (max_ctx / 16 + 8) as u32)?;
    let mut d = Direct::new(&e, &model);
    let out_dir = PathBuf::from(EV).join(label);
    std::fs::create_dir_all(&out_dir)?;
    let mut recs = Vec::new();
    let mut seq_id = 5000u64;
    for id in ids {
        let ids_p = prompts.iter().find(|(p, _)| p == id).ok_or("prompt")?.1.clone();
        let reference = reference_tokens(which, id)?;
        for nd in [4usize, 8] {
            for scenario in ["accept", "reject"] {
                seq_id += 1;
                let mut s = d.open(seq_id)?;
                let chunks: Vec<Vec<u32>> = ids_p.chunks(PREFILL_CHUNK).map(|c| c.to_vec()).collect();
                let n = chunks.len();
                let mut last = 0u32;
                for (ci, c) in chunks.into_iter().enumerate() {
                    let r = d.step(&mut [&mut s], &[c], false).await?;
                    if ci + 1 == n {
                        last = *r.tokens[0].last().ok_or("no token")?;
                    }
                }
                let mut pos = 0usize; // index in `reference` of the last committed token
                let mut steps = Vec::new();
                for k in 0..4 {
                    if pos + nd >= reference.len() {
                        break;
                    }
                    let mut drafts: Vec<u32> = reference[pos + 1..pos + 1 + nd].to_vec();
                    if scenario == "reject" {
                        drafts[2] = if drafts[2] == 0 { 1 } else { 0 };
                    }
                    let (toks, acc, lg) = d.step_drafts(&mut s, &[last], &drafts, true).await?;
                    let lg = lg.unwrap_or_default();
                    let bytes: Vec<u8> = lg.iter().flat_map(|x| x.to_le_bytes()).collect();
                    let fname = format!("{id}_d{nd}_{scenario}_step{k}.logits.f32");
                    std::fs::write(out_dir.join(&fname), &bytes)?;
                    steps.push(json!({"query": last, "drafts": drafts, "tokens": toks, "accepted": acc,
                                      "logits_sha256": hex(&Sha256::digest(&bytes)), "logits_file": fname,
                                      "matches_reference": toks == reference[pos + 1..(pos + 1 + toks.len()).min(reference.len())].to_vec()}));
                    pos += acc as usize + 1;
                    last = *toks.last().ok_or("no token")?;
                }
                d.close(s)?;
                println!("{label} {id} D={nd} {scenario}: {} verify steps", steps.len());
                recs.push(json!({"id": id, "drafts_per_step": nd, "scenario": scenario, "steps": steps}));
            }
        }
    }
    let meta = json!({"label": label, "set": which,
        "RT_MLX_PAGED_METAL": std::env::var("RT_MLX_PAGED_METAL").unwrap_or_default(),
        "RT_MLX_PAGED_VERIFY": std::env::var("RT_MLX_PAGED_VERIFY").unwrap_or_default(), "runs": recs});
    std::fs::write(out_dir.join("verify.json"), serde_json::to_string_pretty(&meta)? + "\n")?;
    Ok(())
}

fn read_f32(p: &Path) -> Res<Vec<f32>> {
    let b = std::fs::read(p)?;
    Ok(b.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect())
}

fn compare_verify(a: &str, b: &str) -> Res<()> {
    let read = |l: &str| -> Res<Value> { Ok(serde_json::from_str(&std::fs::read_to_string(Path::new(EV).join(l).join("verify.json"))?)?) };
    let (ta, tb) = (read(a)?, read(b)?);
    let ra = ta["runs"].as_array().ok_or("runs")?;
    let rb = tb["runs"].as_array().ok_or("runs")?;
    let mut all = ra.len() == rb.len() && !ra.is_empty();
    let mut per = Vec::new();
    let mut max_nrmse = 0f64;
    for (x, y) in ra.iter().zip(rb) {
        let sx = x["steps"].as_array().ok_or("steps")?;
        let sy = y["steps"].as_array().ok_or("steps")?;
        let mut ok = sx.len() == sy.len() && !sx.is_empty();
        let mut worst = 0f64;
        for (u, v) in sx.iter().zip(sy) {
            ok &= u["tokens"] == v["tokens"] && u["accepted"] == v["accepted"] && u["drafts"] == v["drafts"];
            let la = read_f32(&Path::new(EV).join(a).join(u["logits_file"].as_str().ok_or("f")?))?;
            let lb = read_f32(&Path::new(EV).join(b).join(v["logits_file"].as_str().ok_or("f")?))?;
            let (mut se, mut ss) = (0f64, 0f64);
            for (p, q) in la.iter().zip(&lb) {
                se += (f64::from(*q) - f64::from(*p)).powi(2);
                ss += f64::from(*p).powi(2);
            }
            let nrmse = if ss > 0.0 { (se / ss).sqrt() } else { 0.0 };
            worst = worst.max(nrmse);
            ok &= la.len() == lb.len() && nrmse <= 2e-3;
        }
        max_nrmse = max_nrmse.max(worst);
        all &= ok;
        per.push(json!({"id": x["id"], "drafts_per_step": x["drafts_per_step"], "scenario": x["scenario"],
                        "steps": sx.len(), "pass": ok, "max_logits_nrmse": worst}));
    }
    let verdict = json!({"gate": "E-V", "a": a, "b": b, "runs": per, "max_logits_nrmse": max_nrmse, "pass": all});
    std::fs::write(Path::new(EV).join(format!("compare_verify_{a}_{b}.json")), serde_json::to_string_pretty(&verdict)? + "\n")?;
    println!("{verdict}");
    Ok(())
}

/// Gate T-V workload: prefill, then 16 verify steps with D = 8 drafts (8 copies of the query token).
async fn verify_timing(dir: &Path, id: &str) -> Res<()> {
    let (prompts, _) = prompt_set("long")?;
    let ids = prompts.iter().find(|(p, _)| p == id).ok_or("prompt id")?.1.clone();
    let (e, model) = engine(dir, ((ids.len() + 256) / 16 + 8) as u32)?;
    let mut d = Direct::new(&e, &model);
    let mut s = d.open(4343)?;
    let mut last = 0u32;
    for c in ids.chunks(PREFILL_CHUNK) {
        let r = d.step(&mut [&mut s], &[c.to_vec()], false).await?;
        last = *r.tokens[0].last().ok_or("no token")?;
    }
    eprintln!("RT_S1_TIMING_DECODE_BEGIN id={id} ctx={} verify_drafts=8", ids.len());
    for _ in 0..16 {
        let (toks, _, _) = d.step_drafts(&mut s, &[last], &[last; 8], false).await?;
        last = *toks.last().ok_or("no token")?;
    }
    eprintln!("RT_S1_TIMING_DECODE_END id={id}");
    d.close(s)?;
    Ok(())
}

fn compare(a: &str, b: &str) -> Res<()> {
    let read = |l: &str| -> Res<Value> { Ok(serde_json::from_str(&std::fs::read_to_string(Path::new(EV).join(l).join("trace.json"))?)?) };
    let (ta, tb) = (read(a)?, read(b)?);
    let pa = ta["prompts"].as_array().ok_or("prompts")?;
    let pb = tb["prompts"].as_array().ok_or("prompts")?;
    let mut per = Vec::new();
    let mut all = pa.len() == pb.len();
    for (x, y) in pa.iter().zip(pb) {
        let sx = x["steps"].as_array().ok_or("steps")?;
        let sy = y["steps"].as_array().ok_or("steps")?;
        let mut first_token_div = Value::Null;
        let mut first_logit_div = Value::Null;
        for (i, (u, v)) in sx.iter().zip(sy).enumerate() {
            if first_token_div.is_null() && u["tokens"] != v["tokens"] {
                first_token_div = json!(i);
            }
            if first_logit_div.is_null() && u["logits_sha256"] != v["logits_sha256"] {
                first_logit_div = json!(i);
            }
        }
        let ok = x["prompt_ids_sha256"] == y["prompt_ids_sha256"] && sx.len() == sy.len() && first_token_div.is_null() && first_logit_div.is_null();
        all &= ok;
        per.push(json!({"id": x["id"], "pass": ok, "first_token_divergence_step": first_token_div, "first_logit_divergence_step": first_logit_div}));
    }
    let verdict = json!({"gate": "E-ID", "a": a, "b": b, "arms": [ta["RT_MLX_PAGED_METAL"], tb["RT_MLX_PAGED_METAL"]], "prompts": per, "pass": all});
    std::fs::write(Path::new(EV).join(format!("compare_{a}_{b}.json")), serde_json::to_string_pretty(&verdict)? + "\n")?;
    println!("{verdict}");
    Ok(())
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().collect();
    let r = match (args.get(1).map(String::as_str), args.get(2), args.get(3), args.get(4)) {
        (Some("long-prompts"), Some(d), Some(p), _) => long_prompts(Path::new(d), Path::new(p)),
        (Some("trace"), Some(d), Some(l), Some(w)) => trace(Path::new(d), l, w).await,
        (Some("compare"), Some(a), Some(b), _) => compare(a, b),
        (Some("timing"), Some(d), Some(id), _) => timing(Path::new(d), id).await,
        (Some("verify"), Some(d), Some(l), Some(w)) => verify(Path::new(d), l, w).await,
        (Some("compare-verify"), Some(a), Some(b), _) => compare_verify(a, b),
        (Some("verify-timing"), Some(d), Some(id), _) => verify_timing(Path::new(d), id).await,
        _ => Err("usage: rt_s1_gates (long-prompts <ckpt> <preprints_dir> | trace <ckpt> <label> <short|long> | compare <a> <b> | timing <ckpt> <LC8k|LC32k> | verify <ckpt> <label> <short|long> | compare-verify <a> <b> | verify-timing <ckpt> <LC8k|LC32k>)".into()),
    };
    if let Err(e) = r {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}
