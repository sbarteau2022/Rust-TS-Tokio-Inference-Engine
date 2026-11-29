//! Non-Euclidean GeoResolver primitives (`Riemann GeoResolver`, arXiv:2608.10416):
//!
//! 1. **HCC (M5)**: Hyperbolic Curvature Compression via polar decomposition
//!    `k = r * u` (`r in [0, 1)`, `u in S^{d-1}`), quantizing direction to `b`
//!    bits and radius to `b_r` bits with provable error bound
//!    `||k - k_hat||_2^2 <= 4 * (2^-b + 2^-b_r)`.
//! 2. **SIDA (M7-M8) & GSR (M10)**: Spherical Inverse-Distance Attention and
//!    Geodesic Sparse Routing over unit-sphere prototypes for bounded auxiliary
//!    memory/prototype retrieval (never mixed into exact causal attention).

use std::cmp::Ordering;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GeoError {
    EmptyInput,
    DimensionMismatch,
    InvalidBitWidth,
    OutsidePoincareBall,
    InvalidEpsilon,
    EmptyPrototypes,
}

/// Hyperbolic Curvature Compressed (HCC) key in polar form `k = r * u`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HccKey {
    pub dim: usize,
    pub b_dir: u8,
    pub b_rad: u8,
    pub radius_q: u16,
    pub dir_q: Vec<u16>,
}

/// Theoretical squared-error upper bound `4 * (2^-b + 2^-b_r)` (Theorem 6.1).
pub fn hcc_error_bound(b_dir: u8, b_rad: u8) -> f64 {
    4.0 * (2.0_f64.powi(-(b_dir as i32)) + 2.0_f64.powi(-(b_rad as i32)))
}

/// Theoretical key compression ratio `32 * d_h / ((d_h - 1) * b + b_r)` (Theorem 6.2).
pub fn hcc_compression_ratio(d_h: usize, b_dir: u8, b_rad: u8) -> f64 {
    if d_h == 0 {
        return 0.0;
    }
    let denom = ((d_h.saturating_sub(1)) as f64) * (b_dir as f64) + (b_rad as f64);
    if denom <= 0.0 {
        0.0
    } else {
        (32.0 * (d_h as f64)) / denom
    }
}

/// Quantize a Poincaré-ball vector `k` (`||k||_2 < 1`) into `HccKey`.
pub fn hcc_quantize(k: &[f32], b_dir: u8, b_rad: u8) -> Result<HccKey, GeoError> {
    if k.is_empty() {
        return Err(GeoError::EmptyInput);
    }
    if !(1..=16).contains(&b_dir) || !(1..=16).contains(&b_rad) {
        return Err(GeoError::InvalidBitWidth);
    }
    let norm_sq: f64 = k.iter().map(|&x| (x as f64) * (x as f64)).sum();
    let r = norm_sq.sqrt();
    if !r.is_finite() || r >= 1.0 {
        return Err(GeoError::OutsidePoincareBall);
    }

    let rad_levels = (1u32 << b_rad) as f64;
    let rad_max = (1u32 << b_rad) - 1;
    let radius_q = (r * rad_levels).round().clamp(0.0, rad_max as f64) as u16;

    let dir_max = ((1u32 << b_dir) - 1) as f64;
    let mut dir_q = Vec::with_capacity(k.len());
    for (i, &val) in k.iter().enumerate() {
        let u = if r > 0.0 {
            (val as f64) / r
        } else if i == 0 {
            1.0
        } else {
            0.0
        };
        let q = (((u.clamp(-1.0, 1.0) + 1.0) * 0.5) * dir_max)
            .round()
            .clamp(0.0, dir_max) as u16;
        dir_q.push(q);
    }

    Ok(HccKey {
        dim: k.len(),
        b_dir,
        b_rad,
        radius_q,
        dir_q,
    })
}

