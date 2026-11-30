//! Prefix-cache KV tier in the hypermind SurrealDB schema. PROPOSED.
//! Design: docs/RT_STORES_INTEGRATION_DESIGN.md (slice 1).
//!
//! One cached block (chain hash `h`) becomes, in one transaction:
//!   atom                  `rtkva-…`  external_id `rt-kv-block:<h>`, the block's mind atom
//!   atom_address          `rtkvaddr-…` H3 x T2 address of that atom (see `block_address`)
//!   transformer_kv_session `rtkvs-…` request_digest = prefix_digest = h
//!   rt_kv_layer_geometry  one per KV slot (layer, kv_heads, head_dim, base)
//!   transformer_kv_page   one per (KV-owning layer, kv_head): K and V as f32
//!                         token_major bytes [page_tokens][head_dim], digests,
//!                         receipt, address -> the atom_address above,
//!                         trajectory_atoms = [the atom]
//!   rt_kv_block           chain link, tokens, salt, layout, page digest, receipt
//! and, for hybrid models, `rt_kv_block_state` with the snapshot bytes.
//!
//! Restore reads them back, checks every digest and receipt, re-assembles the
//! engine page bit for bit, and hands `RestoredBlock`s to the driver, whose
//! core recomputes the chain hash before adopting anything.
//!
//! Model agnostic: geometry comes from the engine's KV slots (discovery);
//! nothing here assumes a head count, head_dim, layer count or position scheme.

use super::surreal::{bytes_literal, hex, json_bytes, optional_string, record, record_ref, sq, unhex, Digest, RecordId, SurrealStore};
use crate::cordic::q32_31::{LorentzVector, Q32_31};
use crate::rt::abi::{self, rt_kv_slot_desc};
use crate::rt::discover::ModelDesc;
use crate::rt::engine::Engine;
use crate::rt::pages::BlockHash;
use crate::rt::scheduler::driver::{BlockRecord, RestoredBlock, StateRecord};
use serde_json::Value;
use sha2::{Digest as _, Sha256};

/// Address contract for slice 1 (see `block_address`). Changing the formula
/// requires a new version string; old addresses stay (immutable, 0006).
pub const ADDRESS_GEOMETRY_VERSION: &str = "rt-kv-depth-prior-v1";
pub const ADDRESS_GEOMETRY_MODEL: &str = "lorentz4-plus-torus2";
const GEOMETRY_SPACE: &str = "h3_t2_r12_v1";

#[derive(Clone, Debug, PartialEq)]
pub struct KvTierConfig {
    /// Workspace slug (also its record key).
    pub workspace: String,
    pub model_id: String,
    pub model_digest: Digest,
    pub layer_count: u32,
    pub page_tokens: u32,
    pub page_floats: u64,
    pub snapshot_floats: u64,
    /// Element dtype of stored pages (`RT_DTYPE_F32` or `RT_DTYPE_BF16`): the engine pool's own dtype (B1).
    pub page_dtype: u32,
    /// Element dtype of stored snapshots.
    pub snapshot_dtype: u32,
    pub slots: Vec<rt_kv_slot_desc>,
    /// "none", "rope" or "tppe:arm=<a>:law=<l>" (the model's own scheme).
    pub position_contract: String,
    pub tppe_digest: Option<Digest>,
}

fn put_u32(h: &mut Sha256, v: u32) {
    h.update(v.to_le_bytes());
}
fn put_u64(h: &mut Sha256, v: u64) {
    h.update(v.to_le_bytes());
}
fn put_str(h: &mut Sha256, s: &str) {
    put_u64(h, s.len() as u64);
    h.update(s.as_bytes());
}
fn finish(h: Sha256) -> Digest {
    Digest::from_bytes(&h.finalize().into())
}

fn tppe_digest(t: &abi::rt_tppe_desc) -> Digest {
    let mut h = Sha256::new();
    h.update(b"rt-tppe-desc-v1");
    put_u32(&mut h, t.arm);
    put_u32(&mut h, t.radial_law);
    for v in [
        t.omega_fast, t.omega_slow, t.coupling_fast, t.coupling_slow, t.drive_fast, t.drive_slow, t.radial_start,
        t.radial_span, t.radial_gain, t.multiscale_base,
    ] {
        h.update(v.to_le_bytes());
    }
    finish(h)
}

/// Identity of everything that determines K/V bytes: weights identity plus
/// every layer descriptor field and the TPPE descriptor.
pub fn model_digest(model: &ModelDesc) -> Digest {
    let mut h = Sha256::new();
    h.update(b"rt-model-v1");
    h.update(model.weights_sha256);
    put_u32(&mut h, model.hidden_size);
    put_u32(&mut h, model.vocab_size);
    put_u32(&mut h, model.dtype);
    put_u64(&mut h, model.recurrent_state_bytes);
    put_u64(&mut h, model.layers.len() as u64);
    for l in &model.layers {
        for v in [
            l.kind, l.mlp_kind, l.window, l.position_scheme, l.q_heads, l.kv_heads, l.head_dim, l.rope_dims, l.rope_split,
            l.rope_freq_dims, l.rope_layout,
        ] {
            put_u32(&mut h, v);
        }
        h.update(l.kv_source.to_le_bytes());
        h.update(l.rope_theta.to_le_bytes());
        h.update(l.attn_scale.to_le_bytes());
        put_u64(&mut h, l.state_bytes);
    }
    match &model.tppe {
        Some(t) => h.update(tppe_digest(t).as_str().as_bytes()),
        None => h.update(b"no-tppe"),
    }
    finish(h)
}

