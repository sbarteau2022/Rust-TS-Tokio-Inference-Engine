//! Content-addressed FlatBuffers disk store for rt KV blocks (.rtkv) and
//! recurrent boundary states (.rtst). Uses fixed-width integers and Q32.31
//! Lorentz/torus coordinates matching `schema/kv_blob.fbs`.

use super::kv_tier::{block_address_q3231, bytes_f32, f32_bytes, KvTierConfig, Persisted};
use crate::rt::abi::{RT_DTYPE_BF16, RT_DTYPE_F32};
use super::surreal::{hex, Digest};
use crate::cordic::q32_31::{LorentzVector, Q32_31};
use crate::rt::pages::BlockHash;
use crate::rt::scheduler::driver::{BlockRecord, StateRecord};
use flatbuffers::{
    FlatBufferBuilder, Follow, InvalidFlatbuffer, Push, SimpleToVerifyInSlice, Table, Verifiable,
    Verifier, VerifierOptions, Vector, WIPOffset,
};
use sha2::{Digest as _, Sha256};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

pub const BLOCK_FILE_ID: &str = "RTKV";
pub const STATE_FILE_ID: &str = "RTST";
/// v2: records the stored element dtype (v1 files were always f32 and are no longer read: a clean miss).
const BLOB_VERSION: u16 = 2;

#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FbQ32_31(pub i64);

impl FbQ32_31 {
    pub fn from_q(v: Q32_31) -> Self {
        Self(v.0.to_le())
    }

