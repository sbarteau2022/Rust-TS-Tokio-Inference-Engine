//! B1 SSD KV tier: a fast persistent KV tier on local SSD. No SurrealDB anywhere on the hot path.
//! Evidence label: COMPONENT-TESTED (unit tests below); live numbers come from `examples/rt_b1_gates.rs`.
//! Design: docs/RT_B1_SSD_KV_TIER.md. Feature `rt-stores` (for the SQLite receipt log).
//!
//! Files are the content-addressed [`DiskBlobStore`] format, keyed by the scheduler's chained block hash:
//! `<root>/<model16>/<layout16>/<hash>.rtkv` (K/V of every attention layer for one block in the pool's own dtype,
//! SHA-256 page digest, receipt) and `<hash>.rtst` (the block-aligned recurrent snapshot, own SHA-256).
//!
//! - [`SsdSink`]: write-behind [`PersistSink`] (own thread; failures counted, never affect generation).
//! - [`SsdTier::restore_prefix`]: chain-hash a prompt, read + verify the files in parallel, and hand each
//!   verified block to the caller (which writes it straight into engine pages). The usable prefix is the
//!   longest verified run that ends on a block with a verified snapshot (hybrid models cannot roll recurrent
//!   state back). A missing/corrupt/tampered/dtype-mismatching block is a miss: the caller recomputes the suffix.
//! - Size cap: `RT_KV_SSD_MAX_BYTES` (default 16 GiB) is a hard cap on block + snapshot file bytes, enforced on
//!   write. Eviction is leaf-first over the chain-hash prefix tree (a block with cached descendants is never
//!   evicted), least recently used leaf first; a snapshot file goes with its boundary block.

use super::disk_blob::{decode_block_blob, decode_state_blob, peek_block_blob, DiskBlobStore};
use super::kv_tier::{KvTierConfig, Persisted};
use super::receipts::ReceiptLog;
use super::surreal::{hex, Digest};
use super::SinkStats;
use crate::rt::pages::{BlockHash, BlockManager};
use crate::rt::scheduler::driver::{BlockRecord, PersistSink, RestoredBlock, StateRecord};
use std::collections::{BTreeSet, HashMap};
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Environment variable naming the store root.
pub const ENV_ROOT: &str = "RT_KV_SSD_ROOT";

/// Environment variable overriding the number of restore workers (default: all cores).
pub const ENV_WORKERS: &str = "RT_KV_SSD_WORKERS";

/// Environment variable with the hard byte cap of the store (blocks + snapshots).
pub const ENV_MAX_BYTES: &str = "RT_KV_SSD_MAX_BYTES";

/// Default cap: 16 GiB (about 23 x 32k-token prefixes of the 20 KB/token hybrid model).
pub const DEFAULT_MAX_BYTES: u64 = 16 << 30;

/// Default store root: `<cwd>/db/rt-kv-ssd` (`/db/` is git-ignored), or `$RT_KV_SSD_ROOT`.
pub fn default_root() -> Result<PathBuf, String> {
    let root = match std::env::var_os(ENV_ROOT) {
        Some(p) if !p.is_empty() => PathBuf::from(p),
        _ => std::env::current_dir().map_err(|e| format!("cwd: {e}"))?.join("db").join("rt-kv-ssd"),
    };
    check_root(&root)?;
    Ok(root)
}

/// The configured cap: `$RT_KV_SSD_MAX_BYTES` (decimal bytes) or [`DEFAULT_MAX_BYTES`].
pub fn default_max_bytes() -> u64 {
    std::env::var(ENV_MAX_BYTES).ok().and_then(|v| v.trim().parse::<u64>().ok()).filter(|&n| n > 0).unwrap_or(DEFAULT_MAX_BYTES)
}

/// Refuse roots inside iCloud-synced folders (the tier is large, hot, local-only data).
pub fn check_root(root: &Path) -> Result<(), String> {
    let s = root.to_string_lossy();
    for bad in ["Mobile Documents", "CloudDocs", "com~apple~CloudDocs"] {
        if s.contains(bad) {
            return Err(format!("KV store root {s} is inside an iCloud folder ({bad}); pick a local path"));
        }
    }
    Ok(())
}

/// Chained block hashes for the complete `page_tokens`-sized blocks of `tokens` (partial tail ignored).
pub fn chain_hashes(tokens: &[u32], salt: &[u8], page_tokens: usize) -> Vec<BlockHash> {
    let mut out: Vec<BlockHash> = Vec::with_capacity(tokens.len() / page_tokens);
    for b in 0..tokens.len() / page_tokens {
        let h = BlockManager::chain_hash(out.last(), &tokens[b * page_tokens..(b + 1) * page_tokens], salt);
        out.push(h);
    }
    out
}

/// Outcome of [`SsdTier::restore_prefix`].
#[derive(Clone, Debug, Default)]
pub struct PrefixReport {
    /// Complete blocks in the requested prompt.
    pub blocks_offered: usize,
    /// Longest contiguous run of blocks whose files verified.
    pub blocks_verified: usize,
    /// Blocks the caller may use: `blocks_verified` cut back to the last block with a verified snapshot
    /// (hybrid models); equals `blocks_verified` for models without recurrent state.
    pub usable_blocks: usize,
    /// (block index, reason) for every block whose file exists but failed to load or verify.
    pub rejected: Vec<(usize, String)>,
    /// First block index with no file at all (never stored, or evicted): a clean miss.
    pub first_miss: Option<usize>,
    pub bytes_read: u64,
    pub elapsed: Duration,
}

/// Counters of the byte cap and eviction.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TierStats {
    pub total_bytes: u64,
    pub max_bytes: u64,
    pub blocks: usize,
    pub evicted_blocks: u64,
    pub evicted_bytes: u64,
    pub refused_writes: u64,
}

struct Entry {
    parent: Option<BlockHash>,
    block_bytes: u64,
    state_bytes: u64,
    children: u32,
    last_use: u64,
}