impl KvTierConfig {
    /// Geometry from the live engine, identity from the discovered model.
    pub fn from_engine(engine: &Engine, model: &ModelDesc, workspace: &str, model_id: &str) -> Result<Self, String> {
        RecordId::parse(workspace)?;
        let caps = engine.caps();
        let slots = engine.kv_slots().map_err(|e| e.to_string())?;
        let position_contract = if model.layers.iter().any(|l| l.position_scheme == abi::RT_POS_TPPE) {
            let t = model.tppe.as_ref().ok_or("TPPE layer without a TPPE descriptor")?;
            format!("tppe:arm={}:law={}", t.arm, t.radial_law)
        } else if model.layers.iter().any(|l| l.position_scheme == abi::RT_POS_ROPE) {
            "rope".into()
        } else {
            "none".into()
        };
        Ok(Self {
            workspace: workspace.into(),
            model_id: model_id.into(),
            model_digest: model_digest(model),
            layer_count: model.layers.len() as u32,
            page_tokens: caps.page_tokens,
            page_floats: engine.page_floats() as u64,
            snapshot_floats: engine.snapshot_floats() as u64,
            page_dtype: engine.page_dtype(),
            snapshot_dtype: engine.snapshot_dtype(),
            slots,
            position_contract,
            tppe_digest: model.tppe.as_ref().map(tppe_digest),
        })
    }

    /// Identity of the page byte layout (a restore needs an exact match).
    pub fn layout_digest(&self) -> Digest {
        let mut h = Sha256::new();
        h.update(b"rt-kv-layout-v2");
        put_u32(&mut h, self.page_tokens);
        put_u64(&mut h, self.page_floats);
        put_u64(&mut h, self.snapshot_floats);
        put_u32(&mut h, self.page_dtype);
        put_u32(&mut h, self.snapshot_dtype);
        put_u64(&mut h, self.slots.len() as u64);
        for s in &self.slots {
            put_u64(&mut h, s.base_float);
            put_u32(&mut h, s.kv_heads);
            put_u32(&mut h, s.head_dim);
            put_u32(&mut h, s.model_layer);
        }
        finish(h)
    }

    pub(super) fn validate(&self) -> Result<(), String> {
        for d in [self.page_dtype, self.snapshot_dtype] {
            if d != abi::RT_DTYPE_F32 && d != abi::RT_DTYPE_BF16 {
                return Err(format!("unsupported stored dtype {d} (need RT_DTYPE_F32 or RT_DTYPE_BF16)"));
            }
        }
        if self.page_tokens == 0 || self.slots.is_empty() {
            return Err("KV tier needs page_tokens > 0 and at least one KV slot".into());
        }
        let mut base = 0u64;
        for s in &self.slots {
            if s.base_float != base || s.kv_heads == 0 || s.head_dim == 0 || s.model_layer >= self.layer_count {
                return Err("KV slots are not a contiguous, valid layout".into());
            }
            base += 2 * u64::from(self.page_tokens) * u64::from(s.kv_heads) * u64::from(s.head_dim);
        }
        if base != self.page_floats {
            return Err(format!("KV slots cover {base} floats, page has {}", self.page_floats));
        }
        Ok(())
    }
}

/// Canonical Q32.31 placement of a block atom in H3 x T2 (RC1 / RC4).
/// Radius is capped at 11 (`Q32_31::MAX_RADIUS`); coordinates use hyperbolic
/// and pi-unit circular CORDIC.
pub fn block_address_q3231(hash: &BlockHash, depth: u32) -> (LorentzVector, [Q32_31; 2]) {
    let d = f64::from(depth);
    let r_f = (0.1 + 0.5 * (0.35 * d + 0.65 * d.ln_1p())).min(11.0);
    let r_q = Q32_31::from_f64(r_f);
    let comp = |i: usize| {
        let v = u32::from_le_bytes([hash[i], hash[i + 1], hash[i + 2], hash[i + 3]]);
        f64::from(v) / f64::from(u32::MAX) * 2.0 - 1.0
    };
    let mut u = [comp(0), comp(4), comp(8)];
    let n = (u[0] * u[0] + u[1] * u[1] + u[2] * u[2]).sqrt();
    if n < 1e-9 {
        u = [1.0, 0.0, 0.0];
    } else {
        for c in &mut u {
            *c /= n;
        }
    }
    let dir_q = [Q32_31::from_f64(u[0]), Q32_31::from_f64(u[1]), Q32_31::from_f64(u[2])];
    let h3_q = LorentzVector::from_radial(r_q, dir_q);
    let phase_pi = |i: usize| {
        let v = u32::from_le_bytes([hash[i], hash[i + 1], hash[i + 2], hash[i + 3]]);
        // Map [0, 2^32) -> [0, 2) pi-units in Q32.31
        Q32_31(i64::from(v))
    };
    (h3_q, [phase_pi(12), phase_pi(16)])
}

