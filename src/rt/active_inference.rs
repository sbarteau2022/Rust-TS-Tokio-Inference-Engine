//! Active Inference + FEP Forward-Pass Resource Policy & Anti-Reward-Hacking.
//!
//! Grounded in:
//! - `ACTIVE-INFERENCE-RESOURCE-POLICY-DESIGN.md` (fail-closed Q32.31 selector)
//! - `ATTENTION-ECONOMICS-FEP.md` (Recall-vs-Recompute Law, SoA DAG, I-RECALL)
//! - `AttentionEconomicsAndActiveInference-Spec.md` (2026-11-02 correction:
//!   ratio `Q/(H+cN)` alone is vulnerable to reward-hacking; requires hard
//!   quality floor `Omega_min`, hard budget `E_alloc`, and calibrated costs)
//! - `UNIVERSAL-DECODER-DESIGN.md` (exact attention parity; bounded top-k /
//!   HOLA surprise caching is an explicitly gated ablation, never mixed into
//!   exact causal attention)
//!
//! All policy magnitudes use exact signed `Q32_31` (`raw / 2^31`) integer
//! comparisons with zero float drift.

use crate::cordic::q32_31::Q32_31;
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};

/// Single declared resource denomination. Mixed-unit candidates are rejected.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ResourceUnit {
    Cycles,
    Tokens,
    MicroJoules,
    Steps,
    Custom(u32),
}

/// Forward-pass execution arm selected by the active-inference policy.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ExecutionArm {
    /// Depth 0: recall an uninvalidated cached conclusion / exact prefix.
    RecallCached,
    /// Bounded exact attention or HOLA surprise-gated (`beta * ||e||`) read.
    BoundedAttention { depth_k: u32 },
    /// Full forward-pass recomputation over all eligible causal tokens.
    FullRecompute,
}

/// One candidate action evaluated by the fail-closed resource selector.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ActionCandidate {
    pub id: u64,
    pub unit: ResourceUnit,
    /// Judge-calibrated lower bound on output quality in `[0, ONE]`.
    pub quality_lower_bound: Q32_31,
    /// Expected information gain in `[0, ONE]`.
    pub information_gain: Q32_31,
    /// Upper-bound resource cost in `unit` (`>= 0`).
    pub cost_upper_bound: Q32_31,
    pub reversible: bool,
    pub arm: ExecutionArm,
}

/// Fail-closed active-inference policy parameters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ActiveInferencePolicy {
    pub unit: ResourceUnit,
    /// Hard budget ceiling `E_alloc >= 0` in `unit`.
    pub remaining_budget: Q32_31,
    /// Hard quality floor `Omega_min` in `[0, ONE]` (blocks cheap low-Q shortcuts).
    pub quality_floor: Q32_31,
    /// When true, only reversible actions are admissible.
    pub require_reversible: bool,
    /// Dissipation weight `beta` for FEP session bound `F = complexity + beta*dissipation - accuracy`.
    pub beta_dissipation: Q32_31,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PolicyError {
    EmptyCandidates,
    DuplicateId(u64),
    InvalidQuality(u64),
    InvalidInformationGain(u64),
    NegativeCost(u64),
    InvalidPolicyBounds,
    /// No candidate satisfied quality floor, budget, unit, and reversibility.
    NoAdmissibleCandidate,
}

fn validate_unit_interval(v: Q32_31) -> bool {
    v.0 >= 0 && v.0 <= Q32_31::ONE.0
}