/// In-memory view of the store used for the byte cap and leaf-first eviction.
#[derive(Default)]
struct Index {
    entries: HashMap<BlockHash, Entry>,
    /// Blocks without cached descendants, oldest use first.
    leaves: BTreeSet<(u64, BlockHash)>,
    total: u64,
    /// Bytes reserved by writes in flight.
    reserved: u64,
    tick: u64,
    evicted_blocks: u64,
    evicted_bytes: u64,
    refused: u64,
}

impl Index {
    fn next_tick(&mut self) -> u64 {
        self.tick += 1;
        self.tick
    }

    fn insert(&mut self, hash: BlockHash, parent: Option<BlockHash>, block_bytes: u64, state_bytes: u64) {
        let tick = self.next_tick();
        let children;
        if let Some(old) = self.entries.remove(&hash) {
            self.total -= old.block_bytes + old.state_bytes;
            self.leaves.remove(&(old.last_use, hash));
            children = old.children;
            if let Some(p) = old.parent.and_then(|p| self.entries.get_mut(&p)) {
                p.children -= 1;
                if p.children == 0 {
                    let key = (p.last_use, old.parent.expect("parent"));
                    self.leaves.insert(key);
                }
            }
        } else {
            children = self.entries.values().filter(|e| e.parent == Some(hash)).count() as u32;
        }
        if let Some(pe) = parent.and_then(|p| self.entries.get_mut(&p).map(|e| (p, e))) {
            if pe.1.children == 0 {
                let key = (pe.1.last_use, pe.0);
                self.leaves.remove(&key);
            }
            pe.1.children += 1;
        }
        if children == 0 {
            self.leaves.insert((tick, hash));
        }
        self.total += block_bytes + state_bytes;
        self.entries.insert(hash, Entry { parent, block_bytes, state_bytes, children, last_use: tick });
    }

    fn touch(&mut self, hashes: &[BlockHash]) {
        let tick = self.next_tick();
        for h in hashes {
            if let Some(e) = self.entries.get_mut(h) {
                if e.children == 0 {
                    self.leaves.remove(&(e.last_use, *h));
                    self.leaves.insert((tick, *h));
                }
                e.last_use = tick;
            }
        }
    }

    fn add_state(&mut self, hash: &BlockHash, bytes: u64) {
        if let Some(e) = self.entries.get_mut(hash) {
            self.total += bytes;
            e.state_bytes += bytes;
        }
    }

    /// Evict leaves (least recently used first, never one in `protect`) until `total + reserved + need <= cap`.
    /// Returns the evicted hashes (their files are deleted by the caller) or an error if the cap cannot be met.
    fn make_room(&mut self, need: u64, cap: u64, protect: &[BlockHash]) -> Result<Vec<BlockHash>, String> {
        let mut gone = Vec::new();
        while self.total + self.reserved + need > cap {
            let victim = self.leaves.iter().find(|(_, h)| !protect.contains(h)).copied();
            let Some((tick, h)) = victim else {
                self.refused += 1;
                return Err(format!("KV store cap {cap} B cannot fit {need} more bytes (nothing evictable)"));
            };
            self.leaves.remove(&(tick, h));
            let e = self.entries.remove(&h).expect("leaf has an entry");
            self.total -= e.block_bytes + e.state_bytes;
            self.evicted_blocks += 1;
            self.evicted_bytes += e.block_bytes + e.state_bytes;
            if let Some(p) = e.parent.and_then(|p| self.entries.get_mut(&p).map(|pe| (p, pe))) {
                p.1.children -= 1;
                if p.1.children == 0 {
                    let key = (p.1.last_use, p.0);
                    self.leaves.insert(key);
                }
            }
            gone.push(h);
        }
        Ok(gone)
    }
}

/// Persistent KV tier on local SSD.
pub struct SsdTier {
    store: DiskBlobStore,
    cfg: KvTierConfig,
    layout: Digest,
    nocache: bool,
    workers: usize,
    max_bytes: u64,
    index: Mutex<Index>,
    /// Largest observed file overhead beyond the raw payload (bytes); 0 = not yet learned (conservative 4096).
    overhead: std::sync::atomic::AtomicU64,
    /// Same for snapshot files.
    state_overhead: std::sync::atomic::AtomicU64,
}

fn read_file(path: &Path, nocache: bool) -> Result<Vec<u8>, String> {
    let mut f = File::open(path).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            format!("miss: {}", path.display())
        } else {
            format!("open {}: {e}", path.display())
        }
    })?;
    #[cfg(target_os = "macos")]
    if nocache {
        use std::os::fd::AsRawFd;
        extern "C" {
            fn fcntl(fd: i32, cmd: i32, ...) -> i32;
        }
        const F_NOCACHE: i32 = 48;
        // SAFETY: valid open fd; F_NOCACHE takes an int argument and has no memory effects.
        unsafe { fcntl(f.as_raw_fd(), F_NOCACHE, 1) };
    }
    #[cfg(not(target_os = "macos"))]
    let _ = nocache;
    let len = f.metadata().map_err(|e| format!("stat {}: {e}", path.display()))?.len() as usize;
    let mut v = Vec::with_capacity(len);
    f.read_to_end(&mut v).map_err(|e| format!("read {}: {e}", path.display()))?;
    Ok(v)
}

impl SsdTier {
    /// Open (and index) the store under `root` with the configured byte cap ([`default_max_bytes`]).
    pub fn open(root: impl AsRef<Path>, cfg: KvTierConfig) -> Result<Self, String> {
        check_root(root.as_ref())?;
        let layout = cfg.layout_digest();
        let store = DiskBlobStore::open(root, cfg.clone())?;
        // Restore is CPU-bound (digest + copy), so use every core, or $RT_KV_SSD_WORKERS.
        let workers = std::env::var(ENV_WORKERS)
            .ok()
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or_else(|| std::thread::available_parallelism().map_or(4, |n| n.get()))
            .clamp(1, 32);
        let tier = Self { store, cfg, layout, nocache: false, workers, max_bytes: default_max_bytes(), index: Mutex::new(Index::default()), overhead: std::sync::atomic::AtomicU64::new(0), state_overhead: std::sync::atomic::AtomicU64::new(0) };
        tier.rebuild_index()?;
        tier.enforce_cap();
        Ok(tier)
    }