/// Derived float view of [`block_address_q3231`] for SurrealDB compatibility.
pub fn block_address(hash: &BlockHash, depth: u32) -> ([f64; 4], [f64; 2]) {
    let (h3_q, t2_pi_q) = block_address_q3231(hash, depth);
    let pi = std::f64::consts::PI;
    (h3_q.to_f64(), [t2_pi_q[0].to_f64() * pi, t2_pi_q[1].to_f64() * pi])
}

/// Hyperboloid membership check used before every address write.
pub fn check_address(h3: &[f64; 4], t2: &[f64; 2]) -> Result<(), String> {
    if !h3.iter().chain(t2).all(|v| v.is_finite()) {
        return Err("address coordinates must be finite".into());
    }
    if h3[0] <= 0.0 {
        return Err("Lorentz time component must be positive".into());
    }
    let q = -h3[0] * h3[0] + h3[1] * h3[1] + h3[2] * h3[2] + h3[3] * h3[3];
    if (q + 1.0).abs() > 1e-9 * h3[0] * h3[0] {
        return Err(format!("point is off the hyperboloid (Minkowski norm {q})"));
    }
    if t2.iter().any(|p| !(0.0..std::f64::consts::TAU).contains(p)) {
        return Err("torus phases must lie in [0, 2pi)".into());
    }
    Ok(())
}

pub(super) fn f32_bytes(xs: &[f32]) -> Vec<u8> {
    xs.iter().flat_map(|x| x.to_le_bytes()).collect()
}

pub(super) fn bytes_f32(b: &[u8]) -> Result<Vec<f32>, String> {
    if !b.len().is_multiple_of(4) {
        return Err("f32 payload length is not a multiple of 4".into());
    }
    Ok(b.as_chunks::<4>().0.iter().map(|c| f32::from_le_bytes(*c)).collect())
}

/// K or V of one (slot, head) as token_major [page_tokens][head_dim].
fn extract(page: &[f32], s: &rt_kv_slot_desc, pt: u32, kv: u32, head: u32) -> Vec<f32> {
    let (kvh, hd) = (u64::from(s.kv_heads), u64::from(s.head_dim));
    let mut out = Vec::with_capacity((u64::from(pt) * hd) as usize);
    for t in 0..u64::from(pt) {
        let off = s.base_float + ((u64::from(kv) * u64::from(pt) + t) * kvh + u64::from(head)) * hd;
        out.extend_from_slice(&page[off as usize..(off + hd) as usize]);
    }
    out
}

fn insert(page: &mut [f32], s: &rt_kv_slot_desc, pt: u32, kv: u32, head: u32, data: &[f32]) {
    let (kvh, hd) = (u64::from(s.kv_heads), u64::from(s.head_dim));
    for t in 0..u64::from(pt) {
        let off = s.base_float + ((u64::from(kv) * u64::from(pt) + t) * kvh + u64::from(head)) * hd;
        let src = (t * hd) as usize;
        page[off as usize..(off + hd) as usize].copy_from_slice(&data[src..src + hd as usize]);
    }
}

fn page_receipt(session: &str, layer: u32, head: u32, start: u64, end: u64, kd: &Digest, vd: &Digest) -> Digest {
    let mut h = Sha256::new();
    h.update(b"rt-kv-page-v1");
    put_str(&mut h, session);
    put_u32(&mut h, layer);
    put_u32(&mut h, head);
    put_u64(&mut h, start);
    put_u64(&mut h, end);
    put_str(&mut h, kd.as_str());
    put_str(&mut h, vd.as_str());
    finish(h)
}

#[allow(clippy::too_many_arguments)]
fn block_receipt(
    model: &Digest,
    layout: &Digest,
    hash: &BlockHash,
    parent: Option<&BlockHash>,
    index: u32,
    tokens: &[u32],
    salt: &[u8],
    page_digest: &Digest,
    page_receipts: &[Digest],
) -> Digest {
    let mut h = Sha256::new();
    h.update(b"rt-kv-block-v1");
    put_str(&mut h, model.as_str());
    put_str(&mut h, layout.as_str());
    h.update(hash);
    h.update(parent.copied().unwrap_or([0u8; 32]));
    put_u32(&mut h, index);
    put_u64(&mut h, tokens.len() as u64);
    for t in tokens {
        put_u32(&mut h, *t);
    }
    put_u64(&mut h, salt.len() as u64);
    h.update(salt);
    put_str(&mut h, page_digest.as_str());
    for r in page_receipts {
        put_str(&mut h, r.as_str());
    }
    finish(h)
}

/// Record links come back as `table:key`, `table:⟨key⟩` or `table:\`key\``
/// depending on the key's characters; compare in the plain form.
pub fn norm_ref(s: &str) -> String {
    s.replace(['⟨', '⟩', '`'], "")
}

pub(super) fn as_hash(s: &str) -> Result<BlockHash, String> {
    let v = unhex(s)?;
    v.try_into().map_err(|_| "block hash must be 32 bytes".to_string())
}

