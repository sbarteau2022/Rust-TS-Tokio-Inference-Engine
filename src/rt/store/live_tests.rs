//! Slice-1 gates against a real SurrealDB. `#[ignore]`d: they need a server.
//! Run them only through `scripts/rt_stores_gate.sh`, which starts a
//! throwaway in-memory SurrealDB with throwaway credentials on a free port,
//! sets `RT_GATE_SURREAL_{URL,USER,PASS}`, runs `--ignored`, and stops it.
//! They refuse to run against port 8000 (the live instance).

use super::kv_tier::{KvTier, KvTierConfig};
use super::receipts::ReceiptLog;
use super::surreal::{StoreConfig, SurrealStore};
use super::{restore, schema, SurrealSink};
use crate::rt::abi;
use crate::rt::determinism::Mode;
use crate::rt::discover::{frozen_tppe_arm_b, reference_test_model, ModelDesc};
use crate::rt::engine::{Engine, ExecutorKind, PoolConfig};
use crate::rt::policy::LruPolicy;
use crate::rt::scheduler::driver::{spawn, spawn_with, BlockRecord, PersistSink, Persistence, StateRecord};
use crate::rt::scheduler::{Completion, Request, RequestSampling, SchedulerConfig};
use serde_json::Value;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

static DB_SEQ: AtomicU32 = AtomicU32::new(0);

fn fresh_store() -> SurrealStore {
    let url = std::env::var("RT_GATE_SURREAL_URL").expect("run via scripts/rt_stores_gate.sh");
    assert!(!url.ends_with(":8000"), "live gates never touch the :8000 instance");
    let db = format!("gate_{}_{}", std::process::id(), DB_SEQ.fetch_add(1, Ordering::SeqCst));
    SurrealStore::connect(StoreConfig {
        endpoint: url,
        namespace: "rt_gate".into(),
        database: db,
        username: std::env::var("RT_GATE_SURREAL_USER").ok(),
        password: std::env::var("RT_GATE_SURREAL_PASS").ok(),
        allow_quarantined_core: false,
    })
    .unwrap()
}

fn pool(page_tokens: u32) -> PoolConfig {
    PoolConfig { page_tokens, page_count: 64, host_page_count: 0, snapshot_count: 16, max_in_flight: 2, executor: ExecutorKind::Reference }
}

fn sched(model: &ModelDesc, page_tokens: u32) -> SchedulerConfig {
    SchedulerConfig {
        page_tokens,
        page_count: 64,
        snapshot_count: 16,
        vocab_size: model.vocab_size,
        has_recurrent: model.has_recurrent(),
        mode: Mode::Deterministic,
        max_running: 4,
        max_seqs_per_step: 8,
        token_budget: 24,
        prefill_chunk: 6,
        prefix_cache: true,
    }
}

fn workload() -> Vec<Request> {
    let shared: Vec<u32> = (1..=13).map(|t| t * 7 % 500).collect();
    (1..=6u64)
        .map(|id| {
            let mut p = shared.clone();
            p.extend((0..id as u32).map(|k| 300 + k + id as u32));
            Request {
                id,
                prompt: p,
                max_new_tokens: 6 + id as u32 % 3,
                sampling: if id % 2 == 0 {
                    RequestSampling::Seeded { seed: 7, temperature: 0.9, top_p: 0.95, top_k: 40 }
                } else {
                    RequestSampling::Greedy
                },
                stop_tokens: vec![],
                cache_salt: b"reference".to_vec(),
            }
        })
        .collect()
}

async fn cold(model: &ModelDesc, r: Request) -> Completion {
    let engine = Arc::new(Engine::create(model, &pool(4)).unwrap());
    let (h, task) = spawn(engine, sched(model, 4), Box::new(LruPolicy::new())).unwrap();
    let c = h.generate(r).await.unwrap();
    drop(h);
    task.await.unwrap().unwrap();
    c
}

/// Gemma-like toy: different kv_heads / head_dim per layer, a sliding layer,
/// a KV-sharing layer and a recurrent layer.
fn mixed_geometry() -> ModelDesc {
    let mut m = reference_test_model();
    let base = m.layers[0];
    let mut wide = base;
    wide.q_heads = 2;
    wide.kv_heads = 1;
    wide.head_dim = 16;
    wide.rope_dims = 16;
    wide.rope_freq_dims = 16;
    wide.attn_scale = 0.25;
    let mut shared = wide;
    shared.kv_source = 1;
    let mut sliding = base;
    sliding.kind = abi::RT_LAYER_SLIDING_ATTENTION;
    sliding.window = 6;
    m.layers = vec![base, wide, m.layers[2], shared, sliding];
    m
}

