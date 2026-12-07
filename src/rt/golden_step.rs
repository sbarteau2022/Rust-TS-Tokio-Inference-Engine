//! Golden-rotation step for fixed-point phase addresses.
//!
//! Closes the aliasing hole recorded in `claude/twister-kernel-status.md` §8.
//!
//! The twister's rotation schedule is `theta_t = 2*pi*frac(t*phi)`. In a
//! fixed-point phase register of `B` bits (one full turn == `2^B`), the
//! per-step increment is the integer `D = round(phi^-1 * 2^B)`. The rotation
//! number is then **rational**, so the orbit is eventually periodic with
//! period `2^B / gcd(D, 2^B)`.
//!
//! `gcd(D, 2^B)` is a power of two, so it is 1 exactly when `D` is odd. And
//! `gcd(D, 2^B) == 1` makes `t -> t*D mod 2^B` a bijection on `Z_{2^B}`:
//! every address in a full period is distinct, so **no two distinct steps
//! below `2^B` can alias**. If `D` is even with `2^k || D`, the period
//! collapses to `2^(B-k)` and steps `t` and `t + 2^(B-k)` collide *exactly* —
//! silently aliasing distant atoms to the same H3xT2 address.
//!
//! Nothing in the SurrealDB schema enforces address uniqueness
//! (`atom_address_revision_unique` is keyed by **atom**, not by address;
//! `atom_address_active` and `transformer_kv_page_address` are non-unique), so
//! an address-keyed lookup would return the wrong neighbour with no error.
//!
//! MEASURED (this module's tests, and `d_analysis.py`): at the two plausible
//! widths the natural rounding is **already odd** —
//!   B = 31 -> D = 1_327_217_885 (odd)
//!   B = 32 -> D = 2_654_435_769 (odd, Knuth's multiplicative-hash constant)
//! so the hole is **latent, not currently open**. The guard is kept because it
//! is free, and because the parity is a property of one particular rounding at
//! one particular width: changing `B`, or deriving the constant differently,
//! can land on an even `D` with no other symptom.

/// `phi^-1 = phi - 1`, to f64 precision.
pub const PHI_INV: f64 = 0.618_033_988_749_894_9;

/// Returns the golden-rotation step for a `bits`-wide phase register,
/// **forced odd** so the orbit has maximal period `2^bits` and the step map is
/// injective over that period.
///
/// Forcing is `| 1`, which moves `D` by at most one ulp of the phase register —
/// a relative change below `2^-30` at `bits = 31`. Rounding to the nearest odd
/// integer instead would be marginally closer but is not worth the branch:
/// the irrational is being quantized either way, and injectivity is the
/// property that matters, not the last bit of the rotation number.
///
/// # Panics
/// If `bits` is 0 or greater than 63.
#[must_use]
pub const fn golden_step(bits: u32) -> u64 {
    assert!(bits > 0 && bits < 64, "phase register width out of range");
    let scale = (1u64 << bits) as f64;
    let d = (PHI_INV * scale) as u64;
    // Round-to-nearest, then force odd.
    let d = if (PHI_INV * scale) - (d as f64) >= 0.5 { d + 1 } else { d };
    d | 1
}

/// A fixed-point phase accumulator on a `BITS`-wide register.
///
/// Addresses are the raw register values; equality of addresses is equality of
/// steps modulo the period, which `golden_step` makes `2^BITS`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GoldenPhase<const BITS: u32> {
    phase: u64,
    step: u64,
}

impl<const BITS: u32> GoldenPhase<BITS> {
    const MASK: u64 = (1u64 << BITS) - 1;

    #[must_use]
    pub const fn origin() -> Self {
        Self { phase: 0, step: 0 }
    }

    /// The step constant in use. Always odd.
    #[must_use]
    pub const fn increment() -> u64 {
        golden_step(BITS)
    }

    /// The orbit period. Always `2^BITS`, because the increment is odd.
    #[must_use]
    pub const fn period() -> u64 {
        1u64 << BITS
    }

    #[must_use]
    pub const fn phase(self) -> u64 {
        self.phase
    }