/// What `persist_block` did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Persisted {
    Written { receipt: Digest, rows: u32 },
    /// Same block with the same receipt already stored (idempotent).
    AlreadyPresent { receipt: Digest },
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LoadReport {
    pub blocks_listed: u64,
    pub blocks_loaded: u64,
    pub with_state: u64,
    /// Rejected by a digest, receipt, geometry or shape check (never adopted).
    pub rejected: Vec<String>,
}

pub struct KvTier {
    store: SurrealStore,
    cfg: KvTierConfig,
    layout: Digest,
    ws: RecordId,
}

impl KvTier {
    /// Ensure the workspace row exists; the schema must already be applied.
    pub fn open(store: SurrealStore, cfg: KvTierConfig) -> Result<Self, String> {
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
        Ok(Self { store, cfg, layout, ws })
    }

    pub fn config(&self) -> &KvTierConfig {
        &self.cfg
    }

    pub fn layout_digest(&self) -> &Digest {
        &self.layout
    }

    /// Deterministic record key for this block under this model and layout.
    fn key(&self, kind: &str, hash: &BlockHash) -> RecordId {
        let mut h = Sha256::new();
        h.update(b"rt-kv-key-v1");
        put_str(&mut h, &self.cfg.workspace);
        put_str(&mut h, self.cfg.model_digest.as_str());
        put_str(&mut h, self.layout.as_str());
        h.update(hash);
        RecordId::parse(format!("{kind}-{}", finish(h))).expect("hex key")
    }

    fn sub_key(base: &RecordId, kind: &str, a: u32, b: u32) -> RecordId {
        RecordId::parse(format!("{kind}-{}-{a}-{b}", &base.as_str()[base.as_str().len() - 48..])).expect("hex key")
    }

