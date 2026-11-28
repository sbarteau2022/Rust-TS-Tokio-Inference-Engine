//! Hybrid Disk-FlatBuffers + SurrealDB KV tier.
//!
//! Heavy `f32` KV pages (.rtkv) and recurrent snapshots (.rtst) live in
//! `DiskBlobStore` (atomic write + fsync + rename, FlatBuffers-verified);
//! SurrealDB stores the lightweight graph, Q32.31-derived `atom_address`,
//! `rt_kv_layer_geometry`, and `rt_kv_block` index pointing at the disk URI.

use super::disk_blob::DiskBlobStore;
use super::kv_tier::{
    as_hash, block_address, check_address, KvTierConfig, LoadReport, Persisted,
    ADDRESS_GEOMETRY_MODEL, ADDRESS_GEOMETRY_VERSION,
};
use super::receipts::ReceiptLog;
use super::surreal::{hex, optional_string, record, sq, Digest, RecordId, SurrealStore};
use super::SinkStats;
use crate::rt::pages::BlockHash;
use crate::rt::scheduler::driver::{BlockRecord, PersistSink, RestoredBlock, StateRecord};
use serde_json::Value;
use sha2::{Digest as _, Sha256};
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::JoinHandle;

const GEOMETRY_SPACE: &str = "h3_t2_r12_v1";

pub struct DiskSurrealTier {
    store: SurrealStore,
    disk: DiskBlobStore,
    cfg: KvTierConfig,
    layout: Digest,
    ws: RecordId,
}

impl DiskSurrealTier {
    pub fn open(
        store: SurrealStore,
        disk_root: impl AsRef<Path>,
        cfg: KvTierConfig,
    ) -> Result<Self, String> {
        cfg.validate()?;
        let ws = RecordId::parse(cfg.workspace.clone())?;
        let need = ["rt/rt_0001_kv_tier", "hypermind/0009_immutable_tensor_kv"];
        let have = store.rows("SELECT version FROM schema_migration;")?;
        for v in need {
            if !have.iter().any(|r| r.get("version").and_then(Value::as_str) == Some(v)) {
                return Err(format!("schema migration {v} is not applied"));
            }
        }
        store.sql(&format!(
            "IF (SELECT * FROM {w}) = [] {{ CREATE {w} CONTENT {{ slug: {s} }} RETURN NONE; }};",
            w = record("workspace", &ws),
            s = sq(&cfg.workspace)
        ))?;
        let layout = cfg.layout_digest();
        let disk = DiskBlobStore::open(disk_root, cfg.clone())?;
        Ok(Self { store, disk, cfg, layout, ws })
    }

    fn key(&self, kind: &str, hash: &BlockHash) -> RecordId {
        let mut h = Sha256::new();
        h.update(b"rt-kv-key-v1");
        h.update((self.cfg.workspace.len() as u64).to_le_bytes());
        h.update(self.cfg.workspace.as_bytes());
        h.update((self.cfg.model_digest.as_str().len() as u64).to_le_bytes());
        h.update(self.cfg.model_digest.as_str().as_bytes());
        h.update((self.layout.as_str().len() as u64).to_le_bytes());
        h.update(self.layout.as_str().as_bytes());
        h.update(hash);
        let d = Digest::from_bytes(&h.finalize().into());
        RecordId::parse(format!("{kind}-{d}")).expect("hex key")
    }

    fn sub_key(base: &RecordId, kind: &str, a: u32, b: u32) -> RecordId {
        RecordId::parse(format!("{kind}-{}-{a}-{b}", &base.as_str()[base.as_str().len() - 48..])).expect("hex key")
    }