    pub fn to_q(self) -> Q32_31 {
        Q32_31(i64::from_le(self.0))
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FbLorentzPoint {
    pub t: FbQ32_31,
    pub x: FbQ32_31,
    pub y: FbQ32_31,
    pub z: FbQ32_31,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FbTorusPhase {
    pub theta0: FbQ32_31,
    pub theta1: FbQ32_31,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FbKvSlotDesc {
    pub base_float: u64,
    pub kv_heads: u32,
    pub head_dim: u32,
    pub model_layer: u32,
    pub reserved0: u32,
}

macro_rules! impl_fb_struct {
    ($ty:ty) => {
        impl<'a> Follow<'a> for $ty {
            type Inner = &'a $ty;
            #[inline]
            unsafe fn follow(buf: &'a [u8], loc: usize) -> Self::Inner {
                &*(buf.as_ptr().add(loc) as *const $ty)
            }
        }
        impl Push for $ty {
            type Output = $ty;
            #[inline]
            unsafe fn push(&self, dst: &mut [u8], _written_len: usize) {
                let src = core::slice::from_raw_parts(
                    self as *const $ty as *const u8,
                    core::mem::size_of::<$ty>(),
                );
                dst.copy_from_slice(src);
            }
        }
        impl Verifiable for $ty {
            #[inline]
            fn run_verifier(v: &mut Verifier, pos: usize) -> Result<(), InvalidFlatbuffer> {
                v.in_buffer::<$ty>(pos)
            }
        }
        impl SimpleToVerifyInSlice for $ty {}
    };
}

impl_fb_struct!(FbLorentzPoint);
impl_fb_struct!(FbTorusPhase);
impl_fb_struct!(FbKvSlotDesc);

const VT_B_VERSION: flatbuffers::VOffsetT = 4;
const VT_B_MODEL_DIGEST: flatbuffers::VOffsetT = 6;
const VT_B_LAYOUT_DIGEST: flatbuffers::VOffsetT = 8;
const VT_B_BLOCK_HASH: flatbuffers::VOffsetT = 10;
const VT_B_PARENT_HASH: flatbuffers::VOffsetT = 12;
const VT_B_BLOCK_INDEX: flatbuffers::VOffsetT = 14;
const VT_B_PAGE_TOKENS: flatbuffers::VOffsetT = 16;
const VT_B_PAGE_FLOATS: flatbuffers::VOffsetT = 18;
const VT_B_TOKENS: flatbuffers::VOffsetT = 20;
const VT_B_SALT: flatbuffers::VOffsetT = 22;
const VT_B_SLOTS: flatbuffers::VOffsetT = 24;
const VT_B_H3: flatbuffers::VOffsetT = 26;
const VT_B_T2: flatbuffers::VOffsetT = 28;
const VT_B_PAGE_DIGEST: flatbuffers::VOffsetT = 30;
const VT_B_PAGE_F32_LE: flatbuffers::VOffsetT = 32;
const VT_B_RECEIPT_DIGEST: flatbuffers::VOffsetT = 34;
const VT_B_DTYPE: flatbuffers::VOffsetT = 36;

const VT_S_VERSION: flatbuffers::VOffsetT = 4;
const VT_S_MODEL_DIGEST: flatbuffers::VOffsetT = 6;
const VT_S_LAYOUT_DIGEST: flatbuffers::VOffsetT = 8;
const VT_S_BLOCK_HASH: flatbuffers::VOffsetT = 10;
const VT_S_SNAPSHOT_FLOATS: flatbuffers::VOffsetT = 12;
const VT_S_STATE_DIGEST: flatbuffers::VOffsetT = 14;
const VT_S_STATE_F32_LE: flatbuffers::VOffsetT = 16;
const VT_S_DTYPE: flatbuffers::VOffsetT = 18;

struct BlockTable<'a>(Table<'a>);
impl<'a> Follow<'a> for BlockTable<'a> {
    type Inner = BlockTable<'a>;
    unsafe fn follow(buf: &'a [u8], loc: usize) -> Self::Inner {
        BlockTable(Table::new(buf, loc))
    }
}
impl Verifiable for BlockTable<'_> {
    fn run_verifier(v: &mut Verifier, pos: usize) -> Result<(), InvalidFlatbuffer> {
        v.visit_table(pos)?
            .visit_field::<u16>("version", VT_B_VERSION, false)?
            .visit_field::<flatbuffers::ForwardsUOffset<Vector<'_, u8>>>("model_digest", VT_B_MODEL_DIGEST, false)?
            .visit_field::<flatbuffers::ForwardsUOffset<Vector<'_, u8>>>("layout_digest", VT_B_LAYOUT_DIGEST, false)?
            .visit_field::<flatbuffers::ForwardsUOffset<Vector<'_, u8>>>("block_hash", VT_B_BLOCK_HASH, false)?
            .visit_field::<flatbuffers::ForwardsUOffset<Vector<'_, u8>>>("parent_hash", VT_B_PARENT_HASH, false)?
            .visit_field::<u32>("block_index", VT_B_BLOCK_INDEX, false)?
            .visit_field::<u32>("page_tokens", VT_B_PAGE_TOKENS, false)?
            .visit_field::<u64>("page_floats", VT_B_PAGE_FLOATS, false)?
            .visit_field::<flatbuffers::ForwardsUOffset<Vector<'_, u32>>>("tokens", VT_B_TOKENS, false)?
            .visit_field::<flatbuffers::ForwardsUOffset<Vector<'_, u8>>>("salt", VT_B_SALT, false)?
            .visit_field::<flatbuffers::ForwardsUOffset<Vector<'_, FbKvSlotDesc>>>("slots", VT_B_SLOTS, false)?
            .visit_field::<FbLorentzPoint>("h3_address", VT_B_H3, false)?
            .visit_field::<FbTorusPhase>("t2_address", VT_B_T2, false)?
            .visit_field::<flatbuffers::ForwardsUOffset<Vector<'_, u8>>>("page_digest", VT_B_PAGE_DIGEST, false)?
            .visit_field::<flatbuffers::ForwardsUOffset<Vector<'_, u8>>>("page_f32_le", VT_B_PAGE_F32_LE, false)?
            .visit_field::<flatbuffers::ForwardsUOffset<Vector<'_, u8>>>("receipt_digest", VT_B_RECEIPT_DIGEST, false)?
            .visit_field::<u32>("dtype", VT_B_DTYPE, false)?
            .finish();
        Ok(())
    }
}

struct StateTable<'a>(Table<'a>);
impl<'a> Follow<'a> for StateTable<'a> {
    type Inner = StateTable<'a>;
    unsafe fn follow(buf: &'a [u8], loc: usize) -> Self::Inner {
        StateTable(Table::new(buf, loc))
    }
}
impl Verifiable for StateTable<'_> {
    fn run_verifier(v: &mut Verifier, pos: usize) -> Result<(), InvalidFlatbuffer> {
        v.visit_table(pos)?
            .visit_field::<u16>("version", VT_S_VERSION, false)?
            .visit_field::<flatbuffers::ForwardsUOffset<Vector<'_, u8>>>("model_digest", VT_S_MODEL_DIGEST, false)?
            .visit_field::<flatbuffers::ForwardsUOffset<Vector<'_, u8>>>("layout_digest", VT_S_LAYOUT_DIGEST, false)?
            .visit_field::<flatbuffers::ForwardsUOffset<Vector<'_, u8>>>("block_hash", VT_S_BLOCK_HASH, false)?
            .visit_field::<u64>("snapshot_floats", VT_S_SNAPSHOT_FLOATS, false)?
            .visit_field::<flatbuffers::ForwardsUOffset<Vector<'_, u8>>>("state_digest", VT_S_STATE_DIGEST, false)?
            .visit_field::<flatbuffers::ForwardsUOffset<Vector<'_, u8>>>("state_f32_le", VT_S_STATE_F32_LE, false)?
            .visit_field::<u32>("dtype", VT_S_DTYPE, false)?
            .finish();
        Ok(())
    }
}

/// Bytes per stored element.
fn dtype_size(dtype: u32) -> Result<usize, String> {
    match dtype {
        RT_DTYPE_F32 => Ok(4),
        RT_DTYPE_BF16 => Ok(2),
        d => Err(format!("unsupported stored dtype {d}")),
    }
}

/// f32 values -> the pool's native element bytes. bf16 keeps the top 16 bits and REFUSES values that are not
/// exactly representable (no silent rounding: the pool is bf16, so every value read from it is).
fn encode_elems(xs: &[f32], dtype: u32) -> Result<Vec<u8>, String> {
    match dtype {
        RT_DTYPE_F32 => Ok(f32_bytes(xs)),
        RT_DTYPE_BF16 => {
            let mut out = Vec::with_capacity(xs.len() * 2);
            for x in xs {
                let bits = x.to_bits();
                if bits & 0xFFFF != 0 {
                    return Err("value is not exactly representable in bf16; refusing to round".into());
                }
                out.extend_from_slice(&((bits >> 16) as u16).to_le_bytes());
            }
            Ok(out)
        }
        d => Err(format!("unsupported stored dtype {d}")),
    }
}