    pub fn persist_block(&self, rec: &BlockRecord) -> Result<Persisted, String> {
        let c = &self.cfg;
        if rec.page.len() as u64 != c.page_floats {
            return Err(format!("page has {} floats, layout needs {}", rec.page.len(), c.page_floats));
        }
        if rec.tokens.len() != c.page_tokens as usize {
            return Err("block tokens must be exactly one page".into());
        }
        let block_id = self.key("rtkvb", &rec.hash);
        let session_id = self.key("rtkvs", &rec.hash);
        let atom_id = self.key("rtkva", &rec.hash);
        let addr_id = self.key("rtkvaddr", &rec.hash);
        let ws = record("workspace", &self.ws);
        let session = record("transformer_kv_session", &session_id);
        let addr = record("atom_address", &addr_id);
        let atom = record("atom", &atom_id);
        let hash_hex = hex(&rec.hash);
        let start = u64::from(rec.block_index) * u64::from(c.page_tokens);
        let end = start + u64::from(c.page_tokens);
        let page_digest = Digest::sha256(&f32_bytes(&rec.page));

        let mut sql = String::new();
        let mut receipts = Vec::new();
        let mut rows = 0u32;
        for (si, s) in c.slots.iter().enumerate() {
            let gid = Self::sub_key(&session_id, "rtkvg", si as u32, 0);
            sql += &format!(
                "CREATE {} CONTENT {{ workspace: {ws}, session: {session}, layer: {}, kv_slot: {si}, kv_heads: {}, head_dim: {}, base_float: {} }} RETURN NONE; ",
                record("rt_kv_layer_geometry", &gid),
                s.model_layer,
                s.kv_heads,
                s.head_dim,
                s.base_float
            );
            for h in 0..s.kv_heads {
                let k = f32_bytes(&extract(&rec.page, s, c.page_tokens, 0, h));
                let v = f32_bytes(&extract(&rec.page, s, c.page_tokens, 1, h));
                let (kd, vd) = (Digest::sha256(&k), Digest::sha256(&v));
                let receipt = page_receipt(session_id.as_str(), s.model_layer, h, start, end, &kd, &vd);
                let pid = Self::sub_key(&session_id, "rtkvp", s.model_layer, h);
                sql += &format!(
                    "CREATE {} CONTENT {{ workspace: {ws}, session: {session}, layer: {}, kv_head: {h}, token_start: {start}, token_end: {end}, tensor_shape: [{}, {}], dtype: 'f32', layout: 'token_major', key_tensor: {}, value_tensor: {}, key_digest: {}, value_digest: {}, key_bytes: {}, value_bytes: {}, address: {addr}, trajectory_atoms: [{atom}], receipt_digest: {}, revision: 1, hits: 0, active: true }} RETURN NONE; ",
                    record("transformer_kv_page", &pid),
                    s.model_layer,
                    c.page_tokens,
                    s.head_dim,
                    bytes_literal(&k),
                    bytes_literal(&v),
                    sq(kd.as_str()),
                    sq(vd.as_str()),
                    k.len(),
                    v.len(),
                    sq(receipt.as_str()),
                );
                receipts.push(receipt);
                rows += 1;
            }
        }
        let receipt = block_receipt(
            &c.model_digest,
            &self.layout,
            &rec.hash,
            rec.parent.as_ref(),
            rec.block_index,
            &rec.tokens,
            &rec.salt,
            &page_digest,
            &receipts,
        );

        // Idempotence: the same block may be cached again after an eviction.
        let existing = self.store.rows(&format!("SELECT receipt_digest FROM {};", record("rt_kv_block", &block_id)))?;
        if let Some(r) = existing.first() {
            let have = r.get("receipt_digest").and_then(Value::as_str).unwrap_or("");
            return if have == receipt.as_str() {
                Ok(Persisted::AlreadyPresent { receipt })
            } else {
                Err(format!("block {hash_hex} already stored with a different receipt ({have})"))
            };
        }

        let (h3, t2) = block_address(&rec.hash, rec.block_index);
        check_address(&h3, &t2)?;
        let max_heads = c.slots.iter().map(|s| s.kv_heads).max().unwrap_or(1);
        let max_dim = c.slots.iter().map(|s| s.head_dim).max().unwrap_or(1);
        let address_contract = Digest::sha256(
            format!("{ADDRESS_GEOMETRY_MODEL}/{ADDRESS_GEOMETRY_VERSION}/r=0.1+0.5*(0.35d+0.65ln(1+d))").as_bytes(),
        );
        let salience = 1.0 / (1.0 + f64::from(rec.block_index));
        let head = format!(
            "CREATE {atom} CONTENT {{ workspace: {ws}, external_id: {ext}, content_kind: 'mixed', content_text: NONE, content_uri: {uri}, content_digest: {pd}, domain: 'rt.kv.prefix', rank: 0, salience: {salience:?}, provenance: 'rt-engine v2 prefix cache (PROPOSED)', taint: 'clean', pinned: false, current_address: {addr} }} RETURN NONE; \
             CREATE {addr} CONTENT {{ workspace: {ws}, atom: {atom}, h3_lorentz: [{h0:?}, {h1:?}, {h2:?}, {h3v:?}], t2_phase: [{p0:?}, {p1:?}], geometry_model: {gm}, geometry_version: {gv}, revision: 1, active: true, space: geometry_space:{GEOMETRY_SPACE} }} RETURN NONE; \
             CREATE {session} CONTENT {{ workspace: {ws}, model_id: {mid}, model_revision: 'rt-v2', model_digest: {md}, request_digest: {hh}, prefix_digest: {hh}, dtype: 'f32', layer_count: {lc}, kv_head_count: {max_heads}, head_dim: {max_dim}, geometry_space: geometry_space:{GEOMETRY_SPACE}, toroidal_phase_encoder_version: {pc}, tppe_configuration_digest: {td}, address_contract_digest: {ac}, tensor_contract_digest: {ld}, active: true }} RETURN NONE; ",
            ext = sq(&format!("rt-kv-block:{}:{hash_hex}", &self.layout.as_str()[..16])),
            uri = sq(&format!("rt-kv://{}/{}/{hash_hex}", &c.model_digest.as_str()[..16], &self.layout.as_str()[..16])),
            pd = sq(page_digest.as_str()),
            h0 = h3[0],
            h1 = h3[1],
            h2 = h3[2],
            h3v = h3[3],
            p0 = t2[0],
            p1 = t2[1],
            gm = sq(ADDRESS_GEOMETRY_MODEL),
            gv = sq(ADDRESS_GEOMETRY_VERSION),
            mid = sq(&c.model_id),
            md = sq(c.model_digest.as_str()),
            hh = sq(&hash_hex),
            lc = c.layer_count,
            pc = sq(&c.position_contract),
            td = optional_string(c.tppe_digest.as_ref().map(Digest::as_str)),
            ac = sq(address_contract.as_str()),
            ld = sq(self.layout.as_str()),
        );
        let tail = format!(
            "CREATE {} CONTENT {{ workspace: {ws}, session: {session}, atom: {atom}, address: {addr}, model_digest: {}, layout_digest: {}, block_hash: {}, parent_hash: {}, block_index: {}, page_tokens: {}, tokens: [{}], cache_salt_hex: {}, page_rows: {rows}, page_digest: {}, receipt_digest: {} }} RETURN NONE; COMMIT TRANSACTION;",
            record("rt_kv_block", &block_id),
            sq(c.model_digest.as_str()),
            sq(self.layout.as_str()),
            sq(&hash_hex),
            optional_string(rec.parent.map(|p| hex(&p)).as_deref()),
            rec.block_index,
            c.page_tokens,
            rec.tokens.iter().map(u32::to_string).collect::<Vec<_>>().join(", "),
            sq(&hex(&rec.salt)),
            sq(page_digest.as_str()),
            sq(receipt.as_str()),
        );
        let full = format!("BEGIN TRANSACTION; {head}{sql}{tail}");
        self.store.sql(&full)?;
        Ok(Persisted::Written { receipt, rows })
    }

