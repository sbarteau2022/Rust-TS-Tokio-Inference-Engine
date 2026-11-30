//! B1 SSD KV tier: a fast persistent KV tier on local SSD. No SurrealDB anywhere on the hot path.
//! Evidence label: COMPONENT-TESTED (unit tests below); live numbers come from `examples/rt_b1_gates.rs`.
//! Design: docs/RT_B1_SSD_KV_TIER.md. Feature `rt-stores` (for the SQLite receipt log).
//!
//! Files are the existing content-addressed [`DiskBlobStore`] format, keyed by the scheduler's chained
//! block hash: `<root>/<model16>/<layout16>/<hash>.rtkv` (K/V of every attention layer for one block, SHA-256
//! page digest, receipt) and `<hash>.rtst` (the block-aligned recurrent snapshot, own SHA-256).
//!
//! - [`SsdSink`]: write-behind [`PersistSink`] (own thread; failures counted, never affect generation).
//! - [`SsdTier::restore_prefix`]: chain-hash a prompt, read + verify the files in parallel, and hand each
//!   verified block to the caller (which writes it straight into engine pages). The usable prefix is the
//!   longest verified run that ends on a block with a verified snapshot (hybrid models cannot roll recurrent
//!   state back). A missing/corrupt/tampered block is a miss: the caller recomputes the suffix.

use super::disk_blob::{decode_block_blob, decode_state_blob, DiskBlobStore};
use super::kv_tier::{KvTierConfig, Persisted};
use super::receipts::ReceiptLog;
use super::surreal::{hex, Digest};
use super::SinkStats;
use crate::rt::pages::{BlockHash, BlockManager};
use crate::rt::scheduler::driver::{BlockRecord, PersistSink, RestoredBlock, StateRecord};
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

/// Default store root: `<cwd>/db/rt-kv-ssd` (`/db/` is git-ignored), or `$RT_KV_SSD_ROOT`.
pub fn default_root() -> Result<PathBuf, String> {
    let root = match std::env::var_os(ENV_ROOT) {
        Some(p) if !p.is_empty() => PathBuf::from(p),
        _ => std::env::current_dir().map_err(|e| format!("cwd: {e}"))?.join("db").join("rt-kv-ssd"),
    };
    check_root(&root)?;
    Ok(root)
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
    /// (block index, reason) for every block that failed to load or verify.
    pub rejected: Vec<(usize, String)>,
    pub bytes_read: u64,
    pub elapsed: Duration,
}

/// Persistent KV tier on local SSD.
pub struct SsdTier {
    store: DiskBlobStore,
    cfg: KvTierConfig,
    layout: Digest,
    nocache: bool,
    workers: usize,
}