#[derive(Default)]
struct Mem {
    blocks: Vec<BlockRecord>,
    states: Vec<StateRecord>,
}

/// Sends every record to the store and keeps an in-memory copy for the
/// byte-exact comparison.
struct Tee(SurrealSink, Arc<Mutex<Mem>>);
impl PersistSink for Tee {
    fn block(&mut self, r: BlockRecord) {
        self.1.lock().unwrap().blocks.push(r.clone());
        self.0.block(r);
    }
    fn state(&mut self, r: StateRecord) {
        self.1.lock().unwrap().states.push(r.clone());
        self.0.state(r);
    }
}

fn count(store: &SurrealStore, table: &str) -> u64 {
    let r = store.one(&format!("SELECT count() AS n FROM {table} GROUP ALL;")).unwrap();
    r.as_array().and_then(|a| a.first()).and_then(|x| x.get("n")).and_then(Value::as_u64).unwrap_or(0)
}

/// Gate S1: schema applies once on an empty DB, is idempotent, and the runner
/// refuses a non-empty DB it did not migrate.
#[test]
#[ignore]
fn s1_schema_applies_idempotently_and_refuses_foreign_dbs() {
    let store = fresh_store();
    let r = schema::apply(&store).unwrap();
    assert_eq!(r.applied.len(), 13, "{r:?}");
    let r = schema::apply(&store).unwrap();
    assert_eq!((r.applied.len(), r.already.len()), (0, 13));
    let foreign = fresh_store();
    foreign.sql("DEFINE TABLE somebody_elses SCHEMALESS; CREATE somebody_elses:x SET a = 1;").unwrap();
    let e = schema::apply(&foreign).unwrap_err();
    assert!(e.contains("refusing"), "{e}");
    assert_eq!(count(&foreign, "somebody_elses"), 1, "nothing touched");
}