    /// Bypass the OS page cache on reads (macOS `F_NOCACHE`).
    pub fn with_nocache(mut self, on: bool) -> Self {
        self.nocache = on;
        self
    }

    pub fn set_nocache(&mut self, on: bool) {
        self.nocache = on;
    }

    pub fn with_workers(mut self, n: usize) -> Self {
        self.workers = n.max(1);
        self
    }

    /// Set the hard byte cap; evicts immediately if the store is already over it.
    pub fn with_max_bytes(mut self, bytes: u64) -> Self {
        self.max_bytes = bytes.max(1);
        self.enforce_cap();
        self
    }

    pub fn max_bytes(&self) -> u64 {
        self.max_bytes
    }

    pub fn store(&self) -> &DiskBlobStore {
        &self.store
    }

    pub fn config(&self) -> &KvTierConfig {
        &self.cfg
    }

    pub fn stats(&self) -> TierStats {
        let ix = self.index.lock().expect("index");
        TierStats {
            total_bytes: ix.total,
            max_bytes: self.max_bytes,
            blocks: ix.entries.len(),
            evicted_blocks: ix.evicted_blocks,
            evicted_bytes: ix.evicted_bytes,
            refused_writes: ix.refused,
        }
    }

    /// Hybrid model: restore needs a snapshot at the cut point.
    fn hybrid(&self) -> bool {
        self.cfg.snapshot_floats > 0
    }

    fn delete_files(&self, gone: &[BlockHash]) {
        for h in gone {
            let _ = std::fs::remove_file(self.store.block_path(h));
            let _ = std::fs::remove_file(self.store.state_path(h));
        }
    }

    fn enforce_cap(&self) {
        let gone = self.index.lock().expect("index").make_room(0, self.max_bytes, &[]).unwrap_or_default();
        self.delete_files(&gone);
    }

