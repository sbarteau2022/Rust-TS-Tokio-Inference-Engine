//! Local SQLite receipt log for store operations. PROPOSED.
//!
//! One row per persistence or restore event, written by the sink worker and
//! the restart path. SQLite is the local authority for "what the runtime did";
//! HyperDX export (a later slice) reads from here, never the reverse.
//! No tensors are stored here: only digests, counts and outcomes.

use rusqlite::{params, Connection};
use std::path::Path;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Receipt {
    pub seq: i64,
    pub kind: String,
    pub block_hash: String,
    pub outcome: String,
    pub receipt_digest: String,
    pub detail: String,
}

pub struct ReceiptLog {
    conn: Connection,
}

impl ReceiptLog {
    pub fn open(path: &Path) -> Result<Self, String> {
        let conn = Connection::open(path).map_err(|e| format!("open {}: {e}", path.display()))?;
        Self::init(conn)
    }

    pub fn in_memory() -> Result<Self, String> {
        Self::init(Connection::open_in_memory().map_err(|e| e.to_string())?)
    }

    fn init(conn: Connection) -> Result<Self, String> {
        conn.execute_batch(
            "PRAGMA journal_mode=WAL;
             CREATE TABLE IF NOT EXISTS rt_store_receipt (
               seq INTEGER PRIMARY KEY AUTOINCREMENT,
               at_unix_ms INTEGER NOT NULL,
               kind TEXT NOT NULL CHECK (kind IN ('persist_block','persist_state','restore','migrate')),
               block_hash TEXT NOT NULL,
               outcome TEXT NOT NULL CHECK (outcome IN ('written','already_present','failed','loaded','rejected','adopted','refused')),
               receipt_digest TEXT NOT NULL,
               detail TEXT NOT NULL
             );",
        )
        .map_err(|e| e.to_string())?;
        Ok(Self { conn })
    }

    pub fn record(&self, kind: &str, block_hash: &str, outcome: &str, receipt_digest: &str, detail: &str) -> Result<(), String> {
        let ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        self.conn
            .execute(
                "INSERT INTO rt_store_receipt (at_unix_ms, kind, block_hash, outcome, receipt_digest, detail) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![ms, kind, block_hash, outcome, receipt_digest, detail],
            )
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    /// Read back every receipt in insertion order.
    pub fn all(&self) -> Result<Vec<Receipt>, String> {
        let mut st = self
            .conn
            .prepare("SELECT seq, kind, block_hash, outcome, receipt_digest, detail FROM rt_store_receipt ORDER BY seq")
            .map_err(|e| e.to_string())?;
        let rows = st
            .query_map([], |r| {
                Ok(Receipt {
                    seq: r.get(0)?,
                    kind: r.get(1)?,
                    block_hash: r.get(2)?,
                    outcome: r.get(3)?,
                    receipt_digest: r.get(4)?,
                    detail: r.get(5)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_and_read_back() {
        let log = ReceiptLog::in_memory().unwrap();
        log.record("persist_block", "ab", "written", "cd", "rows=4").unwrap();
        log.record("restore", "ab", "adopted", "", "").unwrap();
        let all = log.all().unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].kind, "persist_block");
        assert_eq!(all[1].outcome, "adopted");
        assert!(log.record("bogus", "", "written", "", "").is_err(), "kind is constrained");
        assert!(log.record("restore", "", "maybe", "", "").is_err(), "outcome is constrained");
    }

    #[test]
    fn file_log_survives_reopen() {
        let dir = std::env::temp_dir().join(format!("rt-receipts-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("r.sqlite");
        let _ = std::fs::remove_file(&path);
        ReceiptLog::open(&path).unwrap().record("migrate", "", "written", "x", "").unwrap();
        assert_eq!(ReceiptLog::open(&path).unwrap().all().unwrap().len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