fn decode_elems(b: &[u8], dtype: u32) -> Result<Vec<f32>, String> {
    match dtype {
        RT_DTYPE_F32 => bytes_f32(b),
        RT_DTYPE_BF16 => {
            if !b.len().is_multiple_of(2) {
                return Err("bf16 payload length is not a multiple of 2".into());
            }
            Ok(b.as_chunks::<2>().0.iter().map(|c| f32::from_bits(u32::from(u16::from_le_bytes(*c)) << 16)).collect())
        }
        d => Err(format!("unsupported stored dtype {d}")),
    }
}

/// SHA-256 of `bytes` as a [`Digest`]. On macOS this calls CommonCrypto (hardware SHA-2, about 5x the
/// throughput of the `sha2` crate's software path measured on this machine: 0.39 GB/s per core), otherwise
/// the `sha2` crate. Output is identical (standard SHA-256); see `fast_sha256_matches_sha2`.
pub fn sha256_digest(bytes: &[u8]) -> Digest {
    #[cfg(target_os = "macos")]
    {
        extern "C" {
            fn CC_SHA256(data: *const std::ffi::c_void, len: u32, md: *mut u8) -> *mut u8;
        }
        if bytes.len() <= u32::MAX as usize {
            let mut out = [0u8; 32];
            // SAFETY: `bytes` is valid for `len` bytes; `out` has the 32 bytes CC_SHA256 writes.
            unsafe { CC_SHA256(bytes.as_ptr().cast(), bytes.len() as u32, out.as_mut_ptr()) };
            return Digest::from_bytes(&out);
        }
    }
    Digest::sha256(bytes)
}

#[derive(Clone, Debug, PartialEq)]
pub struct DecodedBlockBlob {
    pub hash: BlockHash,
    pub parent: Option<BlockHash>,
    pub block_index: u32,
    pub tokens: Vec<u32>,
    pub salt: Vec<u8>,
    pub page: Vec<f32>,
    pub page_digest: Digest,
    pub receipt: Digest,
    pub h3_q3231: LorentzVector,
    pub t2_q3231: [Q32_31; 2],
}

pub fn disk_block_receipt(
    model: &Digest,
    layout: &Digest,
    hash: &BlockHash,
    parent: Option<&BlockHash>,
    index: u32,
    tokens: &[u32],
    salt: &[u8],
    page_digest: &Digest,
) -> Digest {
    let mut h = Sha256::new();
    h.update(b"rt-disk-kv-block-v1");
    h.update(model.as_str().as_bytes());
    h.update(layout.as_str().as_bytes());
    h.update(hash);
    h.update(parent.copied().unwrap_or([0u8; 32]));
    h.update(index.to_le_bytes());
    h.update((tokens.len() as u64).to_le_bytes());
    for t in tokens {
        h.update(t.to_le_bytes());
    }
    h.update((salt.len() as u64).to_le_bytes());
    h.update(salt);
    h.update(page_digest.as_str().as_bytes());
    Digest::from_bytes(&h.finalize().into())
}