/// Reconstruct `k_tilde = r_hat * u_hat` from `HccKey`.
pub fn hcc_dequantize(key: &HccKey) -> Vec<f32> {
    let rad_levels = (1u32 << key.b_rad) as f64;
    let r_hat = (key.radius_q as f64) / rad_levels;
    let dir_max = ((1u32 << key.b_dir) - 1) as f64;
    key.dir_q
        .iter()
        .map(|&q| {
            let u_hat = if dir_max > 0.0 {
                ((q as f64) / dir_max) * 2.0 - 1.0
            } else {
                0.0
            };
            (r_hat * u_hat) as f32
        })
        .collect()
}

/// Norm normalization onto `S^{d-1}` (`phi_A(c) = c / ||c||`).
pub fn map_norm_sphere(c: &[f32]) -> Result<Vec<f32>, GeoError> {
    if c.is_empty() {
        return Err(GeoError::EmptyInput);
    }
    let norm = c.iter().map(|&x| (x as f64) * (x as f64)).sum::<f64>().sqrt();
    if norm == 0.0 || !norm.is_finite() {
        return Err(GeoError::EmptyInput);
    }
    Ok(c.iter().map(|&x| ((x as f64) / norm) as f32).collect())
}

/// Inverse stereographic projection from `R^d` onto `S^d` (`phi_B(c)` in §8.2).
pub fn map_stereographic_sphere(c: &[f32]) -> Result<Vec<f32>, GeoError> {
    if c.is_empty() {
        return Err(GeoError::EmptyInput);
    }
    let norm_sq: f64 = c.iter().map(|&x| (x as f64) * (x as f64)).sum();
    let denom = 1.0 + norm_sq;
    let mut out = Vec::with_capacity(c.len() + 1);
    for &x in c {
        out.push(((2.0 * (x as f64)) / denom) as f32);
    }
    out.push(((1.0 - norm_sq) / denom) as f32);
    Ok(out)
}

/// Great-circle distance `d_S(x, y) = arccos(clamp(<x, y>, -1, 1))` on `S^{d-1}`.
pub fn spherical_distance(x: &[f32], y: &[f32]) -> Result<f32, GeoError> {
    if x.len() != y.len() {
        return Err(GeoError::DimensionMismatch);
    }
    if x.is_empty() {
        return Err(GeoError::EmptyInput);
    }
    let dot: f64 = x
        .iter()
        .zip(y.iter())
        .map(|(&a, &b)| (a as f64) * (b as f64))
        .sum();
    Ok(dot.clamp(-1.0, 1.0).acos() as f32)
}

/// Result of Geodesic Sparse Routing (GSR, §10.1).
#[derive(Clone, Debug, PartialEq)]
pub struct GsrOutput {
    pub selected_indices: Vec<usize>,
    pub selected_weights: Vec<f32>,
    pub output: Vec<f32>,
    pub tail_weight_sum: f32,
}