    pub fn persist_state(&self, rec: &StateRecord) -> Result<Persisted, String> {
        if rec.state.len() as u64 != self.cfg.snapshot_floats || rec.state.is_empty() {
            return Err(format!("state has {} floats, snapshot needs {}", rec.state.len(), self.cfg.snapshot_floats));
        }
        let block_id = self.key("rtkvb", &rec.hash);
        let state_id = self.key("rtkvst", &rec.hash);
        let bytes = f32_bytes(&rec.state);
        let digest = Digest::sha256(&bytes);
        let existing = self.store.rows(&format!("SELECT state_digest FROM {};", record("rt_kv_block_state", &state_id)))?;
        if let Some(r) = existing.first() {
            let have = r.get("state_digest").and_then(Value::as_str).unwrap_or("");
            return if have == digest.as_str() {
                Ok(Persisted::AlreadyPresent { receipt: digest })
            } else {
                Err("block state already stored with a different digest".into())
            };
        }
        let exists = self.store.rows(&format!("SELECT id FROM {};", record("rt_kv_block", &block_id)))?;
        if exists.is_empty() {
            return Err("state for a block that is not stored".into());
        }
        self.store.sql(&format!(
            "CREATE {} CONTENT {{ workspace: {}, block: {}, state_bytes: {}, state_digest: {}, byte_count: {} }} RETURN NONE;",
            record("rt_kv_block_state", &state_id),
            record("workspace", &self.ws),
            record("rt_kv_block", &block_id),
            bytes_literal(&bytes),
            sq(digest.as_str()),
            bytes.len()
        ))?;
        Ok(Persisted::Written { receipt: digest, rows: 1 })
    }

