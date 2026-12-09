//! Twister stability A/B (`docs/RT_TWISTER_STABILITY_AB.md`, preregistered at 53ec224, A1 at the
//! next commit, both before this file). Test-only research code: synthetic inputs, f64, d = 16.
//!
//! `d4_lemma_*` run always. The A/B itself is `#[ignore]`d (it is a report, like the M6
//! generators): `cargo test --release twister_ab -- --ignored --nocapture`. It computes and prints
//! the verdict from the frozen rules and asserts nothing about which hypothesis wins.

const D: usize = 16;
const STEPS: usize = 6000;
const SEEDS: u64 = 8;
const PI: f64 = std::f64::consts::PI;

type Mat = [[f64; D]; D]; // column-major: m[j] is column j

struct Mix(u64);
impl Mix {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut x = self.0;
        x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        x ^ (x >> 31)
    }
    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
    fn normal(&mut self) -> f64 {
        let (a, b) = (self.unit().max(1e-300), self.unit());
        (-2.0 * a.ln()).sqrt() * (2.0 * PI * b).cos()
    }
}

fn rot(th: f64, x: &[f64; D]) -> [f64; D] {
    let (s, c) = th.sin_cos();
    let mut y = [0.0; D];
    for i in (0..D).step_by(2) {
        y[i] = c * x[i] - s * x[i + 1];
        y[i + 1] = s * x[i] + c * x[i + 1];
    }
    y
}

fn unit_vec(x: [f64; D]) -> [f64; D] {
    let n = x.iter().map(|v| v * v).sum::<f64>().sqrt();
    x.map(|v| v / n)
}

fn fro(m: &Mat) -> f64 {
    m.iter().flatten().map(|v| v * v).sum::<f64>().sqrt()
}