    #[must_use]
    pub const fn step_index(self) -> u64 {
        self.step
    }

    /// Advance one step. Exact: a masked add, no multiply, no rounding.
    #[must_use]
    pub const fn advance(self) -> Self {
        Self {
            phase: (self.phase + Self::increment()) & Self::MASK,
            step: self.step + 1,
        }
    }

    /// Walk back one step. Exact inverse of `advance` — a masked subtract.
    #[must_use]
    pub const fn retreat(self) -> Self {
        Self {
            phase: (self.phase + Self::MASK + 1 - Self::increment()) & Self::MASK,
            step: self.step.wrapping_sub(1),
        }
    }

    /// Phase as a fraction of a turn, for readout only. Never store this.
    #[must_use]
    pub fn turns(self) -> f64 {
        (self.phase as f64) / ((1u64 << BITS) as f64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn gcd(mut a: u64, mut b: u64) -> u64 {
        while b != 0 {
            let t = b;
            b = a % b;
            a = t;
        }
        a
    }

    #[test]
    fn step_is_odd_at_every_width() {
        for bits in 1..64u32 {
            assert_eq!(golden_step(bits) & 1, 1, "even step at bits={bits}");
        }
    }

    #[test]
    fn natural_rounding_is_already_odd_at_the_widths_we_use() {
        // Documents the measured fact: the guard is defence in depth here, not
        // a repair. If either of these ever rounds even, the guard is load
        // bearing and this test tells you so.
        for bits in [31u32, 32] {
            let raw = (PHI_INV * ((1u64 << bits) as f64)).round() as u64;
            assert_eq!(raw & 1, 1, "natural rounding is EVEN at bits={bits}: guard is now load-bearing");
            assert_eq!(golden_step(bits), raw, "forcing changed D at bits={bits}");
        }
        assert_eq!(golden_step(31), 1_327_217_885);
        assert_eq!(golden_step(32), 2_654_435_769);
    }

    #[test]
    fn period_is_maximal() {
        for bits in 1..63u32 {
            let w = 1u64 << bits;
            assert_eq!(gcd(golden_step(bits), w), 1, "non-unit gcd at bits={bits}");
        }
    }

    #[test]
    fn addresses_are_injective_over_a_full_period() {
        // Exhaustive at a width small enough to brute force. Injectivity over
        // 2^BITS follows from gcd == 1 for every width; this proves the
        // implementation realises it.
        const BITS: u32 = 16;
        let mut seen = vec![false; 1usize << BITS];
        let mut p = GoldenPhase::<BITS>::origin();
        for t in 0..(1u64 << BITS) {
            let a = p.phase() as usize;
            assert!(!seen[a], "address {a} aliased at step {t}");
            seen[a] = true;
            p = p.advance();
        }
        // The phase closes at the period; the step index is a monotone counter
        // and deliberately does not wrap, so compare phases, not whole states.
        assert_eq!(p.phase(), 0, "orbit did not close at the period");
        assert_eq!(p.step_index(), 1u64 << BITS);
        assert!(seen.into_iter().all(|x| x));
    }

    #[test]
    fn an_even_step_would_alias_this_is_what_the_guard_prevents() {
        // The failure mode, stated as a test so removing the guard is visible.
        const BITS: u32 = 16;
        const W: u64 = 1 << BITS;
        for even in [golden_step(BITS) & !1u64, (golden_step(BITS) & !3u64)] {
            let g = gcd(even, W);
            assert!(g > 1, "constructed value was not even");
            let period = W / g;
            assert!(period < W, "even step should collapse the period");
            // t = 0 and t = period land on the same address, exactly.
            let a0 = 0u64;
            let a1 = (period.wrapping_mul(even)) & (W - 1);
            assert_eq!(a0, a1, "even step {even} aliases t=0 with t={period}");
        }
    }

    #[test]
    fn retreat_is_the_exact_inverse_of_advance() {
        const BITS: u32 = 31;
        let mut p = GoldenPhase::<BITS>::origin();
        for _ in 0..100_000 {
            let next = p.advance();
            assert_eq!(next.retreat().phase(), p.phase());
            p = next;
        }
    }
}
