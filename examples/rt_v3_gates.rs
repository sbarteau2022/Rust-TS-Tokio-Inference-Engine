//! Harness for docs/RT_ABI_V3_PREREGISTRATION.md (frozen section 2).
//!
//!   rt_v3_gates prompts <ckpt>         -> evidence/rt-v3/prompts_v3.json (P5x5, P5x20 ids; then fixed)
//!   rt_v3_gates trace <ckpt> <label>   -> evidence/rt-v3/<label>/trace.json + final logits (T5a)
//!   rt_v3_gates compare <a> <b>        -> bitwise comparison of two traces (T5a verdict)
//!   RT_MLX_PROFILE=1 rt_v3_gates profile <ckpt>   -> P0 workload (RT_PROFILE lines on stderr)

#[path = "common/direct.rs"]
mod direct;

use direct::{hex, Direct, Res};
use rust_server::rt::discover::{discover, discover_weights, ModelDesc, WeightsDesc};
use rust_server::rt::engine::{Engine, ExecutorKind, PoolConfig};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

const EV: &str = "evidence/rt-v3";

fn pool(pages: u32, snaps: u32) -> PoolConfig {
    PoolConfig { page_tokens: 16, page_count: pages, host_page_count: 0, snapshot_count: snaps, max_in_flight: 2, executor: ExecutorKind::Mlx }
}

fn engine(dir: &Path, pages: u32, snaps: u32) -> Res<(Engine, ModelDesc, WeightsDesc)> {
    let model = discover(dir)?;
    let weights = discover_weights(dir)?;
    let e = Engine::create_weighted(&model, &weights, &pool(pages, snaps))?;
    Ok((e, model, weights))
}

fn moe_prompts() -> Res<Value> {
    Ok(serde_json::from_str(&std::fs::read_to_string("evidence/rt-moe-e2e/prompts.json")?)?)
}

fn ids_of(v: &Value, id: &str) -> Res<Vec<u32>> {
    let p = v["prompts"].as_array().ok_or("prompts")?.iter().find(|p| p["id"] == json!(id)).ok_or("prompt id")?;
    Ok(serde_json::from_value(p["ids"].clone())?)
}

fn sha_ids(all: &[&Vec<u32>]) -> String {
    let mut h = Sha256::new();
    for ids in all {
        h.update((ids.len() as u64).to_le_bytes());
        for t in ids.iter() {
            h.update(t.to_le_bytes());
        }
    }
    hex(&h.finalize())
}

/// P5x5 and P5x20 token ids, written once and then fixed.
fn prompts(dir: &Path) -> Res<()> {
    let p = moe_prompts()?;
    let p5 = p["prompts"].as_array().ok_or("prompts")?.iter().find(|x| x["id"] == "P5").ok_or("P5")?["text"]
        .as_str()
        .ok_or("P5 text")?
        .to_string();
    let tok = tokenizers::Tokenizer::from_file(dir.join("tokenizer.json")).map_err(|e| format!("{e}"))?;
    let enc = |n: usize| -> Res<Vec<u32>> {
        let text = vec![p5.as_str(); n].join("\n\n");
        Ok(tok.encode(text.as_str(), false).map_err(|e| format!("{e}"))?.get_ids().to_vec())
    };
    let (x5, x20) = (enc(5)?, enc(20)?);
    let sha = sha_ids(&[&x5, &x20]);
    let path = Path::new(EV).join("prompts_v3.json");
    if path.exists() {
        let old: Value = serde_json::from_str(&std::fs::read_to_string(&path)?)?;
        if old["ids_sha256"] != json!(sha) {
            return Err("prompts_v3.json exists with different ids; ids are fixed".into());
        }
        println!("unchanged {sha}");
        return Ok(());
    }
    std::fs::create_dir_all(EV)?;
    std::fs::write(&path, serde_json::to_string_pretty(&json!({"P5x5": x5, "P5x20": x20, "ids_sha256": sha}))? + "\n")?;
    println!("wrote {} (P5x5 {} tokens, P5x20 {} tokens, {sha})", path.display(), x5.len(), x20.len());
    Ok(())
}

fn v3_ids(name: &str) -> Res<Vec<u32>> {
    let v: Value = serde_json::from_str(&std::fs::read_to_string(Path::new(EV).join("prompts_v3.json"))?)?;
    Ok(serde_json::from_value(v[name].clone())?)
}

