//! Bounded twister: reference operator (`docs/RT_TWISTER_BOUNDED_DESIGN.md`, preregistered at
//! a2aa0fb before this file). f64, d = 16, formula-exact. Not a Metal kernel and not wired.
//!
//!     S' = (1 - rho) R(theta) [ S + b (v - R(theta)^T S k) k^T ]
//!
//! theta is a constant state-transport angle with Lambda(theta) < 0 (the A/B's net-growth
//! criterion). rho is a homogeneous isotropic leak. Each step is exactly invertible:
//! `I - K R^T` has determinant `1 - 2K cos theta + K^2 >= sin^2 theta` for every K.

/// State width of the reference operator.
pub const D: usize = 16;

/// Column-major state: `s[j]` is column j.
pub type State = [[f64; D]; D];

/// Why an inverse step was refused.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum InverseError {
    /// `rho` must be in [0, 1) for the leak to be invertible.
    LeakNotInvertible,
    /// `det(I - K R^T)` underflowed (only possible if sin theta is 0 and K = 1).
    Singular(f64),
}

/// The operator's two frozen parameters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoundedTwister {
    pub theta: f64,
    pub rho: f64,
}

fn rot(cs: (f64, f64), x: &[f64; D]) -> [f64; D] {
    let (s, c) = cs;
    let mut y = [0.0; D];
    for i in (0..D).step_by(2) {
        y[i] = c * x[i] - s * x[i + 1];
        y[i + 1] = s * x[i] + c * x[i + 1];
    }
    y
}

fn rot_t(cs: (f64, f64), x: &[f64; D]) -> [f64; D] {
    rot((-cs.0, cs.1), x)
}

fn mat_vec(s: &State, k: &[f64; D]) -> [f64; D] {
    let mut out = [0.0; D];
    for j in 0..D {
        for i in 0..D {
            out[i] += s[j][i] * k[j];
        }
    }
    out
}

fn norm2(k: &[f64; D]) -> f64 {
    k.iter().map(|x| x * x).sum()
}

/// Mean log gain along a fixed key, `E_K[0.5 ln(1 - 2K cos theta + K^2)]` for K ~ U[lo, hi].
/// Net growth happens only where this is positive (A/B Amendment A2, P4).
pub fn mean_log_gain(theta: f64, lo: f64, hi: f64) -> f64 {
    const N: usize = 10_000;
    (0..N)
        .map(|i| {
            let k = lo + (hi - lo) * (i as f64 + 0.5) / N as f64;
            0.5 * (1.0 - 2.0 * k * theta.cos() + k * k).ln()
        })
        .sum::<f64>()
        / N as f64
}

impl BoundedTwister {
    /// One forward step.
    pub fn forward(&self, s: &mut State, k: &[f64; D], v: &[f64; D], b: f64) {
        let cs = self.theta.sin_cos();
        let pred = rot_t(cs, &mat_vec(s, k));
        let e: [f64; D] = std::array::from_fn(|i| v[i] - pred[i]);
        let keep = 1.0 - self.rho;
        for j in 0..D {
            let mut col = s[j];
            for i in 0..D {
                col[i] += b * e[i] * k[j];
            }
            s[j] = rot(cs, &col).map(|x| x * keep);
        }
    }

    /// Exact inverse of `forward` with the same (k, v, b).
    pub fn inverse(&self, s: &mut State, k: &[f64; D], v: &[f64; D], b: f64) -> Result<(), InverseError> {
        if !(0.0..1.0).contains(&self.rho) {
            return Err(InverseError::LeakNotInvertible);
        }
        let cs = self.theta.sin_cos();
        let (sn, c) = cs;
        let keep = 1.0 - self.rho;
        // Y = R^T S' / (1 - rho) = S + b e k^T.
        let y: State = std::array::from_fn(|j| rot_t(cs, &s[j]).map(|x| x / keep));
        // (I - K R^T) z = Y k - K v, z = S k, solved per 2x2 block.
        let kk = b * norm2(k);
        let yk = mat_vec(&y, k);
        let rhs: [f64; D] = std::array::from_fn(|i| yk[i] - kk * v[i]);
        let det = 1.0 - 2.0 * kk * c + kk * kk;
        if det.abs() < f64::MIN_POSITIVE {
            return Err(InverseError::Singular(det));
        }
        let mut z = [0.0; D];
        for i in (0..D).step_by(2) {
            let (a, bb) = (1.0 - kk * c, kk * sn);
            // M = [[a, -bb], [bb, a]]; M^-1 = [[a, bb], [-bb, a]] / det.
            z[i] = (a * rhs[i] + bb * rhs[i + 1]) / det;
            z[i + 1] = (-bb * rhs[i] + a * rhs[i + 1]) / det;
        }
        let rz = rot_t(cs, &z);
        let e: [f64; D] = std::array::from_fn(|i| v[i] - rz[i]);
        for j in 0..D {
            for i in 0..D {
                s[j][i] = y[j][i] - b * e[i] * k[j];
            }
        }
        Ok(())
    }

    /// Smallest singular value of one step's linear part: `(1 - rho) * min(1, |e^{i theta} - K|)`.
    pub fn sigma_min(&self, kk: f64) -> f64 {
        (1.0 - self.rho) * (1.0 - 2.0 * kk * self.theta.cos() + kk * kk).sqrt().min(1.0)
    }
}

#[cfg(test)]
mod a1_tests;
#[cfg(test)]
mod tests;