    /// Every stored block for this workspace, model and layout, verified and
    /// re-assembled, in block_index order (parents before children). At most
    /// `max_blocks` are loaded (`None` = all).
    pub fn load(&self, max_blocks: Option<usize>) -> Result<(Vec<RestoredBlock>, LoadReport), String> {
        let c = &self.cfg;
        let limit = max_blocks.map(|n| format!(" LIMIT {n}")).unwrap_or_default();
        let rows = self.store.rows(&format!(
            "SELECT * FROM rt_kv_block WHERE workspace = {} AND model_digest = {} AND layout_digest = {} ORDER BY block_index ASC, block_hash ASC{limit};",
            record("workspace", &self.ws),
            sq(c.model_digest.as_str()),
            sq(self.layout.as_str())
        ))?;
        let mut rep = LoadReport { blocks_listed: rows.len() as u64, ..LoadReport::default() };
        let mut out = Vec::new();
        for row in rows {
            let hash_hex = row.get("block_hash").and_then(Value::as_str).unwrap_or("?").to_string();
            match self.load_one(&row) {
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

    fn load_one(&self, row: &Value) -> Result<RestoredBlock, String> {
        let c = &self.cfg;
        let s = |k: &str| row.get(k).and_then(Value::as_str).ok_or_else(|| format!("{k} missing"));
        let hash = as_hash(s("block_hash")?)?;
        let parent = match row.get("parent_hash").and_then(Value::as_str) {
            Some(p) => Some(as_hash(p)?),
            None => None,
        };
        let index = row.get("block_index").and_then(Value::as_u64).ok_or("block_index missing")? as u32;
        if row.get("page_tokens").and_then(Value::as_u64) != Some(u64::from(c.page_tokens)) {
            return Err("page_tokens differs".into());
        }
        let tokens: Vec<u32> = row
            .get("tokens")
            .and_then(Value::as_array)
            .ok_or("tokens missing")?
            .iter()
            .map(|t| t.as_u64().and_then(|t| u32::try_from(t).ok()).ok_or("bad token"))
            .collect::<Result<_, _>>()?;
        let salt = unhex(s("cache_salt_hex")?)?;
        let session_id = self.key("rtkvs", &hash);
        let expect_session = record_ref("transformer_kv_session", &session_id);
        if norm_ref(s("session")?) != expect_session {
            return Err("block row points at an unexpected session".into());
        }
        // Geometry must match this engine exactly.
        let geo = self.store.rows(&format!(
            "SELECT layer, kv_slot, kv_heads, head_dim, base_float FROM rt_kv_layer_geometry WHERE session = {} ORDER BY kv_slot ASC;",
            record("transformer_kv_session", &session_id)
        ))?;
        if geo.len() != c.slots.len() {
            return Err(format!("{} geometry rows, engine has {} KV slots", geo.len(), c.slots.len()));
        }
        for (g, sl) in geo.iter().zip(&c.slots) {
            let n = |k: &str| g.get(k).and_then(Value::as_u64);
            if n("layer") != Some(u64::from(sl.model_layer))
                || n("kv_heads") != Some(u64::from(sl.kv_heads))
                || n("head_dim") != Some(u64::from(sl.head_dim))
                || n("base_float") != Some(sl.base_float)
            {
                return Err("stored layer geometry differs from the engine".into());
            }
        }
        let pages = self.store.rows(&format!(
            "SELECT layer, kv_head, token_start, token_end, tensor_shape, dtype, layout, key_tensor, value_tensor, key_digest, value_digest, receipt_digest FROM transformer_kv_page WHERE session = {} AND active = true;",
            record("transformer_kv_session", &session_id)
        ))?;
        let want_rows: u32 = c.slots.iter().map(|s| s.kv_heads).sum();
        if pages.len() as u32 != want_rows || row.get("page_rows").and_then(Value::as_u64) != Some(u64::from(want_rows)) {
            return Err(format!("{} page rows, layout needs {want_rows}", pages.len()));
        }
        let start = u64::from(index) * u64::from(c.page_tokens);
        let end = start + u64::from(c.page_tokens);
        let mut page = vec![f32::NAN; c.page_floats as usize];
        let mut receipts = Vec::with_capacity(pages.len());
        for sl in &c.slots {
            for h in 0..sl.kv_heads {
                let p = pages
                    .iter()
                    .find(|p| {
                        p.get("layer").and_then(Value::as_u64) == Some(u64::from(sl.model_layer))
                            && p.get("kv_head").and_then(Value::as_u64) == Some(u64::from(h))
                    })
                    .ok_or_else(|| format!("missing page row layer {} head {h}", sl.model_layer))?;
                let ps = |k: &str| p.get(k).and_then(Value::as_str).ok_or_else(|| format!("{k} missing"));
                if p.get("token_start").and_then(Value::as_u64) != Some(start)
                    || p.get("token_end").and_then(Value::as_u64) != Some(end)
                    || ps("dtype")? != "f32"
                    || ps("layout")? != "token_major"
                    || p.get("tensor_shape") != Some(&serde_json::json!([c.page_tokens, sl.head_dim]))
                {
                    return Err(format!("page row layer {} head {h}: interval/shape/dtype/layout differs", sl.model_layer));
                }
                let k = json_bytes(p.get("key_tensor"), "key_tensor")?;
                let v = json_bytes(p.get("value_tensor"), "value_tensor")?;
                let (kd, vd) = (Digest::sha256(&k), Digest::sha256(&v));
                if kd.as_str() != ps("key_digest")? || vd.as_str() != ps("value_digest")? {
                    return Err(format!("page row layer {} head {h}: K/V digest mismatch", sl.model_layer));
                }
                let r = page_receipt(session_id.as_str(), sl.model_layer, h, start, end, &kd, &vd);
                if r.as_str() != ps("receipt_digest")? {
                    return Err(format!("page row layer {} head {h}: receipt mismatch", sl.model_layer));
                }
                let want = (u64::from(c.page_tokens) * u64::from(sl.head_dim) * 4) as usize;
                if k.len() != want || v.len() != want {
                    return Err("page row payload size differs from its shape".into());
                }
                insert(&mut page, sl, c.page_tokens, 0, h, &bytes_f32(&k)?);
                insert(&mut page, sl, c.page_tokens, 1, h, &bytes_f32(&v)?);
                receipts.push(r);
            }
        }
        let page_digest = Digest::sha256(&f32_bytes(&page));
        if page_digest.as_str() != s("page_digest")? {
            return Err("re-assembled page digest mismatch".into());
        }
        let receipt = block_receipt(
            &c.model_digest,
            &self.layout,
            &hash,
            parent.as_ref(),
            index,
            &tokens,
            &salt,
            &page_digest,
            &receipts,
        );
        if receipt.as_str() != s("receipt_digest")? {
            return Err("block receipt mismatch".into());
        }
        let state = {
            let st = self.store.rows(&format!(
                "SELECT state_bytes, state_digest, byte_count FROM rt_kv_block_state WHERE block = {};",
                record("rt_kv_block", &self.key("rtkvb", &hash))
            ))?;
            match st.first() {
                None => None,
                Some(r) => {
                    let b = json_bytes(r.get("state_bytes"), "state_bytes")?;
                    if Digest::sha256(&b).as_str() != r.get("state_digest").and_then(Value::as_str).unwrap_or("")
                        || b.len() as u64 != c.snapshot_floats * 4
                    {
                        return Err("block state digest or size mismatch".into());
                    }
                    Some(bytes_f32(&b)?)
                }
            }
        };
        // Typed nodes are not persisted yet (rt_0002); restored blocks are untyped.
        Ok(RestoredBlock { hash, parent, tokens, salt, page, state, node: None })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_lie_on_the_hyperboloid_and_grow_with_depth() {
        let mut prev = 0.0;
        for depth in 0..2000u32 {
            let mut h = [0u8; 32];
            h[..4].copy_from_slice(&depth.to_le_bytes());
            h[5] = 0x5a;
            let (p, t) = block_address(&h, depth);
            check_address(&p, &t).unwrap();
            let d = f64::from(depth);
            let r_f = 0.1 + 0.5 * (0.35 * d + 0.65 * d.ln_1p());
            if r_f < 11.0 {
                assert!(p[0] > prev, "cosh(r) strictly grows with depth before radius cap (depth {depth})");
            } else {
                assert!(p[0] >= prev, "cosh(r) is clamped at MAX_RADIUS (depth {depth})");
            }
            prev = p[0];
        }
        // Degenerate direction falls back to a unit axis.
        let (p, t) = block_address(&[0x80; 32], 3);
        check_address(&p, &t).unwrap();
        assert!(check_address(&[1.0, 1.0, 0.0, 0.0], &[0.0, 0.0]).is_err(), "off the hyperboloid");
        assert!(check_address(&[1.0, 0.0, 0.0, 0.0], &[7.0, 0.0]).is_err(), "phase out of range");
    }

    fn cfg(slots: Vec<rt_kv_slot_desc>, pt: u32) -> KvTierConfig {
        let floats = slots.iter().map(|s| 2 * u64::from(pt) * u64::from(s.kv_heads) * u64::from(s.head_dim)).sum();
        KvTierConfig {
            workspace: "rt-test".into(),
            model_id: "m".into(),
            model_digest: Digest::sha256(b"m"),
            layer_count: 8,
            page_tokens: pt,
            page_floats: floats,
            snapshot_floats: 0,
            page_dtype: abi::RT_DTYPE_F32,
            snapshot_dtype: abi::RT_DTYPE_F32,
            slots,
            position_contract: "rope".into(),
            tppe_digest: None,
        }
    }

    fn slot(base: u64, kv: u32, hd: u32, layer: u32) -> rt_kv_slot_desc {
        rt_kv_slot_desc { base_float: base, kv_heads: kv, head_dim: hd, model_layer: layer, reserved0: 0 }
    }

    #[test]
    fn extract_insert_round_trip_on_mixed_geometry() {
        // Gemma-like: different heads and head_dim per slot.
        let pt = 4;
        let a = slot(0, 2, 8, 0);
        let b = slot(2 * 4 * 2 * 8, 1, 16, 5);
        let c = cfg(vec![a, b], pt);
        c.validate().unwrap();
        let page: Vec<f32> = (0..c.page_floats).map(|i| i as f32 * 0.5 - 7.0).collect();
        let mut back = vec![f32::NAN; page.len()];
        for s in &c.slots {
            for h in 0..s.kv_heads {
                for kv in 0..2 {
                    let x = extract(&page, s, pt, kv, h);
                    assert_eq!(x.len(), (pt * s.head_dim) as usize);
                    insert(&mut back, s, pt, kv, h, &x);
                }
            }
        }
        assert_eq!(f32_bytes(&page), f32_bytes(&back), "byte-exact, every float covered");
        assert_eq!(bytes_f32(&f32_bytes(&page)).unwrap(), page);
    }

    /// Pins the stored semantics independently of `extract`'s own arithmetic:
    /// element (kv, t, h, d) is encoded in the value itself.
    #[test]
    fn stored_rows_are_token_major_k_and_v_per_head() {
        let pt = 4;
        let s0 = slot(0, 2, 3, 0);
        let s1 = slot(2 * 4 * 2 * 3, 3, 2, 7);
        let c = cfg(vec![s0, s1], pt);
        let mut page = vec![0f32; c.page_floats as usize];
        for (si, s) in c.slots.iter().enumerate() {
            for kv in 0..2u32 {
                for t in 0..pt {
                    for h in 0..s.kv_heads {
                        for d in 0..s.head_dim {
                            // Engine layout from rt_abi.h, written out by hand.
                            let off = s.base_float as usize
                                + (((kv * pt + t) * s.kv_heads + h) * s.head_dim + d) as usize;
                            page[off] = (si * 10000) as f32 + (kv * 1000 + t * 100 + h * 10 + d) as f32;
                        }
                    }
                }
            }
        }
        for (si, s) in c.slots.iter().enumerate() {
            for h in 0..s.kv_heads {
                for kv in 0..2u32 {
                    let row = extract(&page, s, pt, kv, h);
                    let want: Vec<f32> = (0..pt)
                        .flat_map(|t| (0..s.head_dim).map(move |d| (t, d)))
                        .map(|(t, d)| (si * 10000) as f32 + (kv * 1000 + t * 100 + h * 10 + d) as f32)
                        .collect();
                    assert_eq!(row, want, "slot {si} head {h} kv {kv}: [token][head_dim] order");
                }
            }
        }
    }

    #[test]
    fn layout_validation_and_digest_sensitivity() {
        let pt = 4;
        let good = cfg(vec![slot(0, 2, 8, 0), slot(128, 2, 8, 1)], pt);
        good.validate().unwrap();
        let mut gap = good.clone();
        gap.slots[1].base_float += 1;
        assert!(gap.validate().is_err());
        let mut wrong = good.clone();
        wrong.page_floats += 4;
        assert!(wrong.validate().is_err());
        let mut other = good.clone();
        other.slots[1].model_layer = 2;
        assert_ne!(good.layout_digest(), other.layout_digest());
        let mut other = good.clone();
        other.page_tokens = 8;
        assert_ne!(good.layout_digest(), other.layout_digest());
    }

    #[test]
    fn model_digest_sees_every_descriptor_change() {
        use crate::rt::discover::{frozen_tppe_arm_b, reference_test_model};
        let m = reference_test_model();
        let d = model_digest(&m);
        let mut m2 = m.clone();
        m2.layers[1].head_dim += 0;
        assert_eq!(d, model_digest(&m2));
        m2.layers[1].rope_theta *= 2.0;
        assert_ne!(d, model_digest(&m2));
        let mut m3 = m.clone();
        m3.weights_sha256[0] ^= 1;
        assert_ne!(d, model_digest(&m3));
        assert_ne!(d, model_digest(&m.with_tppe(frozen_tppe_arm_b())));
    }
}
