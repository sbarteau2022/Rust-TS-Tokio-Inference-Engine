//! Amendment A1 of `docs/RT_TWISTER_BOUNDED_DESIGN.md` (preregistered at b393e3f before this
//! file): fair retest after the adversarial audit. The A1-B contraction check runs always; the
//! report is `#[ignore]`d: `cargo test --release twister_a1_report -- --ignored --nocapture`.
//! The report prints the verdict from the frozen rules and asserts nothing about which way it goes.

use super::*;

const PI: f64 = std::f64::consts::PI;
const RHO: f64 = 0.02;
const ALPHA: f64 = 1.0 - RHO;
const SEEDS: std::ops::RangeInclusive<u64> = 301..=316;
const TRIALS: usize = 64;
const THETAS_DEG: [f64; 3] = [20.0, 30.0, 45.0];
const WARMUPS: [usize; 3] = [16, 64, 200];
const RANGES: [(&str, f64, f64); 2] = [("R_lo", 0.05, 0.5), ("R_hi", 0.2, 0.99)];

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
}

type Step = ([f64; D], [f64; D], f64);

fn gdn_forward(s: &mut State, k: &[f64; D], v: &[f64; D], b: f64) {
    let sk = mat_vec(s, k);
    for j in 0..D {
        for i in 0..D {
            s[j][i] = ALPHA * (s[j][i] - b * sk[i] * k[j]) + b * v[i] * k[j];
        }
    }
}