async fn restart_gate(model: ModelDesc, name: &str) {
    let store = fresh_store();
    schema::apply(&store).unwrap();
    let mem = Arc::new(Mutex::new(Mem::default()));

    // Run 1: persist everything the prefix cache admits.
    let engine = Arc::new(Engine::create(&model, &pool(4)).unwrap());
    let cfg = KvTierConfig::from_engine(&engine, &model, "rt-gate", name).unwrap();
    let sink = SurrealSink::start(KvTier::open(store.clone(), cfg.clone()).unwrap(), None).unwrap();
    let stats1 = sink.stats_handle();
    let p = Persistence { restore: Vec::new(), sink: Box::new(Tee(sink, mem.clone())) };
    let (h, task, _) = spawn_with(engine, sched(&model, 4), Box::new(LruPolicy::new()), Some(p)).unwrap();
    for r in workload() {
        h.generate(r).await.unwrap();
    }
    drop(h);
    let s1 = task.await.unwrap().unwrap(); // drops the sink -> flushes the queue
    let st1 = *stats1.lock().unwrap();
    let mem = Arc::try_unwrap(mem).ok().unwrap().into_inner().unwrap();
    assert_eq!(st1.failures, 0, "{name}: {st1:?}");
    assert_eq!(st1.blocks_written, mem.blocks.len() as u64);
    assert_eq!(st1.states_written, mem.states.len() as u64);
    assert_eq!(count(&store, "rt_kv_block"), st1.blocks_written);
    let rows_per_block: u64 = cfg.slots.iter().map(|s| u64::from(s.kv_heads)).sum();
    assert_eq!(count(&store, "transformer_kv_page"), st1.blocks_written * rows_per_block);
    assert_eq!(count(&store, "atom_address"), st1.blocks_written);
    // Addresses read back from the DB lie on H3 (x) T2, and every page row
    // points at its block's address and atom (the KV is nested in the mind).
    for a in store.rows("SELECT h3_lorentz, t2_phase, atom FROM atom_address;").unwrap() {
        let f = |k: &str| -> Vec<f64> { a.get(k).and_then(Value::as_array).unwrap().iter().map(|x| x.as_f64().unwrap()).collect() };
        let (h3, t2) = (f("h3_lorentz"), f("t2_phase"));
        super::kv_tier::check_address(&[h3[0], h3[1], h3[2], h3[3]], &[t2[0], t2[1]]).unwrap();
    }
    let orphans = store
        .rows("SELECT id FROM transformer_kv_page WHERE address.atom != trajectory_atoms[0] OR address.atom.current_address != address;")
        .unwrap();
    assert!(orphans.is_empty(), "{name}: page rows not nested under their block atom: {}", orphans.len());
    if model.has_recurrent() {
        assert!(st1.states_written > 0);
        assert_eq!(st1.states_written, s1.cached_snapshots);
    }

    // Byte-exact: every stored block re-assembles to the bytes the engine had.
    let log = ReceiptLog::in_memory().unwrap();
    let engine2 = Arc::new(Engine::create(&model, &pool(4)).unwrap());
    let tier2_cfg = KvTierConfig::from_engine(&engine2, &model, "rt-gate", name).unwrap();
    assert_eq!(tier2_cfg, cfg, "same model and pool -> same tier identity");
    let tier2 = KvTier::open(store.clone(), tier2_cfg).unwrap();
    let (blocks, rep) = restore(&tier2, None, &log).unwrap();
    assert!(rep.rejected.is_empty(), "{name}: {:?}", rep.rejected);
    assert_eq!(blocks.len(), mem.blocks.len());
    for b in &blocks {
        let orig = mem.blocks.iter().find(|o| o.hash == b.hash).expect("stored block was recorded");
        let same = orig.page.iter().zip(&b.page).all(|(x, y)| x.to_bits() == y.to_bits());
        assert!(same && orig.page.len() == b.page.len(), "{name}: page bytes differ after round trip");
        assert_eq!((orig.parent, &orig.tokens, &orig.salt), (b.parent, &b.tokens, &b.salt));
        let st = mem.states.iter().find(|s| s.hash == b.hash).map(|s| &s.state);
        assert_eq!(st.map(|v| v.iter().map(|x| x.to_bits()).collect::<Vec<_>>()),
                   b.state.as_ref().map(|v| v.iter().map(|x| x.to_bits()).collect::<Vec<_>>()));
    }
    assert_eq!(log.all().unwrap().len(), blocks.len());

    // Run 2: restart warm equals cold.
    let sink2 = SurrealSink::start(KvTier::open(store.clone(), KvTierConfig::from_engine(&engine2, &model, "rt-gate", name).unwrap()).unwrap(), None).unwrap();
    let stats2 = sink2.stats_handle();
    let p = Persistence { restore: blocks.clone(), sink: Box::new(sink2) };
    let (h, task, rr) = spawn_with(engine2, sched(&model, 4), Box::new(LruPolicy::new()), Some(p)).unwrap();
    assert_eq!((rr.adopted, rr.refused), (blocks.len() as u64, 0), "{name}: {rr:?}");
    let mut first = true;
    for r in workload() {
        let warm = h.generate(r.clone()).await.unwrap();
        assert_eq!(warm.tokens, cold(&model, r).await.tokens, "{name}: request {} changed after restart", warm.id);
        if first {
            assert!(warm.prefix_hit_tokens > 0, "{name}: first request after restart must hit restored blocks");
            first = false;
        }
    }
    drop(h);
    task.await.unwrap().unwrap();
    assert_eq!(stats2.lock().unwrap().failures, 0);
}

#[tokio::test]
#[ignore]
async fn s2_restart_attention_only() {
    let mut m = reference_test_model();
    m.layers[2] = m.layers[0];
    m.recurrent_state_bytes = 0;
    restart_gate(m, "attention-only").await;
}

#[tokio::test]
#[ignore]
async fn s2_restart_hybrid() {
    restart_gate(reference_test_model(), "hybrid").await;
}

#[tokio::test]
#[ignore]
async fn s2_restart_tppe_arm() {
    restart_gate(reference_test_model().with_tppe(frozen_tppe_arm_b()), "hybrid-tppe").await;
}

#[tokio::test]
#[ignore]
async fn s2_restart_mixed_geometry_with_kv_sharing() {
    restart_gate(mixed_geometry(), "mixed-geometry").await;
}

