//! Stores integration, slice 1: SurrealDB KV tier + restart, SQLite receipts.
//! Evidence label: PROPOSED (component-tested against an ephemeral SurrealDB;
//! nothing live-measured). Design: docs/RT_STORES_INTEGRATION_DESIGN.md.
//! Feature `rt-stores`.
//!
//! - [`surreal`]  loopback SurrealDB client (ported, source-hashed)
//! - [`schema`]   vendored hypermind series + additive rt series, guarded runner
//! - [`kv_tier`]  cached prefix blocks <-> transformer_kv_page / atom / atom_address
//! - [`receipts`] local SQLite receipt log
//! - [`SurrealSink`] write-behind [`PersistSink`] on its own thread
//! - [`restore`]  load verified blocks for `driver::spawn_with`
//! - [`ssd`]      B1 SSD KV tier: content-addressed page files, write-behind sink, Surreal-free parallel
//!                prefix restore (docs/RT_B1_SSD_KV_TIER.md)

pub mod disk_blob;
pub mod disk_tier;
pub mod kv_tier;
pub mod receipts;
pub mod schema;
pub mod ssd;
pub mod surreal;

pub use disk_blob::DiskBlobStore;
pub use ssd::{SsdSink, SsdTier};
pub use disk_tier::{restore_disk_surreal, DiskSurrealSink, DiskSurrealTier};

#[cfg(test)]
mod live_tests;

use crate::rt::scheduler::driver::{BlockRecord, PersistSink, RestoredBlock, StateRecord};
use kv_tier::{KvTier, LoadReport, Persisted};
use receipts::ReceiptLog;
use std::path::PathBuf;
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use surreal::hex;

/// Counters the sink worker keeps (shared, readable while running).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SinkStats {
    pub blocks_written: u64,
    pub blocks_present: u64,
    pub states_written: u64,
    pub states_present: u64,
    pub failures: u64,
}

enum Job {
    Block(BlockRecord),
    State(StateRecord),
}

/// Write-behind sink: the driver enqueues and returns at once; one worker
/// thread owns the store and the receipt log. A failed write is counted and
/// logged, never retried silently, and never affects generation.
pub struct SurrealSink {
    tx: Option<mpsc::Sender<Job>>,
    worker: Option<JoinHandle<()>>,
    stats: Arc<Mutex<SinkStats>>,
}

impl SurrealSink {
    /// `receipts`: SQLite file path, or `None` for an in-memory log.
    pub fn start(tier: KvTier, receipts: Option<PathBuf>) -> Result<Self, String> {
        let log = match &receipts {
            Some(p) => ReceiptLog::open(p)?,
            None => ReceiptLog::in_memory()?,
        };
        let stats = Arc::new(Mutex::new(SinkStats::default()));
        let st = stats.clone();
        let (tx, rx) = mpsc::channel::<Job>();
        let worker = std::thread::Builder::new()
            .name("rt-kv-sink".into())
            .spawn(move || {
                // The log moves into the worker (rusqlite::Connection is !Sync).
                let log = log;
                for job in rx {
                    let (kind, hash, res) = match &job {
                        Job::Block(b) => ("persist_block", hex(&b.hash), tier.persist_block(b)),
                        Job::State(s) => ("persist_state", hex(&s.hash), tier.persist_state(s)),
                    };
                    let mut s = st.lock().expect("sink stats");
                    let (outcome, digest, detail) = match &res {
                        Ok(Persisted::Written { receipt, rows }) => {
                            if kind == "persist_block" {
                                s.blocks_written += 1;
                            } else {
                                s.states_written += 1;
                            }
                            ("written", receipt.to_string(), format!("rows={rows}"))
                        }
                        Ok(Persisted::AlreadyPresent { receipt }) => {
                            if kind == "persist_block" {
                                s.blocks_present += 1;
                            } else {
                                s.states_present += 1;
                            }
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
            .map_err(|e| format!("spawn sink worker: {e}"))?;
        Ok(Self { tx: Some(tx), worker: Some(worker), stats })
    }

    /// Shared counters (keep a clone before handing the sink to the driver).
    pub fn stats_handle(&self) -> Arc<Mutex<SinkStats>> {
        self.stats.clone()
    }
}

impl PersistSink for SurrealSink {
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

impl Drop for SurrealSink {
    /// Flush: close the queue and wait for every queued write.
    fn drop(&mut self) {
        self.tx.take();
        if let Some(w) = self.worker.take() {
            let _ = w.join();
        }
    }
}

/// Restart path: verified blocks for `driver::Persistence::restore`, with the
/// load outcome written to the receipt log.
pub fn restore(tier: &KvTier, max_blocks: Option<usize>, log: &ReceiptLog) -> Result<(Vec<RestoredBlock>, LoadReport), String> {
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