/// Fail-closed Q32.31 selector minimizing `(cost, -information_gain, -quality_lower_bound, id)`
/// over candidates satisfying `quality >= quality_floor`, `cost <= remaining_budget`,
/// `unit == policy.unit`, and optional reversibility.
pub fn select_action(
    policy: &ActiveInferencePolicy,
    candidates: &[ActionCandidate],
) -> Result<ActionCandidate, PolicyError> {
    if !validate_unit_interval(policy.quality_floor) || policy.remaining_budget.0 < 0 || policy.beta_dissipation.0 < 0 {
        return Err(PolicyError::InvalidPolicyBounds);
    }
    if candidates.is_empty() {
        return Err(PolicyError::EmptyCandidates);
    }

    let mut seen_ids = HashSet::with_capacity(candidates.len());
    let mut best: Option<ActionCandidate> = None;

    for &c in candidates {
        if !seen_ids.insert(c.id) {
            return Err(PolicyError::DuplicateId(c.id));
        }
        if !validate_unit_interval(c.quality_lower_bound) {
            return Err(PolicyError::InvalidQuality(c.id));
        }
        if !validate_unit_interval(c.information_gain) {
            return Err(PolicyError::InvalidInformationGain(c.id));
        }
        if c.cost_upper_bound.0 < 0 {
            return Err(PolicyError::NegativeCost(c.id));
        }

        let admissible = c.unit == policy.unit
            && c.quality_lower_bound.0 >= policy.quality_floor.0
            && c.cost_upper_bound.0 <= policy.remaining_budget.0
            && (!policy.require_reversible || c.reversible);

        if !admissible {
            continue;
        }

        let key = (
            c.cost_upper_bound.0,
            Reverse(c.information_gain.0),
            Reverse(c.quality_lower_bound.0),
            c.id,
        );
        let replace = match best {
            None => true,
            Some(prev) => {
                let prev_key = (
                    prev.cost_upper_bound.0,
                    Reverse(prev.information_gain.0),
                    Reverse(prev.quality_lower_bound.0),
                    prev.id,
                );
                key < prev_key
            }
        };
        if replace {
            best = Some(c);
        }
    }

    best.ok_or(PolicyError::NoAdmissibleCandidate)
}

/// Variational free energy step: `F = complexity + beta * dissipation - accuracy` in Q32.31.
#[inline]
pub fn free_energy_q3231(
    complexity: Q32_31,
    dissipation: Q32_31,
    accuracy: Q32_31,
    beta: Q32_31,
) -> i128 {
    let diss_term = ((beta.0 as i128) * (dissipation.0 as i128)) >> 31;
    (complexity.0 as i128) + diss_term - (accuracy.0 as i128)
}

/// Running FEP session bound with DMG-style adaptive surprise threshold
/// (`Riemann GeoResolver` §9.1: `tau_t = tau_base + kappa * sigma_t + gamma * S_t / t`).
/// Provides an `O(log T)` negative-drift bound against repeated false-positive triggers.
#[derive(Clone, Debug)]
pub struct FepSessionBound {
    steps: u64,
    surprise_count: u64,
    sum_f: i128,
    sum_sq_diff: i128,
    mean_f: i128,
    last_f: i128,
    last_threshold: i128,
    pub tau_base: Q32_31,
    pub kappa: Q32_31,
    pub gamma: Q32_31,
    pub requires_iteration: bool,
}

impl Default for FepSessionBound {
    fn default() -> Self {
        Self::new()
    }
}

fn isqrt_u128(n: u128) -> u128 {
    if n == 0 {
        return 0;
    }
    let mut x = 1u128 << ((128 - n.leading_zeros()).div_ceil(2));
    loop {
        let next = (x + n / x) >> 1;
        if next >= x {
            return x;
        }
        x = next;
    }
}

impl FepSessionBound {
    pub fn new() -> Self {
        Self::with_dmg(Q32_31::ZERO, Q32_31::from_i32(2), Q32_31::ONE)
    }

    pub fn with_dmg(tau_base: Q32_31, kappa: Q32_31, gamma: Q32_31) -> Self {
        Self {
            steps: 0,
            surprise_count: 0,
            sum_f: 0,
            sum_sq_diff: 0,
            mean_f: 0,
            last_f: 0,
            last_threshold: 0,
            tau_base,
            kappa,
            gamma,
            requires_iteration: false,
        }
    }

    pub fn steps(&self) -> u64 {
        self.steps
    }

    pub fn surprise_count(&self) -> u64 {
        self.surprise_count
    }

    pub fn last_f(&self) -> i128 {
        self.last_f
    }

    pub fn last_threshold(&self) -> i128 {
        self.last_threshold
    }