    pub fn persist_block(&self, rec: &BlockRecord) -> Result<Persisted, String> {
        let (blob_path, page_digest, disk_res) = self.disk.persist_block(rec)?;
        let receipt = match &disk_res {
            Persisted::Written { receipt, .. } | Persisted::AlreadyPresent { receipt } => receipt.clone(),
        };

        let block_id = self.key("rtkvb", &rec.hash);
        let existing = self.store.rows(&format!(
            "SELECT receipt_digest FROM {};",
            record("rt_kv_block", &block_id)
        ))?;
        if let Some(r) = existing.first() {
            let have = r.get("receipt_digest").and_then(Value::as_str).unwrap_or("");
            return if have == receipt.as_str() {
                Ok(Persisted::AlreadyPresent { receipt })
            } else {
                Err(format!("block {} already indexed with different receipt ({have})", hex(&rec.hash)))
            };
        }

        let session_id = self.key("rtkvs", &rec.hash);
        let atom_id = self.key("rtkva", &rec.hash);
        let addr_id = self.key("rtkvaddr", &rec.hash);
        let ws = record("workspace", &self.ws);
        let session = record("transformer_kv_session", &session_id);
        let addr = record("atom_address", &addr_id);
        let atom = record("atom", &atom_id);
        let hash_hex = hex(&rec.hash);

        let (h3, t2) = block_address(&rec.hash, rec.block_index);
        check_address(&h3, &t2)?;
        let max_heads = self.cfg.slots.iter().map(|s| s.kv_heads).max().unwrap_or(1);
        let max_dim = self.cfg.slots.iter().map(|s| s.head_dim).max().unwrap_or(1);
        let address_contract = Digest::sha256(
            format!("{ADDRESS_GEOMETRY_MODEL}/{ADDRESS_GEOMETRY_VERSION}/r=0.1+0.5*(0.35d+0.65ln(1+d))").as_bytes(),
        );
        let salience = 1.0 / (1.0 + f64::from(rec.block_index));
        let uri = format!("file://{}", blob_path.display());

        let mut geo_sql = String::new();
        let mut rows = 0u32;
        for (si, s) in self.cfg.slots.iter().enumerate() {
            let gid = Self::sub_key(&session_id, "rtkvg", si as u32, 0);
            geo_sql += &format!(
                "CREATE {} CONTENT {{ workspace: {ws}, session: {session}, layer: {}, kv_slot: {si}, kv_heads: {}, head_dim: {}, base_float: {} }} RETURN NONE; ",
                record("rt_kv_layer_geometry", &gid),
                s.model_layer,
                s.kv_heads,
                s.head_dim,
                s.base_float
            );
            rows += s.kv_heads;
        }

        let sql = format!(
            "BEGIN TRANSACTION; \
             CREATE {atom} CONTENT {{ workspace: {ws}, external_id: {ext}, content_kind: 'mixed', content_text: NONE, content_uri: {uri}, content_digest: {pd}, domain: 'rt.kv.prefix.disk', rank: 0, salience: {salience:?}, provenance: 'rt-engine v2 disk flatbuffer + surreal', taint: 'clean', pinned: false, current_address: {addr} }} RETURN NONE; \
             CREATE {addr} CONTENT {{ workspace: {ws}, atom: {atom}, h3_lorentz: [{h0:?}, {h1:?}, {h2:?}, {h3v:?}], t2_phase: [{p0:?}, {p1:?}], geometry_model: {gm}, geometry_version: {gv}, revision: 1, active: true, space: geometry_space:{GEOMETRY_SPACE} }} RETURN NONE; \
             CREATE {session} CONTENT {{ workspace: {ws}, model_id: {mid}, model_revision: 'rt-v2', model_digest: {md}, request_digest: {hh}, prefix_digest: {hh}, dtype: 'f32', layer_count: {lc}, kv_head_count: {max_heads}, head_dim: {max_dim}, geometry_space: geometry_space:{GEOMETRY_SPACE}, toroidal_phase_encoder_version: {pc}, tppe_configuration_digest: {td}, address_contract_digest: {ac}, tensor_contract_digest: {ld}, active: true }} RETURN NONE; \
             {geo_sql}\
             CREATE {blk} CONTENT {{ workspace: {ws}, session: {session}, atom: {atom}, address: {addr}, model_digest: {md}, layout_digest: {ld}, block_hash: {hh}, parent_hash: {ph}, block_index: {bi}, page_tokens: {pt}, tokens: [{toks}], cache_salt_hex: {salt}, page_rows: {rows}, page_digest: {pd}, receipt_digest: {rd} }} RETURN NONE; \
             COMMIT TRANSACTION;",
            ext = sq(&format!("rt-kv-block:{}:{hash_hex}", &self.layout.as_str()[..16])),
            uri = sq(&uri),
            pd = sq(page_digest.as_str()),
            h0 = h3[0],
            h1 = h3[1],
            h2 = h3[2],
            h3v = h3[3],
            p0 = t2[0],
            p1 = t2[1],
            gm = sq(ADDRESS_GEOMETRY_MODEL),
            gv = sq(ADDRESS_GEOMETRY_VERSION),
            mid = sq(&self.cfg.model_id),
            md = sq(self.cfg.model_digest.as_str()),
            hh = sq(&hash_hex),
            lc = self.cfg.layer_count,
            pc = sq(&self.cfg.position_contract),
            td = optional_string(self.cfg.tppe_digest.as_ref().map(Digest::as_str)),
            ac = sq(address_contract.as_str()),
            ld = sq(self.layout.as_str()),
            blk = record("rt_kv_block", &block_id),
            ph = optional_string(rec.parent.map(|p| hex(&p)).as_deref()),
            bi = rec.block_index,
            pt = self.cfg.page_tokens,
            toks = rec.tokens.iter().map(u32::to_string).collect::<Vec<_>>().join(", "),
            salt = sq(&hex(&rec.salt)),
            rd = sq(receipt.as_str()),
        );
        self.store.sql(&sql)?;
        Ok(Persisted::Written { receipt, rows })
    }