fn read_file(path: &Path, nocache: bool) -> Result<Vec<u8>, String> {
    let mut f = File::open(path).map_err(|e| format!("open {}: {e}", path.display()))?;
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
    pub fn open(root: impl AsRef<Path>, cfg: KvTierConfig) -> Result<Self, String> {
        check_root(root.as_ref())?;
        let layout = cfg.layout_digest();
        let store = DiskBlobStore::open(root, cfg.clone())?;
        // Restore is CPU-bound (digest + f32 copy), so use every core, or $RT_KV_SSD_WORKERS.
        let workers = std::env::var(ENV_WORKERS)
            .ok()
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or_else(|| std::thread::available_parallelism().map_or(4, |n| n.get()))
            .clamp(1, 32);
        Ok(Self { store, cfg, layout, nocache: false, workers })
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

    pub fn store(&self) -> &DiskBlobStore {
        &self.store
    }

    pub fn config(&self) -> &KvTierConfig {
        &self.cfg
    }

    /// Hybrid model: restore needs a snapshot at the cut point.
    fn hybrid(&self) -> bool {
        self.cfg.snapshot_floats > 0
    }

    pub fn persist_block(&self, rec: &BlockRecord) -> Result<Persisted, String> {
        self.store.persist_block(rec).map(|(_, _, p)| p)
    }

    pub fn persist_state(&self, rec: &StateRecord) -> Result<Persisted, String> {
        self.store.persist_state(rec).map(|(_, p)| p)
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
                            rejected.lock().expect("rejected").push((i, e));
                        }
                    }
                });
            }
        });
        let status = status.into_inner().expect("status");
        let mut rejected = rejected.into_inner().expect("rejected");
        rejected.sort();
        let verified = status.iter().take_while(|s| s.is_some()).count();
        let usable = if self.hybrid() {
            status[..verified].iter().rposition(|s| *s == Some(true)).map_or(0, |p| p + 1)
        } else {
            verified
        };
        Ok(PrefixReport {
            blocks_offered: n,
            blocks_verified: verified,
            usable_blocks: usable,
            rejected,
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

/// Record a restore outcome in the SQLite receipt log: one `loaded` row per usable block boundary summary
/// and one `rejected` row per block that failed verification (kind `restore`).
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
    use crate::rt::abi::rt_kv_slot_desc;
    use std::fs;

    const PT: u32 = 4;
    const SALT: &[u8] = b"ssd-test";

    fn cfg(snapshot_floats: u64) -> KvTierConfig {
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
            slots: vec![s0, s1],
            position_contract: "rope".into(),
            tppe_digest: None,
        }
    }

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("rt-ssd-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        d
    }

    /// Persist `blocks` blocks of a prompt; states at the block indices in `state_at`.
    fn populate(tier: &Arc<SsdTier>, tokens: &[u32], state_at: &[usize]) -> Vec<BlockHash> {
        let hashes = chain_hashes(tokens, SALT, PT as usize);
        let sink_tier = tier.clone();
        let mut sink = SsdSink::start(sink_tier, None).unwrap();
        for (i, h) in hashes.iter().enumerate() {
            let page: Vec<f32> = (0..tier.config().page_floats).map(|k| (i * 1000 + k as usize) as f32 * 0.5).collect();
            sink.block(BlockRecord {
                hash: *h,
                parent: if i == 0 { None } else { Some(hashes[i - 1]) },
                block_index: i as u32,
                tokens: tokens[i * 4..(i + 1) * 4].to_vec(),
                salt: SALT.to_vec(),
                page,
                node: None,
            });
            if state_at.contains(&i) {
                sink.state(StateRecord { hash: *h, state: (0..tier.config().snapshot_floats).map(|k| (i * 7 + k as usize) as f32).collect() });
            }
        }
        let st = sink.finish();
        assert_eq!(st.failures, 0);
        assert_eq!(st.blocks_written as usize, hashes.len());
        hashes
    }

    fn prompt(blocks: usize) -> Vec<u32> {
        (0..blocks * 4).map(|i| (i * 31 % 97) as u32).collect()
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
        assert!(rep.rejected.is_empty());
        assert_eq!(blocks.len(), 7);
        for (i, b) in blocks.iter().enumerate() {
            assert_eq!(b.tokens, &toks[i * 4..(i + 1) * 4]);
            assert_eq!(b.parent.is_none(), i == 0);
            let want: Vec<u32> = (0..tier.config().page_floats).map(|k| ((i * 1000 + k as usize) as f32 * 0.5).to_bits()).collect();
            assert_eq!(b.page.iter().map(|x| x.to_bits()).collect::<Vec<_>>(), want);
            assert_eq!(b.state.is_some(), i == 3 || i == 6);
        }
        // F_NOCACHE path returns the same bytes.
        let cold = SsdTier::open(&root, cfg(12)).unwrap().with_nocache(true);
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
        let _ = fs::remove_dir_all(&root);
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
        let needle: Vec<u8> = (10..14).flat_map(|k: usize| ((3 * 1000 + k) as f32 * 0.5).to_le_bytes()).collect();
        let at = raw.windows(needle.len()).position(|w| w == &needle[..]).expect("page data in file");
        raw[at + 5] ^= 0x01;
        fs::write(&path, raw).unwrap();
        let (blocks, rep) = tier.load_prefix(&toks, SALT).unwrap();
        assert_eq!(rep.blocks_verified, 3);
        assert_eq!(rep.usable_blocks, 2, "snapshot at block 1 is the last usable boundary");
        assert_eq!(blocks.len(), 2);
        assert!(rep.rejected.iter().any(|(i, why)| *i == 3 && why.contains("page_digest mismatch")), "{:?}", rep.rejected);
        // Truncated and missing files are misses too.
        fs::write(&path, b"junk").unwrap();
        assert_eq!(tier.load_prefix(&toks, SALT).unwrap().0.len(), 2);
        fs::remove_file(&path).unwrap();
        assert_eq!(tier.load_prefix(&toks, SALT).unwrap().0.len(), 2);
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
        let rep = tier.restore_prefix(&toks[..8], SALT, |i, b| {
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
}
