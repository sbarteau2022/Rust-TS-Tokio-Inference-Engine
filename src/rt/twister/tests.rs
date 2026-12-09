//! Gates B0-B5 of `docs/RT_TWISTER_BOUNDED_DESIGN.md`. B0 runs always; the B1-B5 report is
//! `#[ignore]`d: `cargo test --release twister_bounded_report -- --ignored --nocapture`.
//! The report prints the verdict from the frozen rules and asserts nothing about it.

use super::*;

const PI: f64 = std::f64::consts::PI;
const THETA: f64 = PI / 4.0;
const RHO: f64 = 0.02;
const ALPHA: f64 = 1.0 - RHO;
const SEEDS: std::ops::RangeInclusive<u64> = 201..=208;
const TW: BoundedTwister = BoundedTwister { theta: THETA, rho: RHO };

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
    fn unit_key(&mut self) -> [f64; D] {
        let x: [f64; D] = std::array::from_fn(|_| self.normal());
        let n = norm2(&x).sqrt();
        x.map(|v| v / n)
    }
    fn value(&mut self) -> [f64; D] {
        std::array::from_fn(|_| self.normal() * 0.3)
    }
    /// b with K = b|k|^2 ~ U[0.2, 0.99] for unit keys.
    fn b(&mut self) -> f64 {
        0.2 + 0.79 * self.unit()
    }
}

fn fro(s: &State) -> f64 {
    s.iter().flatten().map(|x| x * x).sum::<f64>().sqrt()
}

fn rel_err(a: &State, b: &State) -> f64 {
    let diff: f64 = (0..D).flat_map(|j| (0..D).map(move |i| (j, i))).map(|(j, i)| (a[j][i] - b[j][i]).powi(2)).sum();
    diff.sqrt() / fro(b)
}

fn gdn_forward(s: &mut State, k: &[f64; D], v: &[f64; D], b: f64) {
    let sk = mat_vec(s, k);
    for j in 0..D {
        for i in 0..D {
            s[j][i] = ALPHA * (s[j][i] - b * sk[i] * k[j]) + b * v[i] * k[j];
        }
    }
}

fn gdn_inverse(s: &mut State, k: &[f64; D], v: &[f64; D], b: f64) {
    // A = (S' - b v k^T)/alpha = S (I - b k k^T); S = A (I + b/(1 - K) k k^T).
    let kk = b * norm2(k);
    let a: State = std::array::from_fn(|j| std::array::from_fn(|i| (s[j][i] - b * v[i] * k[j]) / ALPHA));
    let ak = mat_vec(&a, k);
    let f = b / (1.0 - kk);
    for j in 0..D {
        for i in 0..D {
            s[j][i] = a[j][i] + f * ak[i] * k[j];
        }
    }
}

fn random_state(r: &mut Mix) -> State {
    std::array::from_fn(|_| std::array::from_fn(|_| r.normal()))
}

// ---------- B0 (always-on) ----------

#[test]
fn b0_one_step_inverse_is_exact() {
    let mut r = Mix(0xB0);
    let mut worst = 0.0f64;
    for _ in 0..2000 {
        let s0 = random_state(&mut r);
        let (k, v, b) = (r.unit_key(), r.value(), r.b());
        let mut s = s0;
        TW.forward(&mut s, &k, &v, b);
        TW.inverse(&mut s, &k, &v, b).unwrap();
        worst = worst.max(rel_err(&s, &s0));
    }
    assert!(worst <= 1e-11, "one-step round trip error {worst:e}");
}

#[test]
fn b0_inverse_refuses_a_non_invertible_leak() {
    let mut s = [[0.0; D]; D];
    let bad = BoundedTwister { theta: THETA, rho: 1.0 };
    assert_eq!(bad.inverse(&mut s, &[0.0; D], &[0.0; D], 0.5), Err(InverseError::LeakNotInvertible));
}

#[test]
fn b0_the_frozen_angle_has_negative_mean_log_gain() {
    assert!(mean_log_gain(THETA, 0.2, 0.99) < 0.0);
    // And the golden phase as a per-step rotation (137.5 deg) does not.
    assert!(mean_log_gain(2.0 * PI / ((1.0 + 5f64.sqrt()) / 2.0).powi(2), 0.2, 0.99) > 0.0);
}

// ---------- B1-B5 report ----------