fn gdn_inverse(s: &mut State, k: &[f64; D], v: &[f64; D], b: f64) {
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

fn fro(s: &State) -> f64 {
    s.iter().flatten().map(|x| x * x).sum::<f64>().sqrt()
}

fn cosine(a: &[f64; D], b: &[f64; D]) -> f64 {
    (0..D).map(|i| a[i] * b[i]).sum::<f64>() / (norm2(a).sqrt() * norm2(b).sqrt())
}

fn twister_readout(tw: &BoundedTwister, s: &State, k: &[f64; D], age: usize) -> [f64; D] {
    let cs = tw.theta.sin_cos();
    let mut r = mat_vec(s, k);
    for _ in 0..age {
        r = rot_t(cs, &r);
    }
    r
}

fn draw_steps(r: &mut Mix, n: usize, lo: f64, hi: f64) -> Vec<Step> {
    (0..n).map(|_| (r.unit_key(), r.value(), lo + (hi - lo) * r.unit())).collect()
}

/// One retention trial: mean cosine over ages 1..8 for (twister, GDN), same inputs for both.
fn trial(tw: &BoundedTwister, r: &mut Mix, warm: usize, lo: f64, hi: f64) -> (f64, f64) {
    let (mut st, mut sg): (State, State) = ([[0.0; D]; D], [[0.0; D]; D]);
    for (k, v, b) in draw_steps(r, warm, lo, hi) {
        tw.forward(&mut st, &k, &v, b);
        gdn_forward(&mut sg, &k, &v, b);
    }
    let writes = draw_steps(r, 8, lo, hi);
    for (k, v, b) in &writes {
        tw.forward(&mut st, k, v, *b);
        gdn_forward(&mut sg, k, v, *b);
    }
    let (mut ct, mut cg) = (0.0, 0.0);
    for (j, (k, v, _)) in writes.iter().enumerate() {
        let age = 8 - j;
        ct += cosine(&twister_readout(tw, &st, k, age), v);
        cg += cosine(&mat_vec(&sg, k), v);
    }
    (ct / 8.0, cg / 8.0)
}

struct Cell {
    ratio: f64,
    lower: f64,
    tw: f64,
    gdn: f64,
}

fn cell(theta_deg: f64, warm: usize, lo: f64, hi: f64) -> Cell {
    let tw = BoundedTwister { theta: theta_deg.to_radians(), rho: RHO };
    // Per-seed sums of trial means, (twister, GDN).
    let per_seed: Vec<(f64, f64)> = SEEDS
        .map(|seed| {
            let mut r = Mix(seed);
            (0..TRIALS).fold((0.0, 0.0), |acc, _| {
                let (a, b) = trial(&tw, &mut r, warm, lo, hi);
                (acc.0 + a, acc.1 + b)
            })
        })
        .collect();
    let (st, sg) = per_seed.iter().fold((0.0, 0.0), |a, x| (a.0 + x.0, a.1 + x.1));
    let n = per_seed.len();
    let mut boot = Mix(0xA1B0);
    let mut ratios: Vec<f64> = (0..10_000)
        .map(|_| {
            let (mut a, mut b) = (0.0, 0.0);
            for _ in 0..n {
                let p = per_seed[(boot.next() % n as u64) as usize];
                a += p.0;
                b += p.1;
            }
            a / b
        })
        .collect();
    ratios.sort_by(|a, b| a.total_cmp(b));
    let trials = (n * TRIALS) as f64;
    Cell { ratio: st / sg, lower: ratios[249], tw: st / trials, gdn: sg / trials }
}

fn quantile(mut xs: Vec<f64>, q: f64) -> f64 {
    xs.sort_by(|a, b| a.total_cmp(b));
    xs[((xs.len() - 1) as f64 * q).round() as usize]
}

/// Linear part of one step (v = 0) applied to a basis matrix, as a dense 256x256 operator.
fn step_matrix(tw: &BoundedTwister, k: &[f64; D], b: f64) -> Vec<Vec<f64>> {
    let n = D * D;
    let mut m = vec![vec![0.0; n]; n];
    for col in 0..n {
        let mut s: State = [[0.0; D]; D];
        s[col / D][col % D] = 1.0;
        tw.forward(&mut s, k, &[0.0; D], b);
        for row in 0..n {
            m[row][col] = s[row / D][row % D];
        }
    }
    m
}

/// Largest singular value by power iteration on M^T M.
fn sigma_max(m: &[Vec<f64>]) -> f64 {
    let n = m.len();
    let mut x = vec![1.0 / (n as f64).sqrt(); n];
    let mut sigma = 0.0;
    for _ in 0..500 {
        let y: Vec<f64> = (0..n).map(|r| (0..n).map(|c| m[r][c] * x[c]).sum()).collect();
        let z: Vec<f64> = (0..n).map(|c| (0..n).map(|r| m[r][c] * y[r]).sum()).collect();
        let nz = z.iter().map(|v| v * v).sum::<f64>().sqrt();
        sigma = nz.sqrt();
        x = z.iter().map(|v| v / nz).collect();
    }
    sigma
}

#[test]
fn a1_b_every_tested_step_is_a_contraction_with_norm_one_minus_rho() {
    let mut r = Mix(0xA1B);
    for th in THETAS_DEG {
        let tw = BoundedTwister { theta: th.to_radians(), rho: RHO };
        for kk in [0.05, 0.3, 0.6, 0.9, 0.99] {
            let k = r.unit_key();
            let formula = (1.0 - RHO) * (1.0 - 2.0 * kk * tw.theta.cos() + kk * kk).sqrt().max(1.0);
            let numeric = sigma_max(&step_matrix(&tw, &k, kk));
            assert!((formula - (1.0 - RHO)).abs() < 1e-15, "theta {th}, K {kk}: formula {formula}");
            assert!((numeric - formula).abs() < 1e-9, "theta {th}, K {kk}: numeric {numeric} vs {formula}");
        }
    }
}

#[test]
#[ignore = "report: run with --release -- --ignored --nocapture"]
#[allow(clippy::needless_range_loop)] // `arm` selects the operator as well as indexing `acc`
fn twister_a1_report() {
    println!("## A1-RET retention ratio twister/GDN; lower bound = 2.5th pct of seed-cluster bootstrap (16 seeds x 64 trials)");
    let mut passes_all: Vec<(f64, bool)> = Vec::new();
    for th in THETAS_DEG {
        let mut all = true;
        for (rname, lo, hi) in RANGES {
            for w in WARMUPS {
                let c = cell(th, w, lo, hi);
                let ok = c.lower >= 0.9;
                all &= ok;
                println!("theta {th:>4} {rname} W {w:>3}: twister {:.4} GDN {:.4} ratio {:.4} lower {:.4}  {}",
                         c.tw, c.gdn, c.ratio, c.lower, if ok { "pass" } else { "FAIL" });
            }
        }
        passes_all.push((th, all));
    }
    let theta_star = passes_all.iter().filter(|(_, ok)| *ok).map(|(t, _)| *t).fold(None, |m: Option<f64>, t| Some(m.map_or(t, |m| m.max(t))));
    println!("theta* = {}", theta_star.map_or("none".to_string(), |t| format!("{t} deg (margin sin = {:.3})", t.to_radians().sin())));

    let mut inv_pass = false;
    if let Some(th) = theta_star {
        let tw = BoundedTwister { theta: th.to_radians(), rho: RHO };
        println!("\n## A1-INV 64-step round trip at theta* = {th} deg");
        for (rname, lo, hi) in RANGES {
            let (mut et, mut eg) = (Vec::new(), Vec::new());
            for seed in SEEDS {
                let mut r = Mix(seed ^ 0xA11);
                let s0: State = std::array::from_fn(|_| std::array::from_fn(|_| r.normal()));
                let steps = draw_steps(&mut r, 64, lo, hi);
                let (mut st, mut sg) = (s0, s0);
                for (k, v, b) in &steps {
                    tw.forward(&mut st, k, v, *b);
                    gdn_forward(&mut sg, k, v, *b);
                }
                for (k, v, b) in steps.iter().rev() {
                    tw.inverse(&mut st, k, v, *b).unwrap();
                    gdn_inverse(&mut sg, k, v, *b);
                }
                let rel = |s: &State| {
                    let d: f64 = (0..D).flat_map(|j| (0..D).map(move |i| (j, i))).map(|(j, i)| (s[j][i] - s0[j][i]).powi(2)).sum();
                    d.sqrt() / fro(&s0)
                };
                et.push(rel(&st));
                eg.push(rel(&sg));
            }
            let (mt, mg) = (quantile(et, 0.5), quantile(eg, 0.5));
            let scored = rname == "R_lo";
            let ok = mt <= 10.0 * mg;
            if scored {
                inv_pass = ok;
            }
            println!("{rname}: twister median {mt:.3e}  GDN median {mg:.3e}  twister/GDN {:.2}  {}", mt / mg,
                     if !scored { "(reported)" } else if ok { "pass" } else { "FAIL" });
        }
    }

    println!("\n## Reported: bits lost per step (median, p99) and worst case over K in [0, 1)");
    let mut r = Mix(0xB175);
    for th in THETAS_DEG {
        let tw = BoundedTwister { theta: th.to_radians(), rho: RHO };
        for (rname, lo, hi) in RANGES {
            let ks: Vec<f64> = (0..100_000).map(|_| lo + (hi - lo) * r.unit()).collect();
            let tb: Vec<f64> = ks.iter().map(|&k| -tw.sigma_min(k).log2()).collect();
            let gb: Vec<f64> = ks.iter().map(|&k| -(ALPHA * (1.0 - k)).log2()).collect();
            println!("theta {th:>4} {rname}: twister {:.3} / {:.3}  GDN {:.3} / {:.3}", quantile(tb.clone(), 0.5), quantile(tb, 0.99), quantile(gb.clone(), 0.5), quantile(gb, 0.99));
        }
        println!("theta {th:>4} worst case: twister {:.3} bits (bounded); GDN unbounded as K -> 1", -((1.0 - RHO) * th.to_radians().sin()).log2());
    }

    println!("\n## Reported: readout decomposition at W = 200, R_hi (shares of total readout, normalised by |r_total|)");
    for th in THETAS_DEG {
        let tw = BoundedTwister { theta: th.to_radians(), rho: RHO };
        // [own, old along target key, old rest, other writes] x (parallel, off-v power), per arm.
        let mut acc = [[[0.0f64; 2]; 4]; 2];
        let mut count = 0.0;
        for seed in SEEDS {
            let mut r = Mix(seed ^ 0xDEC0);
            for _ in 0..8 {
                let warm = draw_steps(&mut r, 200, 0.2, 0.99);
                let writes = draw_steps(&mut r, 8, 0.2, 0.99);
                let (mut st, mut sg): (State, State) = ([[0.0; D]; D], [[0.0; D]; D]);
                for (k, v, b) in &warm {
                    tw.forward(&mut st, k, v, *b);
                    gdn_forward(&mut sg, k, v, *b);
                }
                for (j, (kj, vj, _)) in writes.iter().enumerate() {
                    let age = 8 - j;
                    for arm in 0..2 {
                        let s_old = if arm == 0 { st } else { sg };
                        // Split the old state into its part along k_j (S k k^T) and the rest.
                        let skj = mat_vec(&s_old, kj);
                        let along: State = std::array::from_fn(|c| std::array::from_fn(|i| skj[i] * kj[c]));
                        let rest: State = std::array::from_fn(|c| std::array::from_fn(|i| s_old[c][i] - along[c][i]));
                        let run = |init: State, keep: &dyn Fn(usize) -> bool| -> [f64; D] {
                            let mut s = init;
                            for (m, (k, v, b)) in writes.iter().enumerate() {
                                let vv = if keep(m) { *v } else { [0.0; D] };
                                if arm == 0 { tw.forward(&mut s, k, &vv, *b) } else { gdn_forward(&mut s, k, &vv, *b) }
                            }
                            if arm == 0 { twister_readout(&tw, &s, kj, age) } else { mat_vec(&s, kj) }
                        };
                        let zero: State = [[0.0; D]; D];
                        let comps = [
                            run(zero, &|m| m == j),
                            run(along, &|_| false),
                            run(rest, &|_| false),
                            run(zero, &|m| m != j),
                        ];
                        let total = run(s_old, &|_| true);
                        let sum: [f64; D] = std::array::from_fn(|i| comps.iter().map(|c| c[i]).sum());
                        let err = (0..D).map(|i| (sum[i] - total[i]).powi(2)).sum::<f64>().sqrt() / norm2(&total).sqrt();
                        assert!(err < 1e-9, "decomposition does not sum to the readout: {err:e}");
                        let tn = norm2(&total).sqrt();
                        let vhat: [f64; D] = { let n = norm2(vj).sqrt(); vj.map(|x| x / n) };
                        for (ci, c) in comps.iter().enumerate() {
                            let par = (0..D).map(|i| c[i] * vhat[i]).sum::<f64>();
                            let off: f64 = (0..D).map(|i| (c[i] - par * vhat[i]).powi(2)).sum();
                            acc[arm][ci][0] += par / tn;
                            acc[arm][ci][1] += off / (tn * tn);
                        }
                    }
                    count += 1.0;
                }
                // Advance both states through the writes so later targets see the real state.
                for (k, v, b) in &writes {
                    tw.forward(&mut st, k, v, *b);
                    gdn_forward(&mut sg, k, v, *b);
                }
                let _ = (&st, &sg);
            }
        }
        let names = ["own", "old along key", "old rest", "other writes"];
        print!("theta {th:>4}:");
        for (arm, label) in [(0, "twister"), (1, "GDN")] {
            print!("  {label} [");
            for (ci, name) in names.iter().enumerate() {
                print!(" {name} {:+.3}/{:.3}", acc[arm][ci][0] / count, acc[arm][ci][1] / count);
            }
            print!(" ]");
        }
        println!();
    }

    let verdict = theta_star.is_some() && inv_pass;
    println!("\nVERDICT (A1): {}", if verdict { "PASS: the bounded twister keeps retention within 10% of GDN (CI lower bound) across load and strength at theta*, and is not worse at round trip" } else { "NOT PASSED as preregistered" });
}