    pub fn persist_state(&self, rec: &StateRecord) -> Result<Persisted, String> {
        let (_, res) = self.disk.persist_state(rec)?;
        Ok(res)
    }

    pub fn load(&self, max_blocks: Option<usize>) -> Result<(Vec<RestoredBlock>, LoadReport), String> {
        let limit = max_blocks.map(|n| format!(" LIMIT {n}")).unwrap_or_default();
        let rows = self.store.rows(&format!(
            "SELECT block_hash, page_digest, receipt_digest FROM rt_kv_block WHERE workspace = {} AND model_digest = {} AND layout_digest = {} ORDER BY block_index ASC, block_hash ASC{limit};",
            record("workspace", &self.ws),
            sq(self.cfg.model_digest.as_str()),
            sq(self.layout.as_str())
        ))?;
        let mut rep = LoadReport { blocks_listed: rows.len() as u64, ..LoadReport::default() };
        let mut out = Vec::new();
        for row in rows {
            let hash_hex = row.get("block_hash").and_then(Value::as_str).unwrap_or("?").to_string();
            let res = (|| -> Result<RestoredBlock, String> {
                let hash = as_hash(&hash_hex)?;
                let decoded = self.disk.load_block(&hash)?;
                let want_pd = row.get("page_digest").and_then(Value::as_str).ok_or("page_digest missing")?;
                let want_rd = row.get("receipt_digest").and_then(Value::as_str).ok_or("receipt_digest missing")?;
                if decoded.page_digest.as_str() != want_pd || decoded.receipt.as_str() != want_rd {
                    return Err("disk FlatBuffer digests differ from SurrealDB index".into());
                }
                let state = self.disk.load_state_if_present(&hash)?;
                Ok(RestoredBlock {
                    hash: decoded.hash,
                    parent: decoded.parent,
                    tokens: decoded.tokens,
                    salt: decoded.salt,
                    page: decoded.page,
                    state,
                    node: None,
                })
            })();
            match res {
                Ok(b) => {
                    rep.with_state += u64::from(b.state.is_some());
                    out.push(b);
                }
                Err(e) => rep.rejected.push(format!("{hash_hex}: {e}")),
            }
        }
        rep.blocks_loaded = out.len() as u64;
        Ok((out, rep))
    }
}