/// T5a trace set: {P1, P5, P5x5} in one plan per step, prefill + 16 greedy steps.
async fn trace(dir: &Path, label: &str) -> Res<()> {
    let p = moe_prompts()?;
    let work0 = vec![ids_of(&p, "P1")?, ids_of(&p, "P5")?, v3_ids("P5x5")?];
    let (e, model, _) = engine(dir, 128, 8)?;
    let mut d = Direct::new(&e, &model);
    let (mut a, mut b, mut c) = (d.open(11)?, d.open(15)?, d.open(55)?);
    let mut work = work0.clone();
    let mut steps = Vec::new();
    let mut finals = Vec::new();
    for step in 0..=16 {
        let r = d.step(&mut [&mut a, &mut b, &mut c], &work, step == 16).await?;
        steps.push(json!({"receipt": hex(&r.receipt), "tokens": r.tokens}));
        work = r.tokens.clone();
        if step == 16 {
            finals = r.logits.into_iter().map(|l| l.unwrap_or_default()).collect();
        }
    }
    let out = PathBuf::from(EV).join(label);
    std::fs::create_dir_all(&out)?;
    let mut shas = Vec::new();
    for (name, lg) in ["P1", "P5", "P5x5"].iter().zip(&finals) {
        let bytes: Vec<u8> = lg.iter().flat_map(|x| x.to_le_bytes()).collect();
        shas.push(json!({"id": name, "logits_sha256": hex(&Sha256::digest(&bytes))}));
        std::fs::write(out.join(format!("{name}.logits.f32")), bytes)?;
    }
    std::fs::write(out.join("trace.json"), serde_json::to_string_pretty(&json!({"label": label, "steps": steps, "final_logits": shas}))? + "\n")?;
    println!("trace {label}: {} steps, final {:?}", steps.len(), shas);
    Ok(())
}

fn compare(a: &str, b: &str) -> Res<()> {
    let read = |l: &str| -> Res<Value> { Ok(serde_json::from_str(&std::fs::read_to_string(Path::new(EV).join(l).join("trace.json"))?)?) };
    let (ta, tb) = (read(a)?, read(b)?);
    let steps_equal = ta["steps"] == tb["steps"];
    let logits_equal = ta["final_logits"] == tb["final_logits"];
    let verdict = json!({"a": a, "b": b, "steps_tokens_and_receipts_equal": steps_equal, "final_logits_bitwise_equal": logits_equal,
        "pass": steps_equal && logits_equal});
    std::fs::write(Path::new(EV).join(format!("compare_{a}_{b}.json")), serde_json::to_string_pretty(&verdict)? + "\n")?;
    println!("{verdict}");
    Ok(())
}

/// P0 workload: one sequence per context, prefill then 16 greedy decode steps.
async fn profile(dir: &Path) -> Res<()> {
    let p = moe_prompts()?;
    let (e, model, _) = engine(dir, 320, 4)?;
    let mut d = Direct::new(&e, &model);
    for (k, ids) in [ids_of(&p, "P5")?, v3_ids("P5x5")?, v3_ids("P5x20")?].into_iter().enumerate() {
        eprintln!("RT_PROFILE_BEGIN context={}", ids.len());
        let mut s = d.open(700 + k as u64)?;
        let mut work = vec![ids];
        for _ in 0..=16 {
            let r = d.step(&mut [&mut s], &work, false).await?;
            work = r.tokens;
        }
        d.close(s)?;
    }
    Ok(())
}

#[tokio::main]
async fn main() {
    let a: Vec<String> = std::env::args().collect();
    let arg = |i: usize| a.get(i).map(String::as_str);
    let r = match (arg(1), arg(2), arg(3)) {
        (Some("prompts"), Some(d), _) => prompts(Path::new(d)),
        (Some("trace"), Some(d), Some(l)) => trace(Path::new(d), l).await,
        (Some("compare"), Some(x), Some(y)) => compare(x, y),
        (Some("profile"), Some(d), _) => profile(Path::new(d)).await,
        _ => Err("usage: rt_v3_gates (prompts <ckpt> | trace <ckpt> <label> | compare <a> <b> | profile <ckpt>)".into()),
    };
    if let Err(e) = r {
        eprintln!("rt_v3_gates: {e}");
        std::process::exit(1);
    }
}