pub fn encode_block_blob(
    rec: &BlockRecord,
    cfg: &KvTierConfig,
    layout: &Digest,
) -> Result<(Vec<u8>, Digest, Digest), String> {
    cfg.validate()?;
    if rec.page.len() as u64 != cfg.page_floats {
        return Err(format!("page has {} floats, layout needs {}", rec.page.len(), cfg.page_floats));
    }
    if rec.tokens.len() != cfg.page_tokens as usize {
        return Err("block tokens must be exactly one page".into());
    }
    let page_bytes = encode_elems(&rec.page, cfg.page_dtype)?;
    let page_digest = sha256_digest(&page_bytes);
    let receipt = disk_block_receipt(
        &cfg.model_digest,
        layout,
        &rec.hash,
        rec.parent.as_ref(),
        rec.block_index,
        &rec.tokens,
        &rec.salt,
        &page_digest,
    );
    let (h3, t2) = block_address_q3231(&rec.hash, rec.block_index);
    let fb_slots: Vec<FbKvSlotDesc> = cfg
        .slots
        .iter()
        .map(|s| FbKvSlotDesc {
            base_float: s.base_float.to_le(),
            kv_heads: s.kv_heads.to_le(),
            head_dim: s.head_dim.to_le(),
            model_layer: s.model_layer.to_le(),
            reserved0: 0,
        })
        .collect();

    let mut b = FlatBufferBuilder::with_capacity(page_bytes.len() + 1024);
    let md = b.create_vector(cfg.model_digest.as_str().as_bytes());
    let ld = b.create_vector(layout.as_str().as_bytes());
    let bh = b.create_vector(&rec.hash);
    let ph = b.create_vector(rec.parent.as_ref().map_or(&[][..], |p| &p[..]));
    let toks = b.create_vector(&rec.tokens);
    let salt = b.create_vector(&rec.salt);
    let slots = b.create_vector(&fb_slots);
    let pd = b.create_vector(page_digest.as_str().as_bytes());
    let pb = b.create_vector(&page_bytes);
    let rd = b.create_vector(receipt.as_str().as_bytes());

    let h3_fb = FbLorentzPoint {
        t: FbQ32_31::from_q(h3.0[0]),
        x: FbQ32_31::from_q(h3.0[1]),
        y: FbQ32_31::from_q(h3.0[2]),
        z: FbQ32_31::from_q(h3.0[3]),
    };
    let t2_fb = FbTorusPhase {
        theta0: FbQ32_31::from_q(t2[0]),
        theta1: FbQ32_31::from_q(t2[1]),
    };

    let start = b.start_table();
    b.push_slot::<u16>(VT_B_VERSION, BLOB_VERSION, 1);
    b.push_slot_always::<WIPOffset<_>>(VT_B_MODEL_DIGEST, md);
    b.push_slot_always::<WIPOffset<_>>(VT_B_LAYOUT_DIGEST, ld);
    b.push_slot_always::<WIPOffset<_>>(VT_B_BLOCK_HASH, bh);
    b.push_slot_always::<WIPOffset<_>>(VT_B_PARENT_HASH, ph);
    b.push_slot::<u32>(VT_B_BLOCK_INDEX, rec.block_index, 0);
    b.push_slot::<u32>(VT_B_PAGE_TOKENS, cfg.page_tokens, 0);
    b.push_slot::<u64>(VT_B_PAGE_FLOATS, cfg.page_floats, 0);
    b.push_slot_always::<WIPOffset<_>>(VT_B_TOKENS, toks);
    b.push_slot_always::<WIPOffset<_>>(VT_B_SALT, salt);
    b.push_slot_always::<WIPOffset<_>>(VT_B_SLOTS, slots);
    b.push_slot_always::<FbLorentzPoint>(VT_B_H3, h3_fb);
    b.push_slot_always::<FbTorusPhase>(VT_B_T2, t2_fb);
    b.push_slot_always::<WIPOffset<_>>(VT_B_PAGE_DIGEST, pd);
    b.push_slot_always::<WIPOffset<_>>(VT_B_PAGE_F32_LE, pb);
    b.push_slot_always::<WIPOffset<_>>(VT_B_RECEIPT_DIGEST, rd);
    b.push_slot::<u32>(VT_B_DTYPE, cfg.page_dtype, 0);
    let root = b.end_table(start);
    b.finish(WIPOffset::<BlockTable<'_>>::new(root.value()), Some(BLOCK_FILE_ID));
    Ok((b.finished_data().to_vec(), page_digest, receipt))
}

pub fn decode_block_blob(bytes: &[u8], cfg: &KvTierConfig, layout: &Digest) -> Result<DecodedBlockBlob, String> {
    if bytes.len() < 16 {
        return Err("truncated RTKV file (shorter than a FlatBuffer header)".into());
    }
    if !flatbuffers::buffer_has_identifier(bytes, BLOCK_FILE_ID, false) {
        return Err("missing RTKV FlatBuffer identifier".into());
    }
    let opts = VerifierOptions { max_tables: 64, ..Default::default() };
    let t = flatbuffers::root_with_opts::<BlockTable<'_>>(&opts, bytes)
        .map_err(|e| format!("invalid RTKV FlatBuffer: {e}"))?
        .0;
    let ver = unsafe { t.get::<u16>(VT_B_VERSION, Some(1)) }.unwrap_or(0);
    if ver != BLOB_VERSION {
        return Err(format!("unsupported RTKV version {ver}"));
    }
    let get_bytes = |vt, name: &str| -> Result<&[u8], String> {
        unsafe { t.get::<flatbuffers::ForwardsUOffset<Vector<'_, u8>>>(vt, None) }
            .map(|v| v.bytes())
            .ok_or_else(|| format!("missing {name}"))
    };
    if get_bytes(VT_B_MODEL_DIGEST, "model_digest")? != cfg.model_digest.as_str().as_bytes() {
        return Err("model_digest mismatch".into());
    }
    if get_bytes(VT_B_LAYOUT_DIGEST, "layout_digest")? != layout.as_str().as_bytes() {
        return Err("layout_digest mismatch".into());
    }
    let hash: BlockHash = get_bytes(VT_B_BLOCK_HASH, "block_hash")?
        .try_into()
        .map_err(|_| "block_hash must be 32 bytes".to_string())?;
    let parent_raw = get_bytes(VT_B_PARENT_HASH, "parent_hash")?;
    let parent = if parent_raw.is_empty() {
        None
    } else {
        Some(parent_raw.try_into().map_err(|_| "parent_hash must be 32 bytes".to_string())?)
    };
    let block_index = unsafe { t.get::<u32>(VT_B_BLOCK_INDEX, Some(0)) }.unwrap_or(0);
    let page_tokens = unsafe { t.get::<u32>(VT_B_PAGE_TOKENS, Some(0)) }.unwrap_or(0);
    let page_floats = unsafe { t.get::<u64>(VT_B_PAGE_FLOATS, Some(0)) }.unwrap_or(0);
    if page_tokens != cfg.page_tokens || page_floats != cfg.page_floats {
        return Err("page_tokens or page_floats mismatch".into());
    }
    let tokens: Vec<u32> = unsafe { t.get::<flatbuffers::ForwardsUOffset<Vector<'_, u32>>>(VT_B_TOKENS, None) }
        .ok_or("missing tokens")?
        .iter()
        .collect();
    if tokens.len() != cfg.page_tokens as usize {
        return Err("token count differs from page_tokens".into());
    }
    let salt = get_bytes(VT_B_SALT, "salt")?.to_vec();
    let slots_fb = unsafe { t.get::<flatbuffers::ForwardsUOffset<Vector<'_, FbKvSlotDesc>>>(VT_B_SLOTS, None) }
        .ok_or("missing slots")?;
    if slots_fb.len() != cfg.slots.len() {
        return Err("slot count mismatch".into());
    }
    for (got, want) in slots_fb.iter().zip(&cfg.slots) {
        if u64::from_le(got.base_float) != want.base_float
            || u32::from_le(got.kv_heads) != want.kv_heads
            || u32::from_le(got.head_dim) != want.head_dim
            || u32::from_le(got.model_layer) != want.model_layer
        {
            return Err("slot geometry mismatch".into());
        }
    }
    let h3_fb = unsafe { t.get::<FbLorentzPoint>(VT_B_H3, None) }.ok_or("missing h3_address")?;
    let t2_fb = unsafe { t.get::<FbTorusPhase>(VT_B_T2, None) }.ok_or("missing t2_address")?;
    let h3_q3231 = LorentzVector([
        h3_fb.t.to_q(),
        h3_fb.x.to_q(),
        h3_fb.y.to_q(),
        h3_fb.z.to_q(),
    ]);
    let t2_q3231 = [t2_fb.theta0.to_q(), t2_fb.theta1.to_q()];

    let page_bytes = get_bytes(VT_B_PAGE_F32_LE, "page_f32_le")?;
    let stored = unsafe { t.get::<u32>(VT_B_DTYPE, Some(0)) }.unwrap_or(0);
    if stored != cfg.page_dtype {
        return Err(format!("page dtype mismatch (file {stored}, engine {})", cfg.page_dtype));
    }
    if page_bytes.len() as u64 != cfg.page_floats * dtype_size(cfg.page_dtype)? as u64 {
        return Err("page payload size mismatch".into());
    }
    let page_digest = sha256_digest(page_bytes);
    if page_digest.as_str().as_bytes() != get_bytes(VT_B_PAGE_DIGEST, "page_digest")? {
        return Err("page_digest mismatch".into());
    }
    let receipt = disk_block_receipt(
        &cfg.model_digest,
        layout,
        &hash,
        parent.as_ref(),
        block_index,
        &tokens,
        &salt,
        &page_digest,
    );
    if receipt.as_str().as_bytes() != get_bytes(VT_B_RECEIPT_DIGEST, "receipt_digest")? {
        return Err("receipt_digest mismatch".into());
    }
    Ok(DecodedBlockBlob {
        hash,
        parent,
        block_index,
        tokens,
        salt,
        page: decode_elems(page_bytes, cfg.page_dtype)?,
        page_digest,
        receipt,
        h3_q3231,
        t2_q3231,
    })
}

/// Identity of a block file without verifying its payload: (hash, parent, block_index). Used to rebuild the SSD
/// tier's eviction index; structure and version are checked, digests are not (restore verifies those).
pub fn peek_block_blob(bytes: &[u8]) -> Result<(BlockHash, Option<BlockHash>, u32), String> {
    if bytes.len() < 16 {
        return Err("truncated RTKV file".into());
    }
    if !flatbuffers::buffer_has_identifier(bytes, BLOCK_FILE_ID, false) {
        return Err("missing RTKV FlatBuffer identifier".into());
    }
    let opts = VerifierOptions { max_tables: 64, ..Default::default() };
    let t = flatbuffers::root_with_opts::<BlockTable<'_>>(&opts, bytes).map_err(|e| format!("invalid RTKV FlatBuffer: {e}"))?.0;
    if unsafe { t.get::<u16>(VT_B_VERSION, Some(1)) }.unwrap_or(0) != BLOB_VERSION {
        return Err("unsupported RTKV version".into());
    }
    let get = |vt| unsafe { t.get::<flatbuffers::ForwardsUOffset<Vector<'_, u8>>>(vt, None) }.map(|v| v.bytes());
    let hash: BlockHash = get(VT_B_BLOCK_HASH).ok_or("missing block_hash")?.try_into().map_err(|_| "block_hash must be 32 bytes")?;
    let parent = match get(VT_B_PARENT_HASH).ok_or("missing parent_hash")? {
        [] => None,
        p => Some(p.try_into().map_err(|_| "parent_hash must be 32 bytes")?),
    };
    let index = unsafe { t.get::<u32>(VT_B_BLOCK_INDEX, Some(0)) }.unwrap_or(0);
    Ok((hash, parent, index))
}

pub fn encode_state_blob(rec: &StateRecord, cfg: &KvTierConfig, layout: &Digest) -> Result<(Vec<u8>, Digest), String> {
    if rec.state.len() as u64 != cfg.snapshot_floats || rec.state.is_empty() {
        return Err(format!("state has {} floats, snapshot needs {}", rec.state.len(), cfg.snapshot_floats));
    }
    let state_bytes = encode_elems(&rec.state, cfg.snapshot_dtype)?;
    let state_digest = sha256_digest(&state_bytes);
    let mut b = FlatBufferBuilder::with_capacity(state_bytes.len() + 256);
    let md = b.create_vector(cfg.model_digest.as_str().as_bytes());
    let ld = b.create_vector(layout.as_str().as_bytes());
    let bh = b.create_vector(&rec.hash);
    let sd = b.create_vector(state_digest.as_str().as_bytes());
    let sb = b.create_vector(&state_bytes);
    let start = b.start_table();
    b.push_slot::<u16>(VT_S_VERSION, BLOB_VERSION, 1);
    b.push_slot_always::<WIPOffset<_>>(VT_S_MODEL_DIGEST, md);
    b.push_slot_always::<WIPOffset<_>>(VT_S_LAYOUT_DIGEST, ld);
    b.push_slot_always::<WIPOffset<_>>(VT_S_BLOCK_HASH, bh);
    b.push_slot::<u64>(VT_S_SNAPSHOT_FLOATS, cfg.snapshot_floats, 0);
    b.push_slot_always::<WIPOffset<_>>(VT_S_STATE_DIGEST, sd);
    b.push_slot_always::<WIPOffset<_>>(VT_S_STATE_F32_LE, sb);
    b.push_slot::<u32>(VT_S_DTYPE, cfg.snapshot_dtype, 0);
    let root = b.end_table(start);
    b.finish(WIPOffset::<StateTable<'_>>::new(root.value()), Some(STATE_FILE_ID));
    Ok((b.finished_data().to_vec(), state_digest))
}

pub fn decode_state_blob(bytes: &[u8], cfg: &KvTierConfig, layout: &Digest) -> Result<(BlockHash, Vec<f32>, Digest), String> {
    if bytes.len() < 16 {
        return Err("truncated RTST file (shorter than a FlatBuffer header)".into());
    }
    if !flatbuffers::buffer_has_identifier(bytes, STATE_FILE_ID, false) {
        return Err("missing RTST FlatBuffer identifier".into());
    }
    let opts = VerifierOptions { max_tables: 16, ..Default::default() };
    let t = flatbuffers::root_with_opts::<StateTable<'_>>(&opts, bytes)
        .map_err(|e| format!("invalid RTST FlatBuffer: {e}"))?
        .0;
    let ver = unsafe { t.get::<u16>(VT_S_VERSION, Some(1)) }.unwrap_or(0);
    if ver != BLOB_VERSION {
        return Err(format!("unsupported RTST version {ver}"));
    }
    let get_bytes = |vt, name: &str| -> Result<&[u8], String> {
        unsafe { t.get::<flatbuffers::ForwardsUOffset<Vector<'_, u8>>>(vt, None) }
            .map(|v| v.bytes())
            .ok_or_else(|| format!("missing {name}"))
    };
    if get_bytes(VT_S_MODEL_DIGEST, "model_digest")? != cfg.model_digest.as_str().as_bytes() {
        return Err("state model_digest mismatch".into());
    }
    if get_bytes(VT_S_LAYOUT_DIGEST, "layout_digest")? != layout.as_str().as_bytes() {
        return Err("state layout_digest mismatch".into());
    }
    let hash: BlockHash = get_bytes(VT_S_BLOCK_HASH, "block_hash")?
        .try_into()
        .map_err(|_| "state block_hash must be 32 bytes".to_string())?;
    let floats = unsafe { t.get::<u64>(VT_S_SNAPSHOT_FLOATS, Some(0)) }.unwrap_or(0);
    if floats != cfg.snapshot_floats {
        return Err("snapshot_floats mismatch".into());
    }
    let state_bytes = get_bytes(VT_S_STATE_F32_LE, "state_f32_le")?;
    let stored = unsafe { t.get::<u32>(VT_S_DTYPE, Some(0)) }.unwrap_or(0);
    if stored != cfg.snapshot_dtype {
        return Err(format!("state dtype mismatch (file {stored}, engine {})", cfg.snapshot_dtype));
    }
    if state_bytes.len() as u64 != cfg.snapshot_floats * dtype_size(cfg.snapshot_dtype)? as u64 {
        return Err("state payload size mismatch".into());
    }
    let digest = sha256_digest(state_bytes);
    if digest.as_str().as_bytes() != get_bytes(VT_S_STATE_DIGEST, "state_digest")? {
        return Err("state_digest mismatch".into());
    }
    Ok((hash, decode_elems(state_bytes, cfg.snapshot_dtype)?, digest))
}

pub struct DiskBlobStore {
    dir: PathBuf,
    cfg: KvTierConfig,
    layout: Digest,
}

impl DiskBlobStore {
    pub fn open(root: impl AsRef<Path>, cfg: KvTierConfig) -> Result<Self, String> {
        cfg.validate()?;
        let layout = cfg.layout_digest();
        let dir = root
            .as_ref()
            .join(&cfg.model_digest.as_str()[..16])
            .join(&layout.as_str()[..16]);
        fs::create_dir_all(&dir).map_err(|e| format!("create {}: {e}", dir.display()))?;
        Ok(Self { dir, cfg, layout })
    }

    pub fn block_path(&self, hash: &BlockHash) -> PathBuf {
        self.dir.join(format!("{}.rtkv", hex(hash)))
    }

    pub fn state_path(&self, hash: &BlockHash) -> PathBuf {
        self.dir.join(format!("{}.rtst", hex(hash)))
    }

    fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
        let tmp = path.with_extension(format!("tmp.{}", std::process::id()));
        let mut f = File::create(&tmp).map_err(|e| format!("create {}: {e}", tmp.display()))?;
        f.write_all(bytes).map_err(|e| format!("write {}: {e}", tmp.display()))?;
        f.sync_all().map_err(|e| format!("sync {}: {e}", tmp.display()))?;
        drop(f);
        fs::rename(&tmp, path).map_err(|e| format!("rename {}: {e}", path.display()))?;
        Ok(())
    }

    pub fn persist_block(&self, rec: &BlockRecord) -> Result<(PathBuf, Digest, Persisted), String> {
        let path = self.block_path(&rec.hash);
        let (blob, page_digest, receipt) = encode_block_blob(rec, &self.cfg, &self.layout)?;
        if path.exists() {
            let existing = fs::read(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
            let decoded = decode_block_blob(&existing, &self.cfg, &self.layout)?;
            return if decoded.receipt == receipt {
                Ok((path, page_digest, Persisted::AlreadyPresent { receipt }))
            } else {
                Err(format!("disk block {} exists with different receipt", hex(&rec.hash)))
            };
        }
        Self::write_atomic(&path, &blob)?;
        let rows = self.cfg.slots.iter().map(|s| s.kv_heads).sum();
        Ok((path, page_digest, Persisted::Written { receipt, rows }))
    }

    pub fn persist_state(&self, rec: &StateRecord) -> Result<(PathBuf, Persisted), String> {
        let path = self.state_path(&rec.hash);
        let (blob, digest) = encode_state_blob(rec, &self.cfg, &self.layout)?;
        if path.exists() {
            let existing = fs::read(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
            let (_, _, have) = decode_state_blob(&existing, &self.cfg, &self.layout)?;
            return if have == digest {
                Ok((path, Persisted::AlreadyPresent { receipt: digest }))
            } else {
                Err(format!("disk state {} exists with different digest", hex(&rec.hash)))
            };
        }
        Self::write_atomic(&path, &blob)?;
        Ok((path, Persisted::Written { receipt: digest, rows: 1 }))
    }

    pub fn load_block(&self, hash: &BlockHash) -> Result<DecodedBlockBlob, String> {
        let bytes = fs::read(self.block_path(hash)).map_err(|e| format!("read .rtkv: {e}"))?;
        let decoded = decode_block_blob(&bytes, &self.cfg, &self.layout)?;
        if &decoded.hash != hash {
            return Err("disk .rtkv hash does not match filename".into());
        }
        Ok(decoded)
    }

    pub fn load_state_if_present(&self, hash: &BlockHash) -> Result<Option<Vec<f32>>, String> {
        let path = self.state_path(hash);
        if !path.exists() {
            return Ok(None);
        }
        let bytes = fs::read(&path).map_err(|e| format!("read .rtst: {e}"))?;
        let (got_hash, state, _) = decode_state_blob(&bytes, &self.cfg, &self.layout)?;
        if &got_hash != hash {
            return Err("disk .rtst hash does not match filename".into());
        }
        Ok(Some(state))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rt::abi::rt_kv_slot_desc;

    fn test_cfg() -> KvTierConfig {
        let pt = 4u32;
        let s0 = rt_kv_slot_desc { base_float: 0, kv_heads: 2, head_dim: 8, model_layer: 0, reserved0: 0 };
        let s1 = rt_kv_slot_desc { base_float: 2 * 4 * 2 * 8, kv_heads: 1, head_dim: 16, model_layer: 3, reserved0: 0 };
        let page_floats = 2 * u64::from(pt) * (2 * 8 + 16);
        KvTierConfig {
            workspace: "rt-test".into(),
            model_id: "m".into(),
            model_digest: Digest::sha256(b"m"),
            layer_count: 8,
            page_tokens: pt,
            page_floats,
            snapshot_floats: 12,
            page_dtype: crate::rt::abi::RT_DTYPE_F32,
            snapshot_dtype: crate::rt::abi::RT_DTYPE_F32,
            slots: vec![s0, s1],
            position_contract: "rope".into(),
            tppe_digest: None,
        }
    }

    #[test]
    fn bf16_storage_is_half_size_lossless_and_dtype_checked() {
        let mut cfg = test_cfg();
        cfg.page_dtype = RT_DTYPE_BF16;
        cfg.snapshot_dtype = RT_DTYPE_BF16;
        let layout = cfg.layout_digest();
        assert_ne!(layout, test_cfg().layout_digest(), "dtype is part of the layout identity");
        let bf = |i: usize| f32::from_bits(((i as u32 * 2654435761u32) >> 16) << 16);
        let page: Vec<f32> = (0..cfg.page_floats as usize).map(bf).collect();
        let rec = BlockRecord { hash: [7u8; 32], parent: None, block_index: 0, tokens: vec![1, 2, 3, 4], salt: b"s".to_vec(), page: page.clone(), node: None };
        let (blob, _, _) = encode_block_blob(&rec, &cfg, &layout).unwrap();
        let f32_cfg = test_cfg();
        let (blob32, _, _) = encode_block_blob(&rec, &f32_cfg, &f32_cfg.layout_digest()).unwrap();
        assert!(blob.len() + (cfg.page_floats as usize) * 2 - 64 <= blob32.len(), "bf16 payload is 2 bytes per element");
        let d = decode_block_blob(&blob, &cfg, &layout).unwrap();
        assert_eq!(d.page.iter().map(|x| x.to_bits()).collect::<Vec<_>>(), page.iter().map(|x| x.to_bits()).collect::<Vec<_>>());
        // A file stored as bf16 is rejected by an f32 engine (and vice versa) even when the layout digest is forced equal.
        assert!(decode_block_blob(&blob, &f32_cfg, &layout).unwrap_err().contains("dtype mismatch"));
        assert!(decode_block_blob(&blob32, &cfg, &f32_cfg.layout_digest()).is_err());
        // Values that bf16 cannot hold exactly are refused, never rounded.
        let mut bad = rec.clone();
        bad.page[3] = 1.000_001;
        assert!(encode_block_blob(&bad, &cfg, &layout).unwrap_err().contains("bf16"));
        // State blobs too.
        let st = StateRecord { hash: [7u8; 32], state: (0..12).map(bf).collect() };
        let (sb, _) = encode_state_blob(&st, &cfg, &layout).unwrap();
        assert_eq!(decode_state_blob(&sb, &cfg, &layout).unwrap().1, st.state);
        assert!(decode_state_blob(&sb, &f32_cfg, &layout).unwrap_err().contains("dtype mismatch"));
        assert_eq!(peek_block_blob(&blob).unwrap(), ([7u8; 32], None, 0));
        assert!(peek_block_blob(b"short").is_err());
    }

    #[test]
    fn fast_sha256_matches_sha2() {
        for len in [0usize, 1, 55, 56, 63, 64, 65, 1000, 655_360] {
            let data: Vec<u8> = (0..len).map(|i| (i.wrapping_mul(31) ^ (i >> 3)) as u8).collect();
            assert_eq!(sha256_digest(&data), Digest::sha256(&data), "len {len}");
        }
    }

    #[test]
    fn flatbuffer_block_and_state_round_trip_and_tamper_checks() {
        let cfg = test_cfg();
        let layout = cfg.layout_digest();
        let dir = std::env::temp_dir().join(format!("rt-disk-blob-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let store = DiskBlobStore::open(&dir, cfg.clone()).unwrap();

        let hash = [0x42u8; 32];
        let parent = [0x11u8; 32];
        let page: Vec<f32> = (0..cfg.page_floats).map(|i| i as f32 * 0.25 - 3.0).collect();
        let rec = BlockRecord {
            hash,
            parent: Some(parent),
            block_index: 5,
            tokens: vec![10, 20, 30, 40],
            salt: b"salt".to_vec(),
            page: page.clone(),
            node: None,
        };
        let (_, _, p1) = store.persist_block(&rec).unwrap();
        assert!(matches!(p1, Persisted::Written { rows: 3, .. }));
        let (_, _, p2) = store.persist_block(&rec).unwrap();
        assert!(matches!(p2, Persisted::AlreadyPresent { .. }));

        let st_rec = StateRecord { hash, state: (0..12).map(|i| i as f32 * 1.5).collect() };
        assert!(matches!(store.persist_state(&st_rec).unwrap().1, Persisted::Written { .. }));
        assert!(matches!(store.persist_state(&st_rec).unwrap().1, Persisted::AlreadyPresent { .. }));

        let decoded = store.load_block(&hash).unwrap();
        assert_eq!(decoded.hash, hash);
        assert_eq!(decoded.parent, Some(parent));
        assert_eq!(decoded.tokens, rec.tokens);
        assert_eq!(decoded.page.iter().map(|x| x.to_bits()).collect::<Vec<_>>(),
                   page.iter().map(|x| x.to_bits()).collect::<Vec<_>>());
        let (want_h3, want_t2) = block_address_q3231(&hash, 5);
        assert_eq!(decoded.h3_q3231, want_h3);
        assert_eq!(decoded.t2_q3231, want_t2);
        assert_eq!(store.load_state_if_present(&hash).unwrap().unwrap(), st_rec.state);

        // Truncated FlatBuffer rejected
        let raw = fs::read(store.block_path(&hash)).unwrap();
        assert!(decode_block_blob(&raw[..raw.len() / 2], &cfg, &layout).is_err());

        // Flipped byte inside FlatBuffer rejected by SHA-256
        let mut tampered = raw;
        let last = tampered.len() - 1;
        tampered[last] ^= 0x01;
        assert!(decode_block_blob(&tampered, &cfg, &layout).is_err());

        // Wrong layout rejected
        let mut other_cfg = cfg.clone();
        other_cfg.page_tokens = 8;
        assert!(decode_block_blob(&fs::read(store.block_path(&hash)).unwrap(), &other_cfg, &other_cfg.layout_digest()).is_err());

        let _ = fs::remove_dir_all(&dir);
    }
}