#[derive(Clone, Copy, Debug)]
enum Keys {
    Random,
    Coherent,
    Ar09,
}

fn mean_se(xs: &[f64]) -> (f64, f64) {
    let n = xs.len() as f64;
    let m = xs.iter().sum::<f64>() / n;
    let var = xs.iter().map(|x| (x - m).powi(2)).sum::<f64>() / (n - 1.0);
    (m, (var / n).sqrt())
}

fn median(mut xs: Vec<f64>) -> f64 {
    xs.sort_by(|a, b| a.total_cmp(b));
    xs[xs.len() / 2]
}

fn quantile(mut xs: Vec<f64>, q: f64) -> f64 {
    xs.sort_by(|a, b| a.total_cmp(b));
    xs[((xs.len() - 1) as f64 * q).round() as usize]
}

#[test]
#[ignore = "report: run with --release -- --ignored --nocapture"]
fn twister_bounded_report() {
    // B1 bounded.
    println!("## B1 bounded (theta 45 deg, rho 0.02, K ~ U[0.2, 0.99], steps 2000-6000)");
    let mut b1 = true;
    for keys in [Keys::Random, Keys::Coherent, Keys::Ar09] {
        let mut lams = Vec::new();
        let (mut lo, mut hi) = (f64::MAX, f64::MIN);
        for seed in SEEDS {
            let mut r = Mix(seed);
            let mut s = [[0.0; D]; D];
            let k0 = r.unit_key();
            let mut k = k0;
            let (mut l2000, mut l6000) = (0.0, 0.0);
            for t in 1..=6000 {
                k = match keys {
                    Keys::Random => r.unit_key(),
                    Keys::Coherent => k0,
                    Keys::Ar09 => {
                        let xi: [f64; D] = std::array::from_fn(|_| r.normal());
                        let x: [f64; D] = std::array::from_fn(|i| 0.9 * k[i] + 0.436 * xi[i]);
                        let n = norm2(&x).sqrt();
                        x.map(|v| v / n)
                    }
                };
                let (v, b) = (r.value(), r.b());
                TW.forward(&mut s, &k, &v, b);
                let ln = fro(&s).max(1e-300).ln();
                if t >= 2000 {
                    lo = lo.min(ln);
                    hi = hi.max(ln);
                }
                if t == 2000 {
                    l2000 = ln;
                }
                if t == 6000 {
                    l6000 = ln;
                }
            }
            lams.push((l6000 - l2000) / 4000.0);
        }
        let (m, se) = mean_se(&lams);
        let ok = m.abs() <= 3.0 * se + 1e-5 && lo > -10.0 && hi < 10.0;
        b1 &= ok;
        println!("{keys:<9?} lambda {m:+.6} ± {se:.6}  ln|S| in [{lo:+.2}, {hi:+.2}]  {}", if ok { "pass" } else { "FAIL" });
    }

    // B2 bits lost per step.
    let mut r = Mix(0xB2);
    let ks: Vec<f64> = (0..100_000).map(|_| r.b()).collect();
    let tw_bits: Vec<f64> = ks.iter().map(|&kk| -TW.sigma_min(kk).log2()).collect();
    let gdn_bits: Vec<f64> = ks.iter().map(|&kk| -(ALPHA * (1.0 - kk)).log2()).collect();
    let (tm, tq) = (median(tw_bits.clone()), quantile(tw_bits, 0.99));
    let (gm, gq) = (median(gdn_bits.clone()), quantile(gdn_bits, 0.99));
    let b2 = tm < gm && tq < gq;
    println!("\n## B2 bits lost per step: twister median {tm:.4}, p99 {tq:.4}; GDN median {gm:.4}, p99 {gq:.4}  {}", if b2 { "pass" } else { "FAIL" });

    // B3 64-step round trip.
    let (mut tw_err, mut gdn_err) = (Vec::new(), Vec::new());
    for seed in SEEDS {
        let mut r = Mix(seed ^ 0xB3);
        let s0 = random_state(&mut r);
        let steps: Vec<([f64; D], [f64; D], f64)> = (0..64).map(|_| (r.unit_key(), r.value(), r.b())).collect();
        let (mut st, mut sg) = (s0, s0);
        for (k, v, b) in &steps {
            TW.forward(&mut st, k, v, *b);
            gdn_forward(&mut sg, k, v, *b);
        }
        for (k, v, b) in steps.iter().rev() {
            TW.inverse(&mut st, k, v, *b).unwrap();
            gdn_inverse(&mut sg, k, v, *b);
        }
        tw_err.push(rel_err(&st, &s0));
        gdn_err.push(rel_err(&sg, &s0));
    }
    let (te, ge) = (median(tw_err.clone()), median(gdn_err.clone()));
    let b3 = ge >= 10.0 * te;
    println!("\n## B3 64-step round trip: median rel. error twister {te:.3e}, GDN {ge:.3e} (ratio {:.1}x)  {}", ge / te, if b3 { "pass" } else { "FAIL" });

    // B4 content retention.
    let (mut tw_cos, mut gdn_cos) = (Vec::new(), Vec::new());
    let mut by_age = [[0.0f64; 2]; 8];
    for seed in SEEDS {
        let mut r = Mix(seed ^ 0xB4);
        for _ in 0..64 {
            let (mut st, mut sg) = ([[0.0; D]; D], [[0.0; D]; D]);
            for _ in 0..200 {
                let (k, v, b) = (r.unit_key(), r.value(), r.b());
                TW.forward(&mut st, &k, &v, b);
                gdn_forward(&mut sg, &k, &v, b);
            }
            let writes: Vec<([f64; D], [f64; D], f64)> = (0..8).map(|_| (r.unit_key(), r.value(), r.b())).collect();
            for (k, v, b) in &writes {
                TW.forward(&mut st, k, v, *b);
                gdn_forward(&mut sg, k, v, *b);
            }
            let cs = TW.theta.sin_cos();
            for (j, (k, v, _)) in writes.iter().enumerate() {
                let age = 8 - j; // steps applied since (and including) the write
                let mut vt = mat_vec(&st, k);
                for _ in 0..age {
                    vt = rot_t(cs, &vt);
                }
                let vg = mat_vec(&sg, k);
                let cos = |a: &[f64; D]| (0..D).map(|i| a[i] * v[i]).sum::<f64>() / (norm2(a).sqrt() * norm2(v).sqrt());
                let (ct, cg) = (cos(&vt), cos(&vg));
                tw_cos.push(ct);
                gdn_cos.push(cg);
                by_age[age - 1][0] += ct;
                by_age[age - 1][1] += cg;
            }
        }
    }
    let n_age = (SEEDS.count() * 64) as f64;
    let (tc, gc) = (mean_se(&tw_cos).0, mean_se(&gdn_cos).0);
    let b4 = tc >= 0.9 * gc;
    println!("\n## B4 retention: mean cosine twister {tc:.4}, GDN {gc:.4} (twister/GDN {:.3})  {}", tc / gc, if b4 { "pass" } else { "FAIL" });
    for (a, row) in by_age.iter().enumerate() {
        println!("   age {}: twister {:.4}  GDN {:.4}", a + 1, row[0] / n_age, row[1] / n_age);
    }

    // B5 cost (reported only).
    let mut r = Mix(0xB5);
    let inputs: Vec<([f64; D], [f64; D], f64)> = (0..20_000).map(|_| (r.unit_key(), r.value(), r.b())).collect();
    let mut s = [[0.0; D]; D];
    let t0 = std::time::Instant::now();
    for (k, v, b) in &inputs {
        TW.forward(&mut s, k, v, *b);
    }
    let tw_ns = t0.elapsed().as_nanos() as f64 / inputs.len() as f64;
    let mut g = [[0.0; D]; D];
    let t1 = std::time::Instant::now();
    for (k, v, b) in &inputs {
        gdn_forward(&mut g, k, v, *b);
    }
    let gdn_ns = t1.elapsed().as_nanos() as f64 / inputs.len() as f64;
    println!("\n## B5 cost (CPU f64 reference, reported, not scored): twister {tw_ns:.0} ns/step, GDN {gdn_ns:.0} ns/step, ratio {:.2} (sinks {:.3e} {:.3e})",
             tw_ns / gdn_ns, fro(&s), fro(&g));

    let verdict = b1 && b2 && b3 && b4;
    println!("\nB1 {b1}; B2 {b2}; B3 {b3}; B4 {b4}");
    println!("VERDICT: {}", if verdict { "COMPONENT-TESTED as a reference operator (B0-B4 pass)" } else { "NOT PASSED as preregistered" });
}