/// Gate S3: integrity. Stored payloads are immutable; a missing page row
/// rejects that block (never adopted) and orphans its descendants, and the
/// restart stays exact; a different layout sees nothing.
#[tokio::test]
#[ignore]
async fn s3_integrity_and_partial_loss() {
    let mut model = reference_test_model();
    model.layers[2] = model.layers[0];
    model.recurrent_state_bytes = 0;
    let store = fresh_store();
    schema::apply(&store).unwrap();
    let engine = Arc::new(Engine::create(&model, &pool(4)).unwrap());
    let cfg = KvTierConfig::from_engine(&engine, &model, "rt-gate", "integrity").unwrap();
    let sink = SurrealSink::start(KvTier::open(store.clone(), cfg.clone()).unwrap(), None).unwrap();
    let p = Persistence { restore: Vec::new(), sink: Box::new(sink) };
    let (h, task, _) = spawn_with(engine, sched(&model, 4), Box::new(LruPolicy::new()), Some(p)).unwrap();
    for r in workload() {
        h.generate(r).await.unwrap();
    }
    drop(h);
    task.await.unwrap().unwrap();

    // READONLY payloads (hypermind 0009 / rt_0001).
    let e = store.sql("UPDATE transformer_kv_page SET key_tensor = b\"00\" RETURN NONE;");
    assert!(e.is_err(), "payload must be immutable");
    let e = store.sql("UPDATE rt_kv_block SET tokens = [1] RETURN NONE;");
    assert!(e.is_err(), "block identity must be immutable");

    // Delete one page row of block_index 1 (the shared prefix's 2nd block).
    let victim = store
        .rows("SELECT session, block_hash FROM rt_kv_block WHERE block_index = 1 LIMIT 1;")
        .unwrap()
        .remove(0);
    let session = super::kv_tier::norm_ref(victim.get("session").and_then(Value::as_str).unwrap());
    let key = session.split_once(':').unwrap().1;
    store
        .sql(&format!("DELETE transformer_kv_page WHERE session = transformer_kv_session:`{key}` AND kv_head = 0 AND layer = 0;"))
        .unwrap();
    assert_eq!(count(&store, "transformer_kv_page") % 2, 1, "exactly one row deleted");

    // Tamper: replace one row of a leaf block with flipped key bytes but the
    // original digests and receipt (what a bit-rotted or forged row looks like).
    let leaf = store
        .rows("SELECT session FROM rt_kv_block ORDER BY block_index DESC LIMIT 1;")
        .unwrap()
        .remove(0);
    let leaf_key = super::kv_tier::norm_ref(leaf.get("session").and_then(Value::as_str).unwrap()).split_once(':').unwrap().1.to_string();
    let row = store
        .rows(&format!("SELECT * FROM transformer_kv_page WHERE session = transformer_kv_session:`{leaf_key}` AND kv_head = 1 LIMIT 1;"))
        .unwrap()
        .remove(0);
    let g = |k: &str| row.get(k).cloned().unwrap();
    let mut key = super::surreal::json_bytes(row.get("key_tensor"), "k").unwrap();
    key[0] ^= 0x40;
    let val = super::surreal::json_bytes(row.get("value_tensor"), "v").unwrap();
    let rid = super::kv_tier::norm_ref(g("id").as_str().unwrap());
    let raw_atom = super::kv_tier::norm_ref(g("trajectory_atoms")[0].as_str().unwrap());
    let raw_addr = super::kv_tier::norm_ref(g("address").as_str().unwrap());
    let bt = |r: &str| {
        let (t, k) = r.split_once(':').unwrap();
        format!("{t}:`{k}`")
    };
    store
        .sql(&format!(
            "DELETE {rid}; CREATE {rid} CONTENT {{ workspace: workspace:`rt-gate`, session: transformer_kv_session:`{leaf_key}`, layer: {l}, kv_head: 1, token_start: {s}, token_end: {e}, tensor_shape: {shape}, dtype: 'f32', layout: 'token_major', key_tensor: {k}, value_tensor: {v}, key_digest: {kd}, value_digest: {vd}, key_bytes: {kb}, value_bytes: {vb}, address: {addr}, trajectory_atoms: [{atom}], receipt_digest: {rd}, revision: 1, hits: 0, active: true }} RETURN NONE;",
            rid = bt(&rid),
            l = g("layer"),
            s = g("token_start"),
            e = g("token_end"),
            shape = g("tensor_shape"),
            k = super::surreal::bytes_literal(&key),
            v = super::surreal::bytes_literal(&val),
            kd = g("key_digest"),
            vd = g("value_digest"),
            kb = key.len(),
            vb = val.len(),
            addr = bt(&raw_addr),
            atom = bt(&raw_atom),
            rd = g("receipt_digest"),
        ))
        .unwrap();

    let engine2 = Arc::new(Engine::create(&model, &pool(4)).unwrap());
    let tier = KvTier::open(store.clone(), KvTierConfig::from_engine(&engine2, &model, "rt-gate", "integrity").unwrap()).unwrap();
    let log = ReceiptLog::in_memory().unwrap();
    let (blocks, rep) = restore(&tier, None, &log).unwrap();
    assert_eq!(rep.rejected.len(), 2, "{:?}", rep.rejected);
    assert!(rep.rejected.iter().any(|r| r.contains("page rows")), "deleted row: {:?}", rep.rejected);
    assert!(rep.rejected.iter().any(|r| r.contains("K/V digest mismatch")), "tampered row: {:?}", rep.rejected);
    assert!(log.all().unwrap().iter().any(|r| r.outcome == "rejected"));
    let p = Persistence { restore: blocks.clone(), sink: Box::new(SurrealSink::start(tier, None).unwrap()) };
    let (h, task, rr) = spawn_with(engine2, sched(&model, 4), Box::new(LruPolicy::new()), Some(p)).unwrap();
    assert!(rr.refused >= 1, "descendants of the rejected block are orphans: {rr:?}");
    for r in workload() {
        let warm = h.generate(r.clone()).await.unwrap();
        assert_eq!(warm.tokens, cold(&model, r).await.tokens, "partial loss must not change outputs");
    }
    drop(h);
    task.await.unwrap().unwrap();

    // Another page size is another layout: nothing is offered.
    let engine8 = Engine::create(&model, &pool(8)).unwrap();
    let tier8 = KvTier::open(store.clone(), KvTierConfig::from_engine(&engine8, &model, "rt-gate", "integrity").unwrap()).unwrap();
    assert_eq!(tier8.load(None).unwrap().0.len(), 0);
}