/// Spherical Inverse-Distance Attention + Top-K Geodesic Sparse Routing (`GSR`).
pub fn gsr_route(
    query_unit: &[f32],
    prototypes: &[&[f32]],
    values: &[&[f32]],
    top_k: usize,
    eps: f32,
) -> Result<GsrOutput, GeoError> {
    if query_unit.is_empty() {
        return Err(GeoError::EmptyInput);
    }
    if prototypes.is_empty() || prototypes.len() != values.len() {
        return Err(GeoError::EmptyPrototypes);
    }
    if !(eps.is_finite() && eps > 0.0) {
        return Err(GeoError::InvalidEpsilon);
    }
    let v_dim = values[0].len();
    if v_dim == 0 {
        return Err(GeoError::EmptyInput);
    }

    let mut raw_scores = Vec::with_capacity(prototypes.len());
    let mut z = 0.0_f64;
    for (&proto, &val) in prototypes.iter().zip(values.iter()) {
        if val.len() != v_dim {
            return Err(GeoError::DimensionMismatch);
        }
        let d = spherical_distance(query_unit, proto)? as f64;
        let s = 1.0 / (d * d + (eps as f64));
        z += s;
        raw_scores.push(s);
    }

    let mut weights: Vec<(usize, f64)> = raw_scores
        .into_iter()
        .enumerate()
        .map(|(idx, s)| (idx, s / z))
        .collect();

    weights.sort_by(|a, b| {
        b.1.partial_cmp(&a.1)
            .unwrap_or(Ordering::Equal)
            .then_with(|| a.0.cmp(&b.0))
    });

    let k = top_k.min(weights.len());
    let mut selected_indices = Vec::with_capacity(k);
    let mut selected_weights = Vec::with_capacity(k);
    let mut out = vec![0.0_f64; v_dim];
    for &(idx, w) in weights.iter().take(k) {
        selected_indices.push(idx);
        selected_weights.push(w as f32);
        for (o, &v) in out.iter_mut().zip(values[idx].iter()) {
            *o += w * (v as f64);
        }
    }
    let tail_weight_sum: f64 = weights.iter().skip(k).map(|&(_, w)| w).sum();

    Ok(GsrOutput {
        selected_indices,
        selected_weights,
        output: out.into_iter().map(|x| x as f32).collect(),
        tail_weight_sum: tail_weight_sum as f32,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hcc_satisfies_theorem_6_1_error_bound_and_7_88x_compression() {
        let ratio = hcc_compression_ratio(32, 4, 6);
        assert!((ratio - (1024.0 / 130.0)).abs() < 1e-6);

        let k: Vec<f32> = (0..32).map(|i| (i as f32 + 1.0) * 0.005).collect();
        let q = hcc_quantize(&k, 4, 6).unwrap();
        let recon = hcc_dequantize(&q);
        let sq_err: f64 = k
            .iter()
            .zip(recon.iter())
            .map(|(&a, &b)| {
                let d = (a - b) as f64;
                d * d
            })
            .sum();
        let bound = hcc_error_bound(4, 6);
        assert!(sq_err <= bound, "sq_err={sq_err} > bound={bound}");
        assert_eq!(
            hcc_quantize(&[1.0, 0.0], 4, 6),
            Err(GeoError::OutsidePoincareBall)
        );
    }

    #[test]
    fn stereographic_projection_lands_on_unit_sphere() {
        let s = map_stereographic_sphere(&[0.5, -1.25, 0.75]).unwrap();
        assert_eq!(s.len(), 4);
        let norm_sq: f64 = s.iter().map(|&x| (x as f64) * (x as f64)).sum();
        assert!((norm_sq - 1.0).abs() < 1e-5, "norm_sq={norm_sq}");
    }

    #[test]
    fn gsr_exact_retrieval_and_theorem_10_1_quality_bound() {
        let q = map_norm_sphere(&[1.0, 0.0, 0.0]).unwrap();
        let p0 = map_norm_sphere(&[1.0, 0.0, 0.0]).unwrap();
        let p1 = map_norm_sphere(&[0.0, 1.0, 0.0]).unwrap();
        let p2 = map_norm_sphere(&[0.0, 0.0, 1.0]).unwrap();
        let protos = [p0.as_slice(), p1.as_slice(), p2.as_slice()];
        let v0 = [10.0_f32, 0.0];
        let v1 = [0.0_f32, 5.0];
        let v2 = [-3.0_f32, 2.0];
        let vals = [v0.as_slice(), v1.as_slice(), v2.as_slice()];

        let res_top1 = gsr_route(&q, &protos, &vals, 1, 1e-4).unwrap();
        let res_full = gsr_route(&q, &protos, &vals, 3, 1e-4).unwrap();
        assert_eq!(res_top1.selected_indices, vec![0]);
        assert!(res_top1.selected_weights[0] > 0.999);

        let err: f64 = res_top1
            .output
            .iter()
            .zip(res_full.output.iter())
            .map(|(&a, &b)| {
                let d = (a - b) as f64;
                d * d
            })
            .sum::<f64>()
            .sqrt();
        let v_frob: f64 = vals
            .iter()
            .flat_map(|v| v.iter())
            .map(|&x| (x as f64) * (x as f64))
            .sum::<f64>()
            .sqrt();
        let w_top: f64 = res_top1.selected_weights.iter().map(|&x| x as f64).sum();
        let w_tail = res_top1.tail_weight_sum as f64;
        let max_v = 10.0_f64;
        let bound = 2.0 * v_frob * (w_tail / w_top) * max_v;
        assert!(err <= bound + 1e-6, "err={err} > bound={bound}");
    }
}