enum Job {
    Block(BlockRecord),
    State(StateRecord),
}

pub struct DiskSurrealSink {
    tx: Option<mpsc::Sender<Job>>,
    worker: Option<JoinHandle<()>>,
    stats: Arc<Mutex<SinkStats>>,
}

impl DiskSurrealSink {
    pub fn start(tier: DiskSurrealTier, receipts: Option<PathBuf>) -> Result<Self, String> {
        let log = match &receipts {
            Some(p) => ReceiptLog::open(p)?,
            None => ReceiptLog::in_memory()?,
        };
        let stats = Arc::new(Mutex::new(SinkStats::default()));
        let st = stats.clone();
        let (tx, rx) = mpsc::channel::<Job>();
        let worker = std::thread::Builder::new()
            .name("rt-disk-kv-sink".into())
            .spawn(move || {
                let log = log;
                for job in rx {
                    let (kind, hash, res) = match &job {
                        Job::Block(b) => ("persist_block", hex(&b.hash), tier.persist_block(b)),
                        Job::State(s) => ("persist_state", hex(&s.hash), tier.persist_state(s)),
                    };
                    let mut s = st.lock().expect("sink stats");
                    let (outcome, digest, detail) = match &res {
                        Ok(Persisted::Written { receipt, rows }) => {
                            if kind == "persist_block" { s.blocks_written += 1; } else { s.states_written += 1; }
                            ("written", receipt.to_string(), format!("rows={rows}"))
                        }
                        Ok(Persisted::AlreadyPresent { receipt }) => {
                            if kind == "persist_block" { s.blocks_present += 1; } else { s.states_present += 1; }
                            ("already_present", receipt.to_string(), String::new())
                        }
                        Err(e) => {
                            s.failures += 1;
                            ("failed", String::new(), e.chars().take(500).collect())
                        }
                    };
                    drop(s);
                    if log.record(kind, &hash, outcome, &digest, &detail).is_err() {
                        st.lock().expect("sink stats").failures += 1;
                    }
                }
            })
            .map_err(|e| format!("spawn disk sink worker: {e}"))?;
        Ok(Self { tx: Some(tx), worker: Some(worker), stats })
    }

    pub fn stats_handle(&self) -> Arc<Mutex<SinkStats>> {
        self.stats.clone()
    }
}

impl PersistSink for DiskSurrealSink {
    fn block(&mut self, record: BlockRecord) {
        if let Some(tx) = &self.tx {
            if tx.send(Job::Block(record)).is_err() {
                self.stats.lock().expect("sink stats").failures += 1;
            }
        }
    }

    fn state(&mut self, record: StateRecord) {
        if let Some(tx) = &self.tx {
            if tx.send(Job::State(record)).is_err() {
                self.stats.lock().expect("sink stats").failures += 1;
            }
        }
    }
}

impl Drop for DiskSurrealSink {
    fn drop(&mut self) {
        self.tx.take();
        if let Some(w) = self.worker.take() {
            let _ = w.join();
        }
    }
}

pub fn restore_disk_surreal(
    tier: &DiskSurrealTier,
    max_blocks: Option<usize>,
    log: &ReceiptLog,
) -> Result<(Vec<RestoredBlock>, LoadReport), String> {
    let (blocks, rep) = tier.load(max_blocks)?;
    for b in &blocks {
        log.record("restore", &hex(&b.hash), "loaded", "", if b.state.is_some() { "state" } else { "" })?;
    }
    for r in &rep.rejected {
        let (h, why) = r.split_once(": ").unwrap_or(("?", r));
        log.record("restore", h, "rejected", "", why)?;
    }
    Ok((blocks, rep))
}