    /// Rebuild the eviction index from the files on disk (identity from each block's header; no digest checks).
    fn rebuild_index(&self) -> Result<(), String> {
        let dir = self.store.block_path(&[0u8; 32]).parent().map(Path::to_path_buf).ok_or("store dir")?;
        let mut files: Vec<(PathBuf, u64, std::time::SystemTime)> = Vec::new();
        let mut states: HashMap<String, u64> = HashMap::new();
        for ent in std::fs::read_dir(&dir).map_err(|e| format!("read_dir {}: {e}", dir.display()))?.flatten() {
            let path = ent.path();
            let Ok(md) = ent.metadata() else { continue };
            match path.extension().and_then(|e| e.to_str()) {
                Some("rtkv") => files.push((path, md.len(), md.modified().unwrap_or(std::time::UNIX_EPOCH))),
                Some("rtst") => {
                    if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                        states.insert(stem.to_string(), md.len());
                    }
                }
                _ => {}
            }
        }
        let next = AtomicUsize::new(0);
        let found: Mutex<Vec<(BlockHash, Option<BlockHash>, u64, std::time::SystemTime)>> = Mutex::new(Vec::new());
        std::thread::scope(|sc| {
            for _ in 0..self.workers.min(files.len().max(1)) {
                sc.spawn(|| loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some((path, len, mtime)) = files.get(i) else { break };
                    if let Ok(bytes) = std::fs::read(path) {
                        if let Ok((h, p, _)) = peek_block_blob(&bytes) {
                            if hex(&h) == path.file_stem().and_then(|s| s.to_str()).unwrap_or("") {
                                found.lock().expect("found").push((h, p, *len, *mtime));
                            }
                        }
                    }
                });
            }
        });
        let mut found = found.into_inner().expect("found");
        found.sort_by_key(|f| f.3); // oldest mtime first: recency order survives a restart
        let mut ix = self.index.lock().expect("index");
        *ix = Index::default();
        for f in found {
            let sb = states.get(&hex(&f.0)).copied().unwrap_or(0);
            ix.insert(f.0, f.1, f.2, sb);
        }
        Ok(())
    }

    fn block_bound(&self, rec: &BlockRecord) -> u64 {
        let payload = self.cfg.page_floats * if self.cfg.page_dtype == crate::rt::abi::RT_DTYPE_BF16 { 2 } else { 4 };
        payload + Some(self.overhead.load(Ordering::Relaxed)).filter(|&o| o > 0).unwrap_or(4096) + 128 + 4 * u64::from(self.cfg.page_tokens) + 24 * self.cfg.slots.len() as u64 + rec.salt.len() as u64
    }

    fn state_bound(&self) -> u64 {
        self.cfg.snapshot_floats * if self.cfg.snapshot_dtype == crate::rt::abi::RT_DTYPE_BF16 { 2 } else { 4 } + Some(self.state_overhead.load(Ordering::Relaxed)).filter(|&o| o > 0).unwrap_or(2048) + 128
    }

    /// Write one block (write-behind path). Makes room first (leaf-first eviction, never the new block's own
    /// parent), so `total <= max_bytes` holds at every instant.
    pub fn persist_block(&self, rec: &BlockRecord) -> Result<Persisted, String> {
        let bound = self.block_bound(rec);
        let known = {
            let mut ix = self.index.lock().expect("index");
            if ix.entries.contains_key(&rec.hash) {
                true
            } else {
                if rec.parent.is_some_and(|p| !ix.entries.contains_key(&p)) {
                    // The parent was evicted (or never stored): a child without its parent can never be
                    // restored (prefix lookup stops at the first miss) and would break leaf-first closure.
                    ix.refused += 1;
                    return Err("skipped: parent block is not in the SSD tier".into());
                }
                let protect: Vec<BlockHash> = rec.parent.into_iter().collect();
                let gone = ix.make_room(bound, self.max_bytes, &protect)?;
                ix.reserved += bound;
                drop(ix);
                self.delete_files(&gone);
                false
            }
        };
        let res = self.store.persist_block(rec);
        let mut ix = self.index.lock().expect("index");
        if !known {
            ix.reserved -= bound;
        }
        match res {
            Ok((path, _, p)) => {
                if known {
                    ix.touch(&[rec.hash]);
                } else {
                    let len = std::fs::metadata(&path).map_err(|e| format!("stat {}: {e}", path.display()))?.len();
                    let payload = self.cfg.page_floats * if self.cfg.page_dtype == crate::rt::abi::RT_DTYPE_BF16 { 2 } else { 4 };
                    self.overhead.fetch_max(len.saturating_sub(payload), Ordering::Relaxed);
                    ix.insert(rec.hash, rec.parent, len, 0);
                    // Pick up a snapshot file written by an earlier run for this hash.
                    if let Ok(md) = std::fs::metadata(self.store.state_path(&rec.hash)) {
                        ix.add_state(&rec.hash, md.len());
                    }
                    // Safety net if the file outgrew the reservation: evict (never the new block or its parent).
                    let protect: Vec<BlockHash> = std::iter::once(rec.hash).chain(rec.parent).collect();
                    let gone = ix.make_room(0, self.max_bytes, &protect).unwrap_or_default();
                    drop(ix);
                    self.delete_files(&gone);
                    return Ok(p);
                }
                Ok(p)
            }
            Err(e) => Err(e),
        }
    }

    /// Write the snapshot of block `rec.hash` (the block must already be stored). The snapshot is evicted
    /// together with its boundary block.
    pub fn persist_state(&self, rec: &StateRecord) -> Result<Persisted, String> {
        let bound = self.state_bound();
        let have = {
            let mut ix = self.index.lock().expect("index");
            let Some(e) = ix.entries.get(&rec.hash) else {
                return Err("snapshot for a block that is not in the SSD tier".into());
            };
            if e.state_bytes > 0 {
                true
            } else {
                let gone = ix.make_room(bound, self.max_bytes, &[rec.hash])?;
                ix.reserved += bound;
                drop(ix);
                self.delete_files(&gone);
                false
            }
        };
        let res = self.store.persist_state(rec);
        let mut ix = self.index.lock().expect("index");
        if !have {
            ix.reserved -= bound;
        }
        match res {
            Ok((path, p)) => {
                if !have && ix.entries.contains_key(&rec.hash) {
                    let len = std::fs::metadata(&path).map_err(|e| format!("stat {}: {e}", path.display()))?.len();
                    let payload = self.cfg.snapshot_floats * if self.cfg.snapshot_dtype == crate::rt::abi::RT_DTYPE_BF16 { 2 } else { 4 };
                    self.state_overhead.fetch_max(len.saturating_sub(payload), Ordering::Relaxed);
                    ix.add_state(&rec.hash, len);
                    let gone = ix.make_room(0, self.max_bytes, &[rec.hash]).unwrap_or_default();
                    drop(ix);
                    self.delete_files(&gone);
                    return Ok(p);
                }
                Ok(p)
            }
            Err(e) => Err(e),
        }
    }

    /// Load and verify one block (and its snapshot when present) for chain position `idx`.
    fn load_one(&self, idx: usize, want: &BlockHash, parent: Option<&BlockHash>, tokens: &[u32], salt: &[u8]) -> Result<(RestoredBlock, u64), String> {
        let path = self.store.block_path(want);
        let bytes = read_file(&path, self.nocache)?;
        let mut read = bytes.len() as u64;
        let d = decode_block_blob(&bytes, &self.cfg, &self.layout)?;
        drop(bytes);
        if &d.hash != want || d.parent.as_ref() != parent || d.block_index as usize != idx || d.tokens != tokens || d.salt != salt {
            return Err("block identity differs from the requested chain position".into());
        }
        let state = {
            let sp = self.store.state_path(want);
            if self.hybrid() && sp.exists() {
                let sb = read_file(&sp, self.nocache)?;
                read += sb.len() as u64;
                match decode_state_blob(&sb, &self.cfg, &self.layout) {
                    Ok((h, st, _)) if &h == want => Some(st),
                    _ => None, // a bad snapshot only removes this block as a cut point
                }
            } else {
                None
            }
        };
        Ok((
            RestoredBlock { hash: d.hash, parent: d.parent, tokens: d.tokens, salt: d.salt, page: d.page, state, node: None },
            read,
        ))
    }

    /// Read and verify the files for the complete blocks of `tokens`, in parallel, calling
    /// `visit(block_index, block)` for each verified block (from worker threads, in no fixed order).
    /// The caller writes the bytes into engine pages; only blocks `< report.usable_blocks` may be used.
    pub fn restore_prefix<F>(&self, tokens: &[u32], salt: &[u8], visit: F) -> Result<PrefixReport, String>
    where
        F: Fn(usize, RestoredBlock) -> Result<(), String> + Sync,
    {
        let t0 = Instant::now();
        let pt = self.cfg.page_tokens as usize;
        let hashes = chain_hashes(tokens, salt, pt);
        let n = hashes.len();
        let next = AtomicUsize::new(0);
        let first_fail = AtomicUsize::new(usize::MAX);
        let status: Mutex<Vec<Option<bool>>> = Mutex::new(vec![None; n]); // Some(has_verified_state)
        let rejected: Mutex<Vec<(usize, String)>> = Mutex::new(Vec::new());
        let misses: Mutex<Vec<usize>> = Mutex::new(Vec::new());
        let bytes = AtomicUsize::new(0);
        std::thread::scope(|sc| {
            for _ in 0..self.workers.min(n.max(1)) {
                sc.spawn(|| loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    if i >= n || i > first_fail.load(Ordering::Relaxed) {
                        break;
                    }
                    let parent = if i == 0 { None } else { Some(&hashes[i - 1]) };
                    let res = self
                        .load_one(i, &hashes[i], parent, &tokens[i * pt..(i + 1) * pt], salt)
                        .and_then(|(b, read)| {
                            bytes.fetch_add(read as usize, Ordering::Relaxed);
                            let has_state = b.state.is_some();
                            visit(i, b).map(|()| has_state)
                        });
                    match res {
                        Ok(has_state) => status.lock().expect("status")[i] = Some(has_state),
                        Err(e) => {
                            first_fail.fetch_min(i, Ordering::Relaxed);
                            if e.starts_with("miss:") {
                                misses.lock().expect("misses").push(i);
                            } else {
                                rejected.lock().expect("rejected").push((i, e));
                            }
                        }
                    }
                });
            }
        });
        let status = status.into_inner().expect("status");
        let mut rejected = rejected.into_inner().expect("rejected");
        rejected.sort();
        let first_miss = misses.into_inner().expect("misses").into_iter().min();
        let verified = status.iter().take_while(|s| s.is_some()).count();
        let usable = if self.hybrid() {
            status[..verified].iter().rposition(|s| *s == Some(true)).map_or(0, |p| p + 1)
        } else {
            verified
        };
        if usable > 0 {
            self.index.lock().expect("index").touch(&hashes[..usable]);
        }
        Ok(PrefixReport {
            blocks_offered: n,
            blocks_verified: verified,
            usable_blocks: usable,
            rejected,
            first_miss,
            bytes_read: bytes.load(Ordering::Relaxed) as u64,
            elapsed: t0.elapsed(),
        })
    }

    /// [`restore_prefix`](Self::restore_prefix) collected for `driver::Persistence::restore` (parents first,
    /// cut to the usable prefix). Holds every block's f32 page in memory.
    pub fn load_prefix(&self, tokens: &[u32], salt: &[u8]) -> Result<(Vec<RestoredBlock>, PrefixReport), String> {
        let slots: Mutex<Vec<Option<RestoredBlock>>> = Mutex::new((0..tokens.len() / self.cfg.page_tokens as usize).map(|_| None).collect());
        let rep = self.restore_prefix(tokens, salt, |i, b| {
            slots.lock().expect("slots")[i] = Some(b);
            Ok(())
        })?;
        let blocks = slots.into_inner().expect("slots").into_iter().take(rep.usable_blocks).map(|b| b.expect("verified block")).collect();
        Ok((blocks, rep))
    }
}