/// Gate S4: Disk FlatBuffers (.rtkv / .rtst) + SurrealDB metadata index.
#[tokio::test]
#[ignore]
async fn s4_disk_flatbuffers_plus_surreal_restart() {
    use super::{restore_disk_surreal, DiskSurrealSink, DiskSurrealTier};
    let model = reference_test_model();
    let store = fresh_store();
    schema::apply(&store).unwrap();
    let disk_root = std::env::temp_dir().join(format!("rt-gate-s4-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&disk_root);

    let engine = Arc::new(Engine::create(&model, &pool(4)).unwrap());
    let cfg = KvTierConfig::from_engine(&engine, &model, "rt-gate", "disk-hybrid").unwrap();
    let tier = DiskSurrealTier::open(store.clone(), &disk_root, cfg.clone()).unwrap();
    let sink = DiskSurrealSink::start(tier, None).unwrap();
    let stats1 = sink.stats_handle();
    let p = Persistence { restore: Vec::new(), sink: Box::new(sink) };
    let (h, task, _) = spawn_with(engine, sched(&model, 4), Box::new(LruPolicy::new()), Some(p)).unwrap();
    for r in workload() {
        h.generate(r).await.unwrap();
    }
    drop(h);
    let s1 = task.await.unwrap().unwrap();
    let st1 = *stats1.lock().unwrap();
    assert_eq!(st1.failures, 0, "{st1:?}");
    assert!(st1.blocks_written > 0);
    assert_eq!(st1.states_written, s1.cached_snapshots);
    assert_eq!(count(&store, "transformer_kv_page"), 0, "heavy tensors live on disk, not in SurrealDB");
    assert_eq!(count(&store, "rt_kv_block"), st1.blocks_written);

    let engine2 = Arc::new(Engine::create(&model, &pool(4)).unwrap());
    let tier2 = DiskSurrealTier::open(store.clone(), &disk_root, KvTierConfig::from_engine(&engine2, &model, "rt-gate", "disk-hybrid").unwrap()).unwrap();
    let log = ReceiptLog::in_memory().unwrap();
    let (blocks, rep) = restore_disk_surreal(&tier2, None, &log).unwrap();
    assert!(rep.rejected.is_empty(), "{:?}", rep.rejected);
    assert_eq!(blocks.len() as u64, st1.blocks_written);

    let sink2 = DiskSurrealSink::start(tier2, None).unwrap();
    let p2 = Persistence { restore: blocks, sink: Box::new(sink2) };
    let (h, task, rr) = spawn_with(engine2, sched(&model, 4), Box::new(LruPolicy::new()), Some(p2)).unwrap();
    assert_eq!((rr.adopted, rr.refused), (st1.blocks_written, 0), "{rr:?}");
    let mut first = true;
    for r in workload() {
        let warm = h.generate(r.clone()).await.unwrap();
        assert_eq!(warm.tokens, cold(&model, r).await.tokens);
        if first {
            assert!(warm.prefix_hit_tokens > 0);
            first = false;
        }
    }
    drop(h);
    task.await.unwrap().unwrap();
    let _ = std::fs::remove_dir_all(&disk_root);
}
