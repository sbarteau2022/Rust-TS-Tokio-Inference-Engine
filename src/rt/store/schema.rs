//! Schema series for the rt stores. PROPOSED.
//!
//! Order: the vendored hypermind series (`db/surreal/hypermind`, copied
//! unchanged, pinned by `SHA256SUMS`), then the additive rt series
//! (`db/surreal/rt`). Each applied file is recorded in `schema_migration`
//! as `{version, digest}`; a recorded version whose digest differs is a hard
//! error (frozen migrations never move).
//!
//! Safety: hypermind 0004 removes legacy `kv_*` tables. The runner therefore
//! only starts on a database that is empty or whose every recorded version
//! came from this runner; anything else (for example a live hypermind
//! database migrated by another tool) is refused before any statement runs.

use super::surreal::{sq, Digest, SurrealStore};
use serde_json::Value;

pub struct Migration {
    pub version: &'static str,
    pub text: &'static str,
}

macro_rules! m {
    ($v:literal, $p:literal) => {
        Migration { version: $v, text: include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/", $p)) }
    };
}

/// Every migration, in apply order.
pub fn series() -> Vec<Migration> {
    vec![
        m!("hypermind/0001_hypermind_graph", "db/surreal/hypermind/0001_hypermind_graph.surql"),
        m!("hypermind/0002_text_embedding_bgem3", "db/surreal/hypermind/0002_text_embedding_bgem3.surql"),
        m!("hypermind/0003_nested_hyperbolic_kv", "db/surreal/hypermind/0003_nested_hyperbolic_kv.surql"),
        m!("hypermind/0004_transformer_kv_tensor_pages", "db/surreal/hypermind/0004_transformer_kv_tensor_pages.surql"),
        m!("hypermind/0005_universal_atom_lineage", "db/surreal/hypermind/0005_universal_atom_lineage.surql"),
        m!("hypermind/0006_immutable_atom_address", "db/surreal/hypermind/0006_immutable_atom_address.surql"),
        m!("hypermind/0007_globalmind_distillation_trajectories", "db/surreal/hypermind/0007_globalmind_distillation_trajectories.surql"),
        m!("hypermind/0008_superposition_holding", "db/surreal/hypermind/0008_superposition_holding.surql"),
        m!("hypermind/0009_immutable_tensor_kv", "db/surreal/hypermind/0009_immutable_tensor_kv.surql"),
        m!("hypermind/0010_native_distillation_ingress", "db/surreal/hypermind/0010_native_distillation_ingress.surql"),
        m!("hypermind/0011_atomic_trajectory_cells", "db/surreal/hypermind/0011_atomic_trajectory_cells.surql"),
        m!("hypermind/0012_capability_atlas", "db/surreal/hypermind/0012_capability_atlas.surql"),
        m!("rt/rt_0001_kv_tier", "db/surreal/rt/rt_0001_kv_tier.surql"),
    ]
}

/// The vendored copies must match the pinned `SHA256SUMS` (unchanged copies).
pub fn verify_vendored() -> Result<(), String> {
    let sums = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/db/surreal/hypermind/SHA256SUMS"));
    let mut seen = 0;
    for m in series().iter().filter(|m| m.version.starts_with("hypermind/")) {
        let file = format!("{}.surql", &m.version["hypermind/".len()..]);
        let want = sums
            .lines()
            .find_map(|l| l.split_once("  ").filter(|(_, f)| *f == file).map(|(d, _)| d))
            .ok_or_else(|| format!("{file} missing from SHA256SUMS"))?;
        let got = Digest::sha256(m.text.as_bytes());
        if got.as_str() != want {
            return Err(format!("{file}: vendored copy changed ({got} != {want})"));
        }
        seen += 1;
    }
    if seen != sums.lines().filter(|l| !l.trim().is_empty()).count() {
        return Err("SHA256SUMS lists files the series does not apply".into());
    }
    Ok(())
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MigrationReport {
    pub applied: Vec<String>,
    pub already: Vec<String>,
}

fn table_names(info: &Value) -> Vec<String> {
    info.get("tables").and_then(Value::as_object).map(|t| t.keys().cloned().collect()).unwrap_or_default()
}

/// Apply every missing migration in order; verify recorded digests.
pub fn apply(store: &SurrealStore) -> Result<MigrationReport, String> {
    verify_vendored()?;
    let all = series();
    let info = store.one("INFO FOR DB;")?;
    let tables = table_names(&info);
    let recorded: Vec<(String, String)> = if tables.iter().any(|t| t == "schema_migration") {
        store
            .rows("SELECT version, digest FROM schema_migration;")?
            .iter()
            .map(|r| {
                (
                    r.get("version").and_then(Value::as_str).unwrap_or("").to_string(),
                    r.get("digest").and_then(Value::as_str).unwrap_or("").to_string(),
                )
            })
            .collect()
    } else {
        Vec::new()
    };
    let ours = |v: &str| all.iter().any(|m| m.version == v);
    if !tables.is_empty() && (recorded.is_empty() || recorded.iter().any(|(v, _)| !ours(v))) {
        return Err(format!(
            "refusing to migrate {}/{}: database is not empty and was not migrated by the rt runner \
             (tables: {}; foreign versions: {})",
            store.config().namespace,
            store.config().database,
            tables.len(),
            recorded.iter().filter(|(v, _)| !ours(v)).count()
        ));
    }
    let mut rep = MigrationReport::default();
    for m in &all {
        let digest = Digest::sha256(m.text.as_bytes());
        if let Some((_, d)) = recorded.iter().find(|(v, _)| v == m.version) {
            if d != digest.as_str() {
                return Err(format!("{}: recorded digest {d} differs from {digest}", m.version));
            }
            rep.already.push(m.version.to_string());
            continue;
        }
        store.sql(m.text).map_err(|e| format!("{}: {e}", m.version))?;
        store
            .sql(&format!(
                "CREATE schema_migration CONTENT {{ version: {}, digest: {} }} RETURN NONE;",
                sq(m.version),
                sq(digest.as_str())
            ))
            .map_err(|e| format!("{}: record: {e}", m.version))?;
        rep.applied.push(m.version.to_string());
    }
    Ok(rep)
}

#[cfg(test)]
mod tests {
    #[test]
    fn vendored_copies_match_pins() {
        super::verify_vendored().unwrap();
        assert_eq!(super::series().len(), 13);
    }
}