/// Record a restore outcome in the SQLite receipt log: one `loaded` row summarising the usable prefix and one
/// `rejected` row per block that failed verification (kind `restore`).
pub fn log_restore(log: &ReceiptLog, tokens: &[u32], salt: &[u8], page_tokens: usize, rep: &PrefixReport) -> Result<(), String> {
    let hashes = chain_hashes(tokens, salt, page_tokens);
    for (i, why) in &rep.rejected {
        log.record("restore", &hex(&hashes[*i]), "rejected", "", &format!("ssd block {i}: {why}"))?;
    }
    if let Some(last) = rep.usable_blocks.checked_sub(1) {
        log.record(
            "restore",
            &hex(&hashes[last]),
            "loaded",
            "",
            &format!("ssd usable={} verified={} offered={} bytes={}", rep.usable_blocks, rep.blocks_verified, rep.blocks_offered, rep.bytes_read),
        )?;
    }
    Ok(())
}

enum Job {
    Block(BlockRecord),
    State(StateRecord),
}

/// Write-behind sink onto the SSD tier (optional SQLite receipt log; no SurrealDB).
pub struct SsdSink {
    tx: Option<mpsc::Sender<Job>>,
    worker: Option<JoinHandle<()>>,
    stats: Arc<Mutex<SinkStats>>,
}

impl SsdSink {
    /// `receipts`: SQLite file path, or `None` for no receipt log.
    pub fn start(tier: Arc<SsdTier>, receipts: Option<PathBuf>) -> Result<Self, String> {
        let log = match &receipts {
            Some(p) => Some(ReceiptLog::open(p)?),
            None => None,
        };
        let stats = Arc::new(Mutex::new(SinkStats::default()));
        let st = stats.clone();
        let (tx, rx) = mpsc::channel::<Job>();
        let worker = std::thread::Builder::new()
            .name("rt-ssd-kv-sink".into())
            .spawn(move || {
                for job in rx {
                    let (kind, hash, res) = match &job {
                        Job::Block(b) => ("persist_block", hex(&b.hash), tier.persist_block(b)),
                        Job::State(s) => ("persist_state", hex(&s.hash), tier.persist_state(s)),
                    };
                    let mut s = st.lock().expect("sink stats");
                    let (outcome, digest, detail) = match &res {
                        Ok(Persisted::Written { receipt, rows }) => {
                            if kind == "persist_block" { s.blocks_written += 1 } else { s.states_written += 1 }
                            ("written", receipt.to_string(), format!("ssd rows={rows}"))
                        }
                        Ok(Persisted::AlreadyPresent { receipt }) => {
                            if kind == "persist_block" { s.blocks_present += 1 } else { s.states_present += 1 }
                            ("already_present", receipt.to_string(), "ssd".to_string())
                        }
                        Err(e) => {
                            s.failures += 1;
                            ("failed", String::new(), e.chars().take(500).collect())
                        }
                    };
                    drop(s);
                    if let Some(log) = &log {
                        if log.record(kind, &hash, outcome, &digest, &detail).is_err() {
                            st.lock().expect("sink stats").failures += 1;
                        }
                    }
                }
            })
            .map_err(|e| format!("spawn ssd sink worker: {e}"))?;
        Ok(Self { tx: Some(tx), worker: Some(worker), stats })
    }

    pub fn stats_handle(&self) -> Arc<Mutex<SinkStats>> {
        self.stats.clone()
    }