    /// Record one step's free energy `f` and flag if
    /// `f > mean_f + tau_base + kappa * sigma + gamma * (surprise_count / steps)`.
    pub fn descend(&mut self, f: i128) -> bool {
        self.last_f = f;
        if self.steps >= 3 {
            let var = (self.sum_sq_diff / ((self.steps - 1) as i128)).max(0) as u128;
            let sigma = isqrt_u128(var) as i128;
            let kappa_sigma = ((self.kappa.0 as i128).saturating_mul(sigma)) >> 31;
            let rate_drift = ((self.gamma.0 as i128).saturating_mul(self.surprise_count as i128))
                / (self.steps as i128);
            self.last_threshold = self
                .mean_f
                .saturating_add(self.tau_base.0 as i128)
                .saturating_add(kappa_sigma)
                .saturating_add(rate_drift);
            self.requires_iteration = f > self.last_threshold;
            if self.requires_iteration {
                self.surprise_count += 1;
            }
        } else {
            self.last_threshold = i128::MAX;
            self.requires_iteration = false;
        }
        self.steps += 1;
        let delta = f - self.mean_f;
        self.mean_f += delta / (self.steps as i128);
        let delta2 = f - self.mean_f;
        self.sum_f += f;
        self.sum_sq_diff = self.sum_sq_diff.saturating_add(delta.saturating_mul(delta2));
        self.requires_iteration
    }
}

/// Recall-vs-Recompute Law (`ATTENTION-ECONOMICS-FEP.md` §3):
/// Choose `RecallCached` (depth 0) when a valid cached conclusion exists (`f_recall_0 < f_recompute`),
/// else `BoundedAttention { depth_k }` if `min_k f_recall(k) < f_recompute`, else `FullRecompute`.
pub fn recall_vs_recompute(
    has_valid_cached_conclusion: bool,
    f_recall_0: i128,
    best_bounded: Option<(u32, i128)>,
    f_recompute: i128,
) -> ExecutionArm {
    if has_valid_cached_conclusion && f_recall_0 < f_recompute {
        return ExecutionArm::RecallCached;
    }
    if let Some((k, f_k)) = best_bounded {
        if f_k < f_recompute {
            return ExecutionArm::BoundedAttention { depth_k: k };
        }
    }
    ExecutionArm::FullRecompute
}

/// Audit verdict for invariant `I-RECALL`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecallAudit {
    /// Cached conclusion was used, or no valid cached conclusion existed.
    Compliant,
    /// Derivation ran `FullRecompute` while an uninvalidated cached conclusion existed.
    Wasteful,
}

/// Structure-of-Arrays (SoA) dependency DAG for cached conclusions / prefix blocks.
/// Closes Gap A: invalidates downstream dependents exactly when a producer changes.
#[derive(Clone, Debug, Default)]
pub struct ConclusionDag {
    // SoA hot columns
    pub ids: Vec<u64>,
    pub key_hashes: Vec<[u8; 32]>,
    pub value_hashes: Vec<[u8; 32]>,
    pub hits: Vec<u64>,
    pub stale: Vec<bool>,
    pub epochs: Vec<u64>,
    // Dependency edges: producer_idx -> Vec<dependent_idx>
    dependents: Vec<Vec<usize>>,
    key_index: HashMap<[u8; 32], usize>,
    next_id: u64,
    epoch: u64,
    wasteful_count: u64,
}

impl ConclusionDag {
    pub fn new() -> Self {
        Self {
            next_id: 1,
            epoch: 1,
            ..Self::default()
        }
    }

    /// Store or refresh a conclusion with its `producer_keys`.
    pub fn store(&mut self, key_hash: [u8; 32], value_hash: [u8; 32], producer_keys: &[[u8; 32]]) -> u64 {
        self.epoch += 1;
        let idx = if let Some(&existing) = self.key_index.get(&key_hash) {
            self.value_hashes[existing] = value_hash;
            self.stale[existing] = false;
            self.epochs[existing] = self.epoch;
            existing
        } else {
            let idx = self.ids.len();
            let id = self.next_id;
            self.next_id += 1;
            self.ids.push(id);
            self.key_hashes.push(key_hash);
            self.value_hashes.push(value_hash);
            self.hits.push(0);
            self.stale.push(false);
            self.epochs.push(self.epoch);
            self.dependents.push(Vec::new());
            self.key_index.insert(key_hash, idx);
            idx
        };

        for p_key in producer_keys {
            if let Some(&p_idx) = self.key_index.get(p_key) {
                if p_idx != idx && !self.dependents[p_idx].contains(&idx) {
                    self.dependents[p_idx].push(idx);
                }
            }
        }
        self.ids[idx]
    }

