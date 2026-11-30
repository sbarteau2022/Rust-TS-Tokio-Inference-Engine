//! M6 round 2: concurrent-working-set pressure gate, crossover analysis, hazard-correct policy
//! ladder (S0', R1, R1H) and the spill-vs-drop tier. GPU-free, integer-only, deterministic.
//! Evidence label: COMPONENT-TESTED (simulation of the KV prefix cache, NOT the live engine).
//! Preregistration: evidence/rt-m6/PREREG_R2.md (committed before any round-2 policy measurement).
//! Round 1 (`m6_policy_sim`, evidence/rt-m6/HEADROOM.md) is frozen; this module only reads its
//! public trace generator.

use super::m6_policy_sim::*;
use std::collections::HashMap;

/// A session is LIVE from the arrival of a request until the later of (a) that request's
/// completion and (b) the end of its continuation window: if the next request of the session
/// arrives within `LIVE_WINDOW_MS` of the completion, the session stays live across the gap;
/// otherwise it expires `LIVE_WINDOW_MS` after the completion. After its last request it is live
/// only until completion. Demand of a live session = the blocks of its most recent request
/// (prompt + decode); shared blocks are counted once (union over live sessions).
pub const LIVE_WINDOW_MS: u64 = 120_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pressure {
    pub peak_blocks: u64,
    pub peak_live_sessions: u64,
    pub cap_blocks: u64,
}
impl Pressure {
    /// peak concurrent live demand / capacity, x1000.
    pub fn x1000(&self) -> u64 {
        self.peak_blocks * 1000 / self.cap_blocks
    }
    pub fn in_gate(&self) -> bool {
        (PRESSURE_GATE_MIN_X1000..=PRESSURE_GATE_MAX_X1000).contains(&self.x1000())
    }
}
pub const PRESSURE_GATE_MIN_X1000: u64 = 1500;
pub const PRESSURE_GATE_MAX_X1000: u64 = 4000;

/// Pressure computed from the trace alone (no replay, no policy).
pub fn live_pressure(trace: &Trace, cap_blocks: u64) -> Pressure {
    // (time, order 0 = expire / 1 = grow, session, target block count)
    let mut ev: Vec<(u64, u8, u32, u64)> = Vec::new();
    for (si, s) in trace.sessions.iter().enumerate() {
        for (k, r) in s.reqs.iter().enumerate() {
            let fb = (r.ctx_len + r.decode_len) / BLOCK_TOKENS;
            ev.push((r.t_ms, 1, si as u32, fb));
            let end = r.t_ms + service_ms(r.decode_len);
            match s.reqs.get(k + 1) {
                None => ev.push((end, 0, si as u32, 0)),
                Some(nx) if nx.t_ms.saturating_sub(end) > LIVE_WINDOW_MS => ev.push((end + LIVE_WINDOW_MS, 0, si as u32, 0)),
                _ => {}
            }
        }
    }
    ev.sort();
    let mut cur = vec![0u64; trace.sessions.len()];
    let mut live = vec![false; trace.sessions.len()];
    let mut refc: HashMap<u64, u32> = HashMap::new();
    let (mut peak, mut peak_sess, mut nlive) = (0u64, 0u64, 0u64);
    for (_, kind, si, fb) in ev {
        let s = &trace.sessions[si as usize];
        let c = cur[si as usize];
        if kind == 1 {
            if !live[si as usize] {
                live[si as usize] = true;
                nlive += 1;
            }
            for i in c..fb {
                *refc.entry(s.nodes[i as usize]).or_default() += 1;
            }
            cur[si as usize] = fb.max(c);
        } else if live[si as usize] {
            for i in 0..c {
                let e = refc.get_mut(&s.nodes[i as usize]).unwrap();
                *e -= 1;
                if *e == 0 {
                    refc.remove(&s.nodes[i as usize]);
                }
            }
            cur[si as usize] = 0;
            live[si as usize] = false;
            nlive -= 1;
        }
        peak = peak.max(refc.len() as u64);
        peak_sess = peak_sess.max(nlive);
    }
    Pressure { peak_blocks: peak, peak_live_sessions: peak_sess, cap_blocks }
}

/// Concurrent sessions of context length `ctx_tokens` that fit in the KV+state budget.
pub fn crossover_sessions(ctx_tokens: u64, with_state: bool) -> u64 {
    let per = ctx_tokens * QWEN36_KV_BYTES_PER_TOKEN + if with_state { GDN_STATE_BYTES } else { 0 };
    USABLE_KV_BUDGET_BYTES / per
}

/// Round-2 workload: round 1's W1 structure with only the arrival rate re-parameterised.
pub fn r2_cfg(mean_arrival_ms: u64) -> WorkloadCfg {
    let mut c = WorkloadCfg::w1();
    c.mean_arrival_ms = mean_arrival_ms;
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crossover_matches_machine_numbers() {
        assert_eq!(crossover_sessions(32_768, false), 24);
        assert_eq!(crossover_sessions(32_768, true), 23);
        assert!(crossover_sessions(8_192, true) > 80);
        assert!(crossover_sessions(131_072, true) < 7);
    }

    #[test]
    fn pressure_is_concurrent_not_cumulative() {
        let t = generate_trace(3, &WorkloadCfg::small());
        let p = live_pressure(&t, 1000);
        let inf = replay(&t, 1_000_000, Arm::Inf).peak_resident_blocks; // cumulative footprint
        assert!(p.peak_blocks > 0 && p.peak_blocks <= inf, "live {} <= cumulative {}", p.peak_blocks, inf);
        assert!(p.peak_live_sessions >= 1 && p.peak_live_sessions <= 40);
    }

    /// Trace-only calibration of the arrival rate (reads NO policy result). Env: M6_SEEDS, M6_ARRIVALS.
    #[test]
    #[ignore]
    fn m6_r2_pressure_calibration() {
        let seeds: Vec<u64> = std::env::var("M6_SEEDS").unwrap().split_whitespace().map(|x| x.parse().unwrap()).collect();
        let arr: Vec<u64> = std::env::var("M6_ARRIVALS").unwrap().split_whitespace().map(|x| x.parse().unwrap()).collect();
        for a in arr {
            for &s in &seeds {
                let p = live_pressure(&generate_trace(s, &r2_cfg(a)), NOMINAL_CAP_BLOCKS);
                println!(
                    "M6R2CAL {{\"mean_arrival_ms\":{},\"seed\":{},\"peak_live_blocks\":{},\"peak_live_sessions\":{},\"pressure_x1000\":{}}}",
                    a, s, p.peak_blocks, p.peak_live_sessions, p.x1000()
                );
            }
        }
    }
}