    /// Flush every queued write and return the final counters.
    pub fn finish(mut self) -> SinkStats {
        self.tx.take();
        if let Some(w) = self.worker.take() {
            let _ = w.join();
        }
        *self.stats.lock().expect("sink stats")
    }
}

impl PersistSink for SsdSink {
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

impl Drop for SsdSink {
    fn drop(&mut self) {
        self.tx.take();
        if let Some(w) = self.worker.take() {
            let _ = w.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rt::abi::{rt_kv_slot_desc, RT_DTYPE_BF16, RT_DTYPE_F32};
    use std::fs;

    const PT: u32 = 4;
    const SALT: &[u8] = b"ssd-test";

    fn cfg_dt(snapshot_floats: u64, dtype: u32) -> KvTierConfig {
        let s0 = rt_kv_slot_desc { base_float: 0, kv_heads: 2, head_dim: 8, model_layer: 0, reserved0: 0 };
        let s1 = rt_kv_slot_desc { base_float: 2 * 4 * 2 * 8, kv_heads: 1, head_dim: 16, model_layer: 3, reserved0: 0 };
        KvTierConfig {
            workspace: "rt-test".into(),
            model_id: "m".into(),
            model_digest: Digest::sha256(b"m"),
            layer_count: 8,
            page_tokens: PT,
            page_floats: 2 * u64::from(PT) * (2 * 8 + 16),
            snapshot_floats,
            page_dtype: dtype,
            snapshot_dtype: dtype,
            slots: vec![s0, s1],
            position_contract: "rope".into(),
            tppe_digest: None,
        }
    }

    fn cfg(snapshot_floats: u64) -> KvTierConfig {
        cfg_dt(snapshot_floats, RT_DTYPE_F32)
    }

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("rt-ssd-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        d
    }

    /// A value that is exactly representable in both f32 and bf16.
    fn val(i: usize, salt: usize) -> f32 {
        f32::from_bits((((i * 31 + salt * 7919) as u32 & 0x3FFF) | 0x3F00) << 16)
    }

    fn block(tier: &SsdTier, hashes: &[BlockHash], toks: &[u32], i: usize) -> BlockRecord {
        BlockRecord {
            hash: hashes[i],
            parent: if i == 0 { None } else { Some(hashes[i - 1]) },
            block_index: i as u32,
            tokens: toks[i * 4..(i + 1) * 4].to_vec(),
            salt: SALT.to_vec(),
            page: (0..tier.config().page_floats as usize).map(|k| val(k, i + toks[i * 4] as usize)).collect(),
            node: None,
        }
    }

    /// Persist the blocks of a prompt; states at the block indices in `state_at`.
    fn populate(tier: &Arc<SsdTier>, tokens: &[u32], state_at: &[usize]) -> Vec<BlockHash> {
        let hashes = chain_hashes(tokens, SALT, PT as usize);
        let mut sink = SsdSink::start(tier.clone(), None).unwrap();
        for i in 0..hashes.len() {
            sink.block(block(tier, &hashes, tokens, i));
            if state_at.contains(&i) {
                sink.state(StateRecord { hash: hashes[i], state: (0..tier.config().snapshot_floats as usize).map(|k| val(k, i)).collect() });
            }
        }
        sink.finish();
        hashes
    }

    fn prompt(blocks: usize) -> Vec<u32> {
        (0..blocks * 4).map(|i| (i * 31 % 97) as u32).collect()
    }

    /// A different prompt family: shares nothing with `prompt` (distinct first block).
    fn prompt_seeded(blocks: usize, seed: u32) -> Vec<u32> {
        (0..blocks * 4).map(|i| ((i as u32).wrapping_mul(17).wrapping_add(seed.wrapping_mul(1009))) % 251).collect()
    }

    fn dir_bytes(tier: &SsdTier) -> u64 {
        let dir = tier.store().block_path(&[0u8; 32]).parent().unwrap().to_path_buf();
        fs::read_dir(dir)
            .unwrap()
            .flatten()
            .filter(|e| matches!(e.path().extension().and_then(|x| x.to_str()), Some("rtkv" | "rtst")))
            .map(|e| e.metadata().unwrap().len())
            .sum()
    }

    #[test]
    fn round_trip_parallel_restore_is_bit_exact_and_cut_at_snapshot() {
        let root = tmp("rt");
        let tier = Arc::new(SsdTier::open(&root, cfg(12)).unwrap().with_workers(4));
        let toks = prompt(9);
        populate(&tier, &toks, &[3, 6]);
        let (blocks, rep) = tier.load_prefix(&toks, SALT).unwrap();
        assert_eq!(rep.blocks_offered, 9);
        assert_eq!(rep.blocks_verified, 9);
        assert_eq!(rep.usable_blocks, 7, "cut back to the last snapshot boundary (block 6)");
        assert!(rep.rejected.is_empty() && rep.first_miss.is_none());
        assert_eq!(blocks.len(), 7);
        let hashes = chain_hashes(&toks, SALT, 4);
        for (i, b) in blocks.iter().enumerate() {
            assert_eq!(b.tokens, &toks[i * 4..(i + 1) * 4]);
            assert_eq!(b.parent.is_none(), i == 0);
            let want = block(&tier, &hashes, &toks, i).page;
            assert_eq!(b.page.iter().map(|x| x.to_bits()).collect::<Vec<_>>(), want.iter().map(|x| x.to_bits()).collect::<Vec<_>>());
            assert_eq!(b.state.is_some(), i == 3 || i == 6);
        }
        // F_NOCACHE path returns the same bytes, and a reopened tier rebuilds the same index.
        let cold = SsdTier::open(&root, cfg(12)).unwrap().with_nocache(true);
        assert_eq!(cold.stats().total_bytes, tier.stats().total_bytes);
        let (b2, r2) = cold.load_prefix(&toks, SALT).unwrap();
        assert_eq!(r2.usable_blocks, 7);
        assert_eq!(b2, blocks);
        // A different salt or prompt is a clean miss.
        assert_eq!(tier.load_prefix(&toks, b"other").unwrap().1.usable_blocks, 0);
        let mut diverged = toks.clone();
        diverged[9] ^= 1; // block 2
        let (_, rd) = tier.load_prefix(&diverged, SALT).unwrap();
        assert_eq!(rd.blocks_verified, 2);
        assert_eq!(rd.usable_blocks, 0, "no snapshot before the divergence");
        assert_eq!(rd.first_miss, Some(2));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn bf16_files_are_half_size_and_restore_bit_exact() {
        let (r32, r16) = (tmp("d32"), tmp("d16"));
        let t32 = Arc::new(SsdTier::open(&r32, cfg_dt(12, RT_DTYPE_F32)).unwrap());
        let t16 = Arc::new(SsdTier::open(&r16, cfg_dt(12, RT_DTYPE_BF16)).unwrap());
        let toks = prompt(6);
        populate(&t32, &toks, &[5]);
        populate(&t16, &toks, &[5]);
        let (b32, b16) = (t32.stats().total_bytes, t16.stats().total_bytes);
        let page_payload_16 = 6 * 256 * 2u64;
        assert!(b16 + page_payload_16 <= b32 + 6 * 512, "bf16 stores 2 bytes/element: {b16} vs {b32}");
        assert!(b16 >= page_payload_16);
        let (blocks, rep) = t16.load_prefix(&toks, SALT).unwrap();
        assert_eq!((rep.usable_blocks, blocks.len()), (6, 6));
        let hashes = chain_hashes(&toks, SALT, 4);
        assert_eq!(
            blocks[2].page.iter().map(|x| x.to_bits()).collect::<Vec<_>>(),
            block(&t16, &hashes, &toks, 2).page.iter().map(|x| x.to_bits()).collect::<Vec<_>>()
        );
        // An f32-dtype engine never sees bf16 files (different layout identity => clean miss).
        let wrong = SsdTier::open(&r16, cfg_dt(12, RT_DTYPE_F32)).unwrap();
        assert_eq!(wrong.load_prefix(&toks, SALT).unwrap().1.usable_blocks, 0);
        let _ = (fs::remove_dir_all(&r32), fs::remove_dir_all(&r16));
    }

    #[test]
    fn flipped_byte_is_rejected_by_digest_and_prefix_is_cut() {
        let root = tmp("corrupt");
        let tier = Arc::new(SsdTier::open(&root, cfg(12)).unwrap().with_workers(3));
        let toks = prompt(8);
        let hashes = populate(&tier, &toks, &[1, 5]);
        let path = tier.store().block_path(&hashes[3]);
        let mut raw = fs::read(&path).unwrap();
        // Flip a byte inside the page data (found by its known floats): the FlatBuffers structure still
        // verifies, so only the SHA-256 page digest can catch it.
        let first = block(&tier, &hashes, &toks, 3).page;
        let needle: Vec<u8> = first[10..14].iter().flat_map(|x| x.to_le_bytes()).collect();
        let at = raw.windows(needle.len()).position(|w| w == &needle[..]).expect("page data in file");
        raw[at + 3] ^= 0x01;
        fs::write(&path, raw).unwrap();
        let (blocks, rep) = tier.load_prefix(&toks, SALT).unwrap();
        assert_eq!(rep.blocks_verified, 3);
        assert_eq!(rep.usable_blocks, 2, "snapshot at block 1 is the last usable boundary");
        assert_eq!(blocks.len(), 2);
        assert!(rep.rejected.iter().any(|(i, why)| *i == 3 && why.contains("page_digest mismatch")), "{:?}", rep.rejected);
        // Truncated files are rejected; missing files are clean misses.
        fs::write(&path, b"junk").unwrap();
        let r = tier.load_prefix(&toks, SALT).unwrap();
        assert_eq!(r.0.len(), 2);
        assert_eq!(r.1.rejected.len(), 1);
        fs::remove_file(&path).unwrap();
        let r = tier.load_prefix(&toks, SALT).unwrap();
        assert_eq!(r.0.len(), 2);
        assert!(r.1.rejected.is_empty() && r.1.first_miss == Some(3));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn corrupt_snapshot_removes_only_the_cut_point() {
        let root = tmp("badstate");
        let tier = Arc::new(SsdTier::open(&root, cfg(12)).unwrap());
        let toks = prompt(8);
        let hashes = populate(&tier, &toks, &[1, 5]);
        let sp = tier.store().state_path(&hashes[5]);
        let mut sraw = fs::read(&sp).unwrap();
        let last = sraw.len() - 1;
        sraw[last] ^= 0x80;
        fs::write(&sp, sraw).unwrap();
        let (blocks, rep) = tier.load_prefix(&toks, SALT).unwrap();
        assert_eq!(rep.blocks_verified, 8, "pages are fine");
        assert_eq!((rep.usable_blocks, blocks.len()), (2, 2), "but block 5 is no longer a cut point");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn non_recurrent_model_needs_no_snapshot_and_root_guard() {
        let root = tmp("plain");
        let tier = Arc::new(SsdTier::open(&root, cfg(0)).unwrap());
        let toks = prompt(5);
        populate(&tier, &toks, &[]);
        let (blocks, rep) = tier.load_prefix(&toks, SALT).unwrap();
        assert_eq!((rep.usable_blocks, blocks.len()), (5, 5));
        let seen = Mutex::new(Vec::new());
        let rep = tier
            .restore_prefix(&toks[..8], SALT, |i, b| {
                seen.lock().unwrap().push((i, b.tokens.len()));
                Ok(())
            })
            .unwrap();
        assert_eq!(rep.usable_blocks, 2);
        assert_eq!(seen.lock().unwrap().len(), 2);
        // A visitor failure rejects that block and cuts the prefix.
        let rep = tier.restore_prefix(&toks, SALT, |i, _| if i == 2 { Err("pool write failed".into()) } else { Ok(()) }).unwrap();
        assert_eq!(rep.usable_blocks, 2);
        assert!(SsdTier::open("/Users/x/Library/Mobile Documents/com~apple~CloudDocs/kv", cfg(0)).is_err());
        assert!(check_root(Path::new("/Users/x/repo/db/rt-kv-ssd")).is_ok());
        let _ = fs::remove_dir_all(&root);
    }

    /// Every stored block's ancestors must still be stored: leaf-first eviction.
    fn assert_prefix_closed(tier: &SsdTier, families: &[(Vec<u32>, Vec<BlockHash>)]) {
        for (_, hashes) in families {
            let mut seen_gap = false;
            for h in hashes {
                let present = tier.store().block_path(h).exists();
                assert!(!(present && seen_gap), "a block survives although an ancestor was evicted");
                if !present {
                    seen_gap = true;
                }
            }
        }
    }

    #[test]
    fn cap_is_hard_under_adversarial_inserts_and_eviction_is_leaf_first() {
        let root = tmp("cap");
        let cap = 40 * 1024;
        let tier = Arc::new(SsdTier::open(&root, cfg(12)).unwrap().with_max_bytes(cap));
        let mut families: Vec<(Vec<u32>, Vec<BlockHash>)> = Vec::new();
        let mut rng = 0x9E3779B97F4A7C15u64;
        let mut next = || {
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            rng
        };
        for round in 0..120u32 {
            // Adversarial: new families, extensions of old ones, forks, snapshots at random depths.
            let r = next();
            let (toks, from) = if families.is_empty() || r % 3 == 0 {
                (prompt_seeded(2 + (r % 7) as usize, round), 0)
            } else {
                let (t, h) = &families[(r as usize / 7) % families.len()];
                let keep = 1 + (r as usize / 3) % h.len();
                let mut t2 = t[..keep * 4].to_vec();
                t2.extend(prompt_seeded(1 + (r % 4) as usize, round + 1000).into_iter().map(|x| x + 300));
                (t2, keep)
            };
            let hashes = chain_hashes(&toks, SALT, 4);
            let mut sink = SsdSink::start(tier.clone(), None).unwrap();
            for i in from..hashes.len() {
                sink.block(block(&tier, &hashes, &toks, i));
                if next() % 4 == 0 {
                    sink.state(StateRecord { hash: hashes[i], state: (0..12).map(|k| val(k, i)).collect() });
                }
            }
            sink.finish(); // refused writes (nothing evictable) are allowed; exceeding the cap is not
            families.push((toks, hashes));
            let s = tier.stats();
            assert!(s.total_bytes <= cap, "cap exceeded: {} > {cap}", s.total_bytes);
            assert!(dir_bytes(&tier) <= cap, "files on disk exceed the cap: {} > {cap}", dir_bytes(&tier));
            assert_eq!(dir_bytes(&tier), s.total_bytes, "index and disk agree");
            assert_prefix_closed(&tier, &families);
        }
        let s = tier.stats();
        assert!(s.evicted_blocks > 20, "the test must actually evict: {s:?}");
        // A fresh open rebuilds the same index and keeps the invariants.
        let reopened = SsdTier::open(&root, cfg(12)).unwrap().with_max_bytes(cap);
        assert_eq!(reopened.stats().total_bytes, s.total_bytes);
        assert_prefix_closed(&reopened, &families);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn recency_breaks_ties_snapshots_leave_with_their_block_and_eviction_is_a_clean_miss() {
        let root = tmp("lru");
        let probe = Arc::new(SsdTier::open(tmp("lru-probe"), cfg(12)).unwrap());
        populate(&probe, &prompt_seeded(1, 1), &[0]);
        let one = probe.stats().total_bytes; // one block + its snapshot
        // Room for four block+snapshot units.
        let tier = Arc::new(SsdTier::open(&root, cfg(12)).unwrap().with_max_bytes(one * 4 + one / 2));
        let (a, b) = (prompt_seeded(2, 11), prompt_seeded(2, 22));
        let ha = populate(&tier, &a, &[0, 1]);
        let hb = populate(&tier, &b, &[0, 1]);
        assert_eq!(tier.stats().blocks, 4, "{:?} one={one}", tier.stats());
        // Use family A (restore touches it): B's leaf is now the least recently used leaf.
        let (_, rep) = tier.load_prefix(&a, SALT).unwrap();
        assert_eq!(rep.usable_blocks, 2);
        let c = prompt_seeded(1, 33);
        let hc = populate(&tier, &c, &[0]);
        assert!(!tier.store().block_path(&hb[1]).exists(), "LRU leaf of the colder family goes first");
        assert!(!tier.store().state_path(&hb[1]).exists(), "its snapshot goes with it");
        assert!(tier.store().block_path(&hb[0]).exists(), "its parent stays until it becomes the victim");
        assert!(tier.store().block_path(&ha[1]).exists() && tier.store().block_path(&hc[0]).exists());
        // Evict the rest of B by pressure; the prefix then restores as a clean miss (no rejection).
        populate(&tier, &prompt_seeded(1, 44), &[0]);
        let (_, rep) = tier.load_prefix(&b, SALT).unwrap();
        assert!(rep.rejected.is_empty(), "{:?}", rep.rejected);
        assert!(rep.first_miss.is_some());
        assert!(tier.stats().total_bytes <= tier.max_bytes());
        // A block that alone exceeds the cap is refused, never stored.
        let tiny = SsdTier::open(tmp("lru-tiny"), cfg(12)).unwrap().with_max_bytes(100);
        let toks = prompt(1);
        let hs = chain_hashes(&toks, SALT, 4);
        assert!(tiny.persist_block(&block(&tiny, &hs, &toks, 0)).is_err());
        assert_eq!(tiny.stats().total_bytes, 0);
        let _ = fs::remove_dir_all(&root);
    }
}