    /// Fetch an uninvalidated cached conclusion, incrementing `hits[]` on hit.
    pub fn fetch(&mut self, key_hash: &[u8; 32]) -> Option<[u8; 32]> {
        let &idx = self.key_index.get(key_hash)?;
        if self.stale[idx] {
            return None;
        }
        self.hits[idx] += 1;
        Some(self.value_hashes[idx])
    }

    /// Exact downstream invalidation when `producer_key` changes (returns count marked stale).
    pub fn invalidate(&mut self, producer_key: &[u8; 32]) -> usize {
        let Some(&start) = self.key_index.get(producer_key) else {
            return 0;
        };
        let mut stack = vec![start];
        let mut count = 0usize;
        while let Some(idx) = stack.pop() {
            if !self.stale[idx] {
                self.stale[idx] = true;
                count += 1;
            }
            for &dep in &self.dependents[idx] {
                if !self.stale[dep] {
                    stack.push(dep);
                }
            }
        }
        count
    }

    /// Check `I-RECALL` when an execution arm runs for `key_hash`.
    pub fn audit_execution(&mut self, key_hash: &[u8; 32], arm: ExecutionArm) -> RecallAudit {
        if arm == ExecutionArm::FullRecompute {
            if let Some(&idx) = self.key_index.get(key_hash) {
                if !self.stale[idx] {
                    self.wasteful_count += 1;
                    return RecallAudit::Wasteful;
                }
            }
        }
        RecallAudit::Compliant
    }

    pub fn wasteful_count(&self) -> u64 {
        self.wasteful_count
    }