/// One twister step, §4.4 as written: S' = R(th)[S + b(v - R(th)^T S k) k^T].
fn step(s: &mut Mat, th: f64, k: &[f64; D], v: &[f64; D], b: f64) {
    let mut sk = [0.0; D];
    for j in 0..D {
        for i in 0..D {
            sk[i] += s[j][i] * k[j];
        }
    }
    let pred = rot(-th, &sk);
    let mut e = [0.0; D];
    for i in 0..D {
        e[i] = v[i] - pred[i];
    }
    for j in 0..D {
        let mut col = s[j];
        for i in 0..D {
            col[i] += b * e[i] * k[j];
        }
        s[j] = rot(th, &col);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Keys {
    Random,
    Coherent,
    Ar09,
}

fn deg(x: f64) -> f64 {
    x.to_radians()
}

fn schedule(name: &str) -> Vec<f64> {
    let phi = (1.0 + 5f64.sqrt()) / 2.0;
    (1..=STEPS)
        .map(|t| match name {
            "golden" => 2.0 * PI * ((t as f64) * phi).fract(),
            "cyc_out" => [deg(30.0), deg(75.0), deg(120.0)][t % 3],
            "cyc_in" => [deg(15.0), deg(30.0), deg(45.0)][t % 3],
            "cyc8_in" => if t % 2 == 0 { deg(45.0) } else { -deg(45.0) },
            fixed => deg(fixed.parse::<f64>().expect("fixed angle in degrees")),
        })
        .collect()
}

fn shuffled(mut a: Vec<f64>, seed: u64) -> Vec<f64> {
    let mut r = Mix(seed ^ 0x5348_5546_464C_4521);
    for i in (1..a.len()).rev() {
        let j = (r.next() % (i as u64 + 1)) as usize;
        a.swap(i, j);
    }
    a
}

/// Growth rate lambda for one seed: slope of ln|S|_F over steps 2000..6000 (exact through renorm).
fn lambda(angles: &[f64], keys: Keys, seed: u64, b_scale: f64) -> f64 {
    let mut r = Mix(seed);
    let mut s: Mat = [[0.0; D]; D];
    let mut log_scale = 0.0f64;
    let k0 = unit_vec(std::array::from_fn(|_| r.normal()));
    let mut k = k0;
    let (mut l2000, mut l6000) = (0.0, 0.0);
    for (idx, &th) in angles.iter().enumerate() {
        let t = idx + 1;
        k = match keys {
            Keys::Random => unit_vec(std::array::from_fn(|_| r.normal())),
            Keys::Coherent => k0,
            Keys::Ar09 => {
                let xi: [f64; D] = std::array::from_fn(|_| r.normal());
                unit_vec(std::array::from_fn(|i| 0.9 * k[i] + 0.436 * xi[i]))
            }
        };
        // v is drawn in absolute units; the state is carried as S_true = exp(log_scale) * s.
        let scale = (-log_scale).exp();
        let v: [f64; D] = std::array::from_fn(|_| r.normal() * 0.3 * scale);
        let b = b_scale * (0.2 + 0.6 * r.unit());
        step(&mut s, th, &k, &v, b);
        let f = fro(&s);
        if f > 1e100 || (f > 0.0 && f < 1e-100) {
            for c in s.iter_mut() {
                for x in c.iter_mut() {
                    *x /= f;
                }
            }
            log_scale += f.ln();
        }
        let ln_norm = log_scale + fro(&s).max(1e-300).ln();
        if t == 2000 {
            l2000 = ln_norm;
        }
        if t == 6000 {
            l6000 = ln_norm;
        }
    }
    (l6000 - l2000) / 4000.0
}

#[derive(Clone, Copy, Debug)]
struct Est {
    mean: f64,
    se: f64,
}

impl Est {
    fn zero(&self) -> bool {
        self.mean.abs() <= 3.0 * self.se + 1e-5
    }
}

fn est(angles_for_seed: impl Fn(u64) -> Vec<f64>, keys: Keys) -> Est {
    let xs: Vec<f64> = (1..=SEEDS).map(|s| lambda(&angles_for_seed(s), keys, s, 1.0)).collect();
    let n = xs.len() as f64;
    let mean = xs.iter().sum::<f64>() / n;
    let var = xs.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / (n - 1.0);
    Est { mean, se: (var / n).sqrt() }
}

const KEYS: [Keys; 3] = [Keys::Random, Keys::Coherent, Keys::Ar09];

#[test]
fn d4_lemma_gain_along_k_is_abs_e_i_theta_minus_k() {
    let mut r = Mix(0xD4);
    let mut worst = 0.0f64;
    for _ in 0..2000 {
        let th = 2.0 * PI * r.unit();
        let b = 0.05 + 0.9 * r.unit();
        let k = unit_vec(std::array::from_fn(|_| r.normal()));
        let u: [f64; D] = std::array::from_fn(|_| r.normal());
        // Linear part (v = 0) on S = u k^T.
        let mut s: Mat = std::array::from_fn(|j| u.map(|ui| ui * k[j]));
        let before = fro(&s);
        step(&mut s, th, &k, &[0.0; D], b);
        let gain = fro(&s) / before;
        let predicted = (1.0 - 2.0 * b * th.cos() + b * b).sqrt();
        worst = worst.max((gain - predicted).abs() / predicted);
        // Off-k: S = u w^T with w orthogonal to k is moved by a pure rotation (gain 1).
        let mut w: [f64; D] = std::array::from_fn(|_| r.normal());
        let dot: f64 = (0..D).map(|i| w[i] * k[i]).sum();
        for i in 0..D {
            w[i] -= dot * k[i];
        }
        let mut s2: Mat = std::array::from_fn(|j| u.map(|ui| ui * w[j]));
        let b2 = fro(&s2);
        step(&mut s2, th, &k, &[0.0; D], b);
        assert!((fro(&s2) / b2 - 1.0).abs() < 1e-12, "off-k gain must be 1");
    }
    assert!(worst < 1e-12, "k-direction gain mismatch {worst:e}");
}

#[test]
fn d4_lemma_amplifies_exactly_when_cos_below_half_k() {
    for &(th_deg, b) in &[(60.0, 0.8), (66.0, 0.8), (67.0, 0.8), (90.0, 0.2), (30.0, 0.8)] {
        let th = deg(th_deg);
        let g = (1.0 - 2.0 * b * th.cos() + b * b).sqrt();
        assert_eq!(g > 1.0, th.cos() < b / 2.0, "theta {th_deg}, K {b}");
    }
}

#[test]
#[ignore = "report: run with --release -- --ignored --nocapture"]
fn twister_ab_report() {
    let fmt = |e: &Est| format!("{:+.5} ± {:.5}{}", e.mean, e.se, if e.zero() { " (zero)" } else { "" });
    let mut d1_all_invariant = true;
    let mut d1_any_collapse = false;
    println!("## D1 shuffle invariance (ordered vs shuffled, same angle multiset)");
    for sched in ["golden", "cyc_out"] {
        for keys in KEYS {
            let ord = est(|_| schedule(sched), keys);
            let shuf = est(|s| shuffled(schedule(sched), s), keys);
            let se_diff = (ord.se.powi(2) + shuf.se.powi(2)).sqrt();
            let invariant = (ord.mean - shuf.mean).abs() <= (3.0 * se_diff).max(0.10 * ord.mean.abs());
            let collapse = !ord.zero() && shuf.mean < 0.5 * ord.mean;
            d1_all_invariant &= invariant;
            d1_any_collapse |= collapse;
            println!("{sched:<8} {keys:<9?} ordered {}  shuffled {}  -> {}", fmt(&ord), fmt(&shuf),
                     if collapse { "COLLAPSE" } else if invariant { "invariant" } else { "neither" });
        }
    }
    let mut d2_all_zero = true;
    let mut d2_any_positive = false;
    println!("\n## D2 band null (inside the band, ordered)");
    for sched in ["cyc_in", "cyc8_in"] {
        for keys in KEYS {
            let e = est(|_| schedule(sched), keys);
            d2_all_zero &= e.zero();
            d2_any_positive |= !e.zero() && e.mean > 0.0;
            println!("{sched:<8} {keys:<9?} {}", fmt(&e));
        }
    }
    let mut d3 = true;
    println!("\n## D3 band edge (fixed angle; predicted edge arccos(0.4) = 66.42 deg)");
    for th in ["60", "64", "66", "68", "70", "75"] {
        for keys in [Keys::Random, Keys::Coherent] {
            let e = est(|_| schedule(th), keys);
            let t: f64 = th.parse().unwrap();
            let ok = if t <= 66.0 { e.zero() } else if t >= 70.0 { !e.zero() && e.mean > 0.0 } else { true };
            if t != 68.0 {
                d3 &= ok;
            }
            println!("{th:>3} deg {keys:<9?} {}{}", fmt(&e), if t == 68.0 { "  (reported, not scored)" } else if ok { "" } else { "  <- D3 FAILS" });
        }
    }
    println!("\n## Reported, not scored: coherence effect outside the band (ordered)");
    for sched in ["golden", "cyc_out", "75"] {
        let rnd = est(|_| schedule(sched), Keys::Random).mean;
        let coh = est(|_| schedule(sched), Keys::Coherent).mean;
        let ar = est(|_| schedule(sched), Keys::Ar09).mean;
        println!("{sched:<8} coherent/random = {:.2}, ar09/random = {:.2}", coh / rnd, ar / rnd);
    }
    let verdict = if d1_all_invariant && d2_all_zero && d3 {
        "H-P SUPPORTED (per-step amplification)"
    } else if d1_any_collapse && d2_any_positive {
        "H-R SUPPORTED (harmonic resonance)"
    } else {
        "MIXED"
    };
    println!("\nD1 all invariant: {d1_all_invariant}; D1 any collapse: {d1_any_collapse}; \
              D2 all zero: {d2_all_zero}; D2 any positive: {d2_any_positive}; D3 holds: {d3}");
    println!("VERDICT: {verdict}");
}

// ---------- Amendment A2: homogeneous isotropic suppression ----------

const A2_SEEDS: std::ops::RangeInclusive<u64> = 101..=108;

/// Per-seed statistics over steps 2000..6000.
#[derive(Clone, Copy, Debug)]
struct RunStats {
    lambda: f64,
    min_ln: f64,
    max_ln: f64,
    median_ln: f64,
}

/// Same as `lambda`, plus `S <- (1 - rho) S` after every step. For rho = 0 the suppression is
/// skipped, so the arithmetic is identical to `lambda` (checked by `a2_rho_zero_reproduces_v1`).
fn run_suppressed(angles: &[f64], keys: Keys, seed: u64, rho: f64) -> RunStats {
    let mut r = Mix(seed);
    let mut s: Mat = [[0.0; D]; D];
    let mut log_scale = 0.0f64;
    let k0 = unit_vec(std::array::from_fn(|_| r.normal()));
    let mut k = k0;
    let mut window = Vec::with_capacity(4001);
    for (idx, &th) in angles.iter().enumerate() {
        let t = idx + 1;
        k = match keys {
            Keys::Random => unit_vec(std::array::from_fn(|_| r.normal())),
            Keys::Coherent => k0,
            Keys::Ar09 => {
                let xi: [f64; D] = std::array::from_fn(|_| r.normal());
                unit_vec(std::array::from_fn(|i| 0.9 * k[i] + 0.436 * xi[i]))
            }
        };
        let scale = (-log_scale).exp();
        let v: [f64; D] = std::array::from_fn(|_| r.normal() * 0.3 * scale);
        let b = 0.2 + 0.6 * r.unit();
        step(&mut s, th, &k, &v, b);
        if rho != 0.0 {
            for c in s.iter_mut() {
                for x in c.iter_mut() {
                    *x *= 1.0 - rho;
                }
            }
        }
        let f = fro(&s);
        if f > 1e100 || (f > 0.0 && f < 1e-100) {
            for c in s.iter_mut() {
                for x in c.iter_mut() {
                    *x /= f;
                }
            }
            log_scale += f.ln();
        }
        if t >= 2000 {
            window.push(log_scale + fro(&s).max(1e-300).ln());
        }
    }
    let lambda = (window[window.len() - 1] - window[0]) / 4000.0;
    let mut sorted = window.clone();
    sorted.sort_by(|a, b| a.total_cmp(b));
    RunStats {
        lambda,
        min_ln: sorted[0],
        max_ln: sorted[sorted.len() - 1],
        median_ln: sorted[sorted.len() / 2],
    }
}

fn est_of(xs: &[f64]) -> Est {
    let n = xs.len() as f64;
    let mean = xs.iter().sum::<f64>() / n;
    let var = xs.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / (n - 1.0);
    Est { mean, se: (var / n).sqrt() }
}

/// Lambda(theta) = E_K[0.5 ln(1 - 2K cos theta + K^2)], K ~ U[0.2, 0.8], midpoint quadrature.
fn mean_log_gain(th: f64) -> f64 {
    const N: usize = 10_000;
    (0..N)
        .map(|i| {
            let k = 0.2 + 0.6 * (i as f64 + 0.5) / N as f64;
            0.5 * (1.0 - 2.0 * k * th.cos() + k * k).ln()
        })
        .sum::<f64>()
        / N as f64
}

#[test]
fn a2_rho_zero_reproduces_v1_bitwise() {
    for (sched, keys) in [("golden", Keys::Random), ("cyc_out", Keys::Ar09)] {
        for seed in [1u64, 2] {
            let a = schedule(sched);
            assert_eq!(run_suppressed(&a, keys, seed, 0.0).lambda.to_bits(), lambda(&a, keys, seed, 1.0).to_bits());
        }
    }
}

#[test]
#[ignore = "report: run with --release -- --ignored --nocapture"]
fn twister_ab_a2_report() {
    let fmt = |e: &Est| format!("{:+.5} ± {:.5}{}", e.mean, e.se, if e.zero() { " (zero)" } else { "" });
    let stats = |sched: &str, keys: Keys, rho: f64| -> Vec<RunStats> {
        let a = schedule(sched);
        A2_SEEDS.map(|s| run_suppressed(&a, keys, s, rho)).collect()
    };
    let lam = |v: &[RunStats]| est_of(&v.iter().map(|r| r.lambda).collect::<Vec<_>>());

    println!("## P1 leak law: lambda_rho vs max(0, lambda0 + ln(1 - rho)), seeds 101-108");
    let mut p1 = true;
    let golden_inc = format!("{}", (2.0 * PI / (((1.0 + 5f64.sqrt()) / 2.0).powi(2))).to_degrees());
    for (name, sched, keys) in [("golden/random", "golden", Keys::Random),
                                ("golden-inc/random", golden_inc.as_str(), Keys::Random),
                                ("72deg/coherent", "72", Keys::Coherent),
                                ("cyc_out/ar09", "cyc_out", Keys::Ar09)] {
        let l0 = lam(&stats(sched, keys, 0.0));
        println!("{name:<18} lambda0 {}", fmt(&l0));
        for rho in [0.003, 0.007, 0.015, 0.03, 0.06] {
            let l = lam(&stats(sched, keys, rho));
            let raw = l0.mean + (1.0f64 - rho).ln();
            let pred = raw.max(0.0);
            let scored = raw.abs() > 0.002;
            let ok = if pred > 0.0 {
                (l.mean - pred).abs() <= (3.0 * l.se).max(0.10 * pred) + 2e-5
            } else {
                l.zero()
            };
            if scored {
                p1 &= ok;
            }
            println!("    rho {rho:<5} lambda {}  pred {pred:+.5}  {}", fmt(&l),
                     if !scored { "(near transition, not scored)" } else if ok { "pass" } else { "FAIL" });
        }
    }

    println!("\n## P2 bounded and alive (rho = 0.02): lambda zero and ln|S| within [-10, 10] for every seed");
    let mut p2 = true;
    let mut medians = Vec::new();
    for th in ["10", "25", "40", "55", "65"] {
        for keys in KEYS {
            let v = stats(th, keys, 0.02);
            let l = lam(&v);
            let lo = v.iter().map(|r| r.min_ln).fold(f64::MAX, f64::min);
            let hi = v.iter().map(|r| r.max_ln).fold(f64::MIN, f64::max);
            let ok = l.zero() && lo > -10.0 && hi < 10.0;
            p2 &= ok;
            if keys == Keys::Coherent {
                medians.push((th, v.iter().map(|r| r.median_ln).sum::<f64>() / v.len() as f64));
            }
            println!("{th:>3} deg {keys:<9?} lambda {}  ln|S| in [{lo:+.2}, {hi:+.2}]  {}", fmt(&l), if ok { "pass" } else { "FAIL" });
        }
    }

    println!("\n## P3 amplitude rises toward the edge (coherent, rho = 0.02): mean median ln|S|");
    let p3 = medians.windows(2).all(|w| w[1].1 > w[0].1);
    for (th, m) in &medians {
        println!("{th:>3} deg  m = {m:+.4}");
    }
    println!("strictly increasing: {p3}");

    println!("\n## P4 refined edge (no suppression, coherent key): lambda vs max(0, Lambda(theta))");
    let mut p4 = true;
    for th in ["71", "72", "73", "74", "77"] {
        let big_l = mean_log_gain(th.parse::<f64>().unwrap().to_radians());
        let coh = lam(&stats(th, Keys::Coherent, 0.0));
        let rnd = lam(&stats(th, Keys::Random, 0.0));
        let scored = big_l.abs() > 0.002;
        let ok = if big_l < -0.002 {
            coh.zero()
        } else {
            !coh.zero() && (coh.mean - big_l).abs() <= 0.25 * big_l + 3.0 * coh.se
        };
        if scored {
            p4 &= ok;
        }
        println!("{th:>3} deg  Lambda {big_l:+.5}  coherent {}  random {} (reported)  {}", fmt(&coh), fmt(&rnd),
                 if !scored { "(|Lambda| <= 0.002, not scored)" } else if ok { "pass" } else { "FAIL" });
    }

    println!("\nP1 {p1}; P2 {p2}; P3 {p3}; P4 {p4}");
    println!("A2 VERDICT (owner framing, conditional form): {}",
             if p1 && p2 && p3 { "SUPPORTED" } else { "NOT SUPPORTED as preregistered" });
    println!("P4 refined edge criterion: {}", if p4 { "SUPPORTED" } else { "NOT SUPPORTED" });
}