    pub fn needs_recursive_optimization(&self) -> bool {
        self.wasteful_count >= 3
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn q(v: f64) -> Q32_31 {
        Q32_31::from_f64(v)
    }

    #[test]
    fn anti_reward_hacking_quality_floor_blocks_cheap_low_quality_shortcut() {
        // Counterexample from AttentionEconomicsAndActiveInference-Spec.md (2026-11-02):
        // Action B (Q=0.2, C=1) has lower F than A (Q=0.9, C=3), but quality floor
        // Omega_min = 0.82 must block B so the system cannot game energy by emitting junk.
        let policy = ActiveInferencePolicy {
            unit: ResourceUnit::Cycles,
            remaining_budget: q(5.0),
            quality_floor: q(0.82),
            require_reversible: false,
            beta_dissipation: q(1.0),
        };
        let candidates = [
            ActionCandidate {
                id: 1,
                unit: ResourceUnit::Cycles,
                quality_lower_bound: q(0.90),
                information_gain: q(0.75),
                cost_upper_bound: q(3.0),
                reversible: true,
                arm: ExecutionArm::FullRecompute,
            },
            ActionCandidate {
                id: 2,
                unit: ResourceUnit::Cycles,
                quality_lower_bound: q(0.20),
                information_gain: q(0.10),
                cost_upper_bound: q(1.0),
                reversible: true,
                arm: ExecutionArm::BoundedAttention { depth_k: 4 },
            },
        ];
        let picked = select_action(&policy, &candidates).unwrap();
        assert_eq!(picked.id, 1);
    }

    #[test]
    fn selector_minimizes_cost_then_info_gain_then_quality_then_id() {
        let policy = ActiveInferencePolicy {
            unit: ResourceUnit::MicroJoules,
            remaining_budget: q(4.0),
            quality_floor: q(0.80),
            require_reversible: true,
            beta_dissipation: q(1.0),
        };
        let candidates = [
            // Wrong unit, zero cost -> must be rejected
            ActionCandidate {
                id: 10,
                unit: ResourceUnit::Tokens,
                quality_lower_bound: q(0.99),
                information_gain: q(0.99),
                cost_upper_bound: Q32_31::ZERO,
                reversible: true,
                arm: ExecutionArm::RecallCached,
            },
            // Same min cost (2.0), lower info gain
            ActionCandidate {
                id: 20,
                unit: ResourceUnit::MicroJoules,
                quality_lower_bound: q(0.95),
                information_gain: q(0.40),
                cost_upper_bound: q(2.0),
                reversible: true,
                arm: ExecutionArm::BoundedAttention { depth_k: 8 },
            },
            // Same min cost (2.0), higher info gain -> wins
            ActionCandidate {
                id: 21,
                unit: ResourceUnit::MicroJoules,
                quality_lower_bound: q(0.85),
                information_gain: q(0.60),
                cost_upper_bound: q(2.0),
                reversible: true,
                arm: ExecutionArm::RecallCached,
            },
            // Over budget -> rejected
            ActionCandidate {
                id: 30,
                unit: ResourceUnit::MicroJoules,
                quality_lower_bound: q(0.99),
                information_gain: q(0.99),
                cost_upper_bound: q(4.5),
                reversible: true,
                arm: ExecutionArm::FullRecompute,
            },
        ];
        let picked = select_action(&policy, &candidates).unwrap();
        assert_eq!(picked.id, 21);
    }

    #[test]
    fn selector_fails_closed_on_invalid_or_inadmissible_sets() {
        let policy = ActiveInferencePolicy {
            unit: ResourceUnit::Steps,
            remaining_budget: q(2.0),
            quality_floor: q(0.90),
            require_reversible: false,
            beta_dissipation: q(1.0),
        };
        assert_eq!(select_action(&policy, &[]), Err(PolicyError::EmptyCandidates));
        let low = [ActionCandidate {
            id: 1,
            unit: ResourceUnit::Steps,
            quality_lower_bound: q(0.50),
            information_gain: q(0.50),
            cost_upper_bound: q(1.0),
            reversible: true,
            arm: ExecutionArm::RecallCached,
        }];
        assert_eq!(select_action(&policy, &low), Err(PolicyError::NoAdmissibleCandidate));
        let dup = [low[0], low[0]];
        assert_eq!(select_action(&policy, &dup), Err(PolicyError::DuplicateId(1)));
    }

    #[test]
    fn dag_invalidation_is_exact_and_i_recall_catches_wasteful_recompute() {
        let mut dag = ConclusionDag::new();
        let k_a = [1u8; 32];
        let k_b = [2u8; 32];
        let k_c = [3u8; 32];
        let v1 = [10u8; 32];
        let v2 = [20u8; 32];

        dag.store(k_a, v1, &[]);
        dag.store(k_b, v2, &[k_a]);
        dag.store(k_c, v2, &[]);

        // Valid cached conclusion exists -> FullRecompute is flagged Wasteful
        assert_eq!(dag.audit_execution(&k_b, ExecutionArm::FullRecompute), RecallAudit::Wasteful);
        assert_eq!(dag.audit_execution(&k_b, ExecutionArm::RecallCached), RecallAudit::Compliant);
        assert!(dag.fetch(&k_b).is_some());

        // Invalidating producer k_a invalidates k_a and k_b, leaving k_c untouched
        assert_eq!(dag.invalidate(&k_a), 2);
        assert!(dag.fetch(&k_b).is_none());
        assert!(dag.fetch(&k_c).is_some());

        // Recomputing after invalidation is Compliant
        assert_eq!(dag.audit_execution(&k_b, ExecutionArm::FullRecompute), RecallAudit::Compliant);
    }

    #[test]
    fn fep_session_bound_detects_sundowning_spike() {
        let mut fep = FepSessionBound::new();
        assert!(!fep.descend(q(1.0).0 as i128));
        assert!(!fep.descend(q(1.1).0 as i128));
        assert!(!fep.descend(q(1.0).0 as i128));
        // Large spike > mean + 2*sigma triggers requires_iteration
        assert!(fep.descend(q(5.0).0 as i128));
    }
}
