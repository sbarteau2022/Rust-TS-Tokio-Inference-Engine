//! Exact integer hyperbolic addressing on a free subgroup of SL(2, Z). PROPOSED.
//!
//! Design and preregistration (v1.0.0): `docs/RT_EXACT_INTEGER_GEOMETRY_DESIGN.md`.
//!
//! Sanov (1947): `A = [[1,2],[0,1]]` and `B = [[1,0],[2,1]]` generate a free group.
//! An address is a *reduced word* in `a, a^-1, b, b^-1`; freeness makes distinct
//! reduced words distinct matrices, so addresses cannot alias. The integer matrix is
//! derived on demand; all arithmetic is checked `i128` and fails closed on overflow,
//! never wrapping.
//!
//! For `g` acting on the upper half-plane, `||g^-1 h||_F^2 = 2 cosh d(g.i, h.i)`, so
//! that integer is an exact, monotone distance key. No decision here uses floating
//! point.

/// Geometry version recorded with any address built by this module.
pub const GEOMETRY_VERSION: &str = "rt-free-sl2z-v1";

/// Errors. Every failure is reported; nothing is clamped or wrapped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AddrError {
    /// Checked integer arithmetic would overflow.
    Overflow,
    /// A letter would cancel its predecessor (the word would not be reduced).
    NotReduced,
    /// A letter is not a valid code letter at its position.
    NotAnAddress,
    /// The word ends partway through a child code.
    Truncated,
}

/// A generator of the free group, or its inverse.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Letter {
    A = 0,
    AInv = 1,
    B = 2,
    BInv = 3,
}

impl Letter {
    /// Fixed order used by the child-index code.
    pub const ALL: [Letter; 4] = [Letter::A, Letter::AInv, Letter::B, Letter::BInv];

    pub const fn inverse(self) -> Letter {
        match self {
            Letter::A => Letter::AInv,
            Letter::AInv => Letter::A,
            Letter::B => Letter::BInv,
            Letter::BInv => Letter::B,
        }
    }

    pub const fn matrix(self) -> Mat2 {
        match self {
            Letter::A => Mat2::new(1, 2, 0, 1),
            Letter::AInv => Mat2::new(1, -2, 0, 1),
            Letter::B => Mat2::new(1, 0, 2, 1),
            Letter::BInv => Mat2::new(1, 0, -2, 1),
        }
    }

    /// The letters allowed after `prev` (the four minus `prev^-1`), in `ALL` order,
    /// truncated to three. Their roles in the child code are digit 0, digit 1,
    /// terminator. At the root (`prev == None`) this is the first three of `ALL`.
    pub fn allowed_after(prev: Option<Letter>) -> [Letter; 3] {
        let mut out = [Letter::A; 3];
        let mut n = 0;
        for l in Letter::ALL {
            if Some(l.inverse()) == prev {
                continue;
            }
            if n < 3 {
                out[n] = l;
                n += 1;
            }
        }
        out
    }
}

/// A 2x2 integer matrix. Every matrix built here has determinant 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Mat2 {
    pub a: i128,
    pub b: i128,
    pub c: i128,
    pub d: i128,
}

impl Mat2 {
    pub const IDENTITY: Mat2 = Mat2::new(1, 0, 0, 1);

    pub const fn new(a: i128, b: i128, c: i128, d: i128) -> Self {
        Self { a, b, c, d }
    }

    /// Exact product; `Err(Overflow)` instead of wrapping.
    pub fn checked_mul(self, o: Mat2) -> Result<Mat2, AddrError> {
        let dot = |x: i128, y: i128, z: i128, w: i128| -> Result<i128, AddrError> {
            x.checked_mul(y)
                .and_then(|p| z.checked_mul(w).and_then(|q| p.checked_add(q)))
                .ok_or(AddrError::Overflow)
        };
        Ok(Mat2::new(
            dot(self.a, o.a, self.b, o.c)?,
            dot(self.a, o.b, self.b, o.d)?,
            dot(self.c, o.a, self.d, o.c)?,
            dot(self.c, o.b, self.d, o.d)?,
        ))
    }

    /// Exact inverse `[[d, -b], [-c, a]]`, valid because the determinant is 1.
    pub fn inverse(self) -> Result<Mat2, AddrError> {
        Ok(Mat2::new(
            self.d,
            self.b.checked_neg().ok_or(AddrError::Overflow)?,
            self.c.checked_neg().ok_or(AddrError::Overflow)?,
            self.a,
        ))
    }

    pub fn det(self) -> Result<i128, AddrError> {
        self.a
            .checked_mul(self.d)
            .and_then(|p| self.b.checked_mul(self.c).and_then(|q| p.checked_sub(q)))
            .ok_or(AddrError::Overflow)
    }

    /// `a^2 + b^2 + c^2 + d^2`, exactly.
    pub fn frobenius_sq(self) -> Result<u128, AddrError> {
        let mut s: u128 = 0;
        for x in [self.a, self.b, self.c, self.d] {
            let u = x.unsigned_abs();
            let sq = u.checked_mul(u).ok_or(AddrError::Overflow)?;
            s = s.checked_add(sq).ok_or(AddrError::Overflow)?;
        }
        Ok(s)
    }
}

/// An address: a reduced word in the free group. Only reduced words can be built.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Word(Vec<Letter>);

impl Word {
    pub fn root() -> Self {
        Word(Vec::new())
    }

    pub fn letters(&self) -> &[Letter] {
        &self.0
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn last(&self) -> Option<Letter> {
        self.0.last().copied()
    }

    /// Append one letter, refusing a cancellation so the word stays reduced.
    pub fn push(&mut self, l: Letter) -> Result<(), AddrError> {
        if self.last() == Some(l.inverse()) {
            return Err(AddrError::NotReduced);
        }
        self.0.push(l);
        Ok(())
    }

    pub fn from_letters(ls: &[Letter]) -> Result<Word, AddrError> {
        let mut w = Word::root();
        for &l in ls {
            w.push(l)?;
        }
        Ok(w)
    }

    /// The address of child `index` of this node.
    pub fn child(&self, index: u64) -> Result<Word, AddrError> {
        let mut w = self.clone();
        encode_child(&mut w, index)?;
        Ok(w)
    }

    /// The word's matrix, derived exactly.
    pub fn to_matrix(&self) -> Result<Mat2, AddrError> {
        self.0.iter().try_fold(Mat2::IDENTITY, |m, l| m.checked_mul(l.matrix()))
    }

    pub fn common_prefix_len(&self, o: &Word) -> usize {
        self.0.iter().zip(o.0.iter()).take_while(|(x, y)| x == y).count()
    }
}

/// Append the self-delimiting code for child `index` (design §2.3): the binary digits
/// of `index + 1` without its leading 1, then the terminator.
fn encode_child(w: &mut Word, index: u64) -> Result<(), AddrError> {
    let v = index.checked_add(1).ok_or(AddrError::Overflow)?;
    let bits = 64 - v.leading_zeros();
    for i in (0..bits - 1).rev() {
        let digit = ((v >> i) & 1) as usize;
        w.push(Letter::allowed_after(w.last())[digit])?;
    }
    w.push(Letter::allowed_after(w.last())[2])
}

/// The address of a path of child indices from the root.
pub fn address_of_path(path: &[u64]) -> Result<Word, AddrError> {
    let mut w = Word::root();
    for &j in path {
        encode_child(&mut w, j)?;
    }
    Ok(w)
}

/// Decode an address back into its path of child indices.
pub fn decode_path(w: &Word) -> Result<Vec<u64>, AddrError> {
    let mut out = Vec::new();
    let mut prev: Option<Letter> = None;
    let mut acc: u64 = 1;
    for &l in w.letters() {
        let role = Letter::allowed_after(prev)
            .iter()
            .position(|&x| x == l)
            .ok_or(AddrError::NotAnAddress)?;
        if role == 2 {
            out.push(acc - 1);
            acc = 1;
        } else {
            acc = acc
                .checked_mul(2)
                .and_then(|x| x.checked_add(role as u64))
                .ok_or(AddrError::Overflow)?;
        }
        prev = Some(l);
    }
    if acc != 1 {
        return Err(AddrError::Truncated);
    }
    Ok(out)
}

/// Exact ranking key `||g^-1 h||_F^2 = 2 cosh d(g.i, h.i)`. The shared prefix cancels
/// exactly in a free group, so the work and the integer size depend on the tree
/// distance between the two addresses, not their depth.
pub fn distance_key(g: &Word, h: &Word) -> Result<u128, AddrError> {
    let k = g.common_prefix_len(h);
    let s = Word(g.0[k..].to_vec());
    let t = Word(h.0[k..].to_vec());
    s.to_matrix()?.inverse()?.checked_mul(t.to_matrix()?)?.frobenius_sq()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn extend(level: &[Word]) -> Vec<Word> {
        let mut next = Vec::new();
        for w in level {
            for l in Letter::ALL {
                let mut c = w.clone();
                if c.push(l).is_ok() {
                    next.push(c);
                }
            }
        }
        next
    }

    fn all_reduced_words(max_len: usize) -> Vec<Word> {
        let mut all = vec![Word::root()];
        let mut level = vec![Word::root()];
        for _ in 0..max_len {
            level = extend(&level);
            all.extend(level.iter().cloned());
        }
        all
    }

    /// `g.i = (p + i) / n` with `n = c^2 + d^2`, `p = ac + bd` (determinant 1).
    fn half_plane(m: Mat2) -> (i128, i128) {
        (m.a * m.c + m.b * m.d, m.c * m.c + m.d * m.d)
    }

    fn join(p: &Word, s: &Word) -> Result<Word, AddrError> {
        let mut w = p.clone();
        for &l in s.letters() {
            w.push(l)?;
        }
        Ok(w)
    }

    #[test]
    fn h1_h2_short_words_are_distinct_unimodular_and_exactly_invertible() {
        let words = all_reduced_words(10);
        assert_eq!(words.len(), 118_097);
        let mut seen: HashMap<Mat2, usize> = HashMap::with_capacity(words.len());
        for (i, w) in words.iter().enumerate() {
            let m = w.to_matrix().unwrap();
            assert_eq!(m.det().unwrap(), 1, "det != 1 for {w:?}");
            assert_eq!(m.checked_mul(m.inverse().unwrap()).unwrap(), Mat2::IDENTITY);
            if let Some(j) = seen.insert(m, i) {
                panic!("alias: {w:?} == {:?}", words[j]);
            }
        }
    }

    #[test]
    fn h3_distance_identity_holds_in_pure_integers() {
        let words = all_reduced_words(5);
        let mut checked = 0;
        for (i, g) in words.iter().enumerate() {
            for h in words.iter().skip(i % 7).step_by(7) {
                let key = distance_key(g, h).unwrap() as i128;
                let (p1, n1) = half_plane(g.to_matrix().unwrap());
                let (p2, n2) = half_plane(h.to_matrix().unwrap());
                let x = (p1 * n2 - p2 * n1).pow(2) + (n2 - n1).pow(2);
                assert_eq!(key * n1 * n2, 2 * n1 * n2 + x, "identity failed: {g:?} vs {h:?}");
                checked += 1;
            }
        }
        assert!(checked > 30_000, "only {checked} pairs checked");
    }

    #[test]
    fn h4_key_order_never_inverts_the_independent_half_plane_order() {
        let words = all_reduced_words(6);
        let q = Word::from_letters(&[Letter::A, Letter::B, Letter::B, Letter::AInv, Letter::B]).unwrap();
        let (pq, nq) = half_plane(q.to_matrix().unwrap());
        // Independent: cosh d = 1 + X / (2 nq n), so compare X / n by cross-multiplying.
        let x_of = |w: &Word| {
            let (p, n) = half_plane(w.to_matrix().unwrap());
            ((pq * n - p * nq).pow(2) + (n - nq).pow(2), n)
        };
        let mut by_key: Vec<&Word> = words.iter().collect();
        by_key.sort_by_key(|w| distance_key(&q, w).unwrap());
        for pair in by_key.windows(2) {
            let (x1, n1) = x_of(pair[0]);
            let (x2, n2) = x_of(pair[1]);
            assert!(x1 * n2 <= x2 * n1, "order inversion: {:?} then {:?}", pair[0], pair[1]);
        }
    }

    #[test]
    fn h5_shared_prefix_cancels_exactly() {
        let words = all_reduced_words(4);
        let prefix = Word::from_letters(&[Letter::B, Letter::A, Letter::A, Letter::BInv, Letter::A]).unwrap();
        for s in &words {
            for t in words.iter().step_by(3) {
                let (Ok(ps), Ok(pt)) = (join(&prefix, s), join(&prefix, t)) else {
                    continue;
                };
                let full = ps
                    .to_matrix()
                    .unwrap()
                    .inverse()
                    .unwrap()
                    .checked_mul(pt.to_matrix().unwrap())
                    .unwrap()
                    .frobenius_sq()
                    .unwrap();
                assert_eq!(full, distance_key(&ps, &pt).unwrap());
                assert_eq!(full, distance_key(s, t).unwrap());
            }
        }
    }

    #[test]
    fn h6_child_codec_round_trips_and_is_injective() {
        let mut all: Vec<Vec<u64>> = vec![vec![]];
        let mut level: Vec<Vec<u64>> = vec![vec![]];
        for _ in 0..3 {
            let mut next = Vec::new();
            for p in &level {
                for j in 0..12u64 {
                    let mut q = p.clone();
                    q.push(j);
                    next.push(q);
                }
            }
            all.extend(next.iter().cloned());
            level = next;
        }
        all.push(vec![1_000_000, 0, 65_535]);
        all.push(vec![u64::MAX - 1]);
        let mut seen: HashMap<Mat2, Vec<u64>> = HashMap::new();
        for path in &all {
            let w = address_of_path(path).unwrap();
            assert_eq!(&decode_path(&w).unwrap(), path);
            assert_eq!(w, path.iter().try_fold(Word::root(), |w, &j| w.child(j)).unwrap());
            let m = w.to_matrix().unwrap();
            if let Some(prev) = seen.insert(m, path.clone()) {
                panic!("paths {prev:?} and {path:?} alias");
            }
        }
        let w = address_of_path(&[5]).unwrap();
        let cut = Word::from_letters(&w.letters()[..w.len() - 1]).unwrap();
        assert_eq!(decode_path(&cut), Err(AddrError::Truncated));
    }

    #[test]
    fn h7_displacement_grows_linearly_with_depth() {
        let mut level = vec![Word::root()];
        let mut prev_max: u128 = 2;
        for depth in 1..=10 {
            level = extend(&level);
            let max = level.iter().map(|w| w.to_matrix().unwrap().frobenius_sq().unwrap()).max().unwrap();
            if depth == 1 {
                assert_eq!(max, 6);
            } else {
                assert!(max >= 4 * prev_max, "depth {depth}: max key {max} < 4 x {prev_max}");
            }
            prev_max = max;
        }
    }

    #[test]
    fn h8_overflow_fails_closed() {
        let mut w = Word::root();
        for i in 0..400 {
            w.push(if i % 2 == 0 { Letter::A } else { Letter::B }).unwrap();
        }
        assert_eq!(w.to_matrix(), Err(AddrError::Overflow));
        let short = Word::from_letters(&[Letter::A]).unwrap();
        assert_eq!(distance_key(&short, &w), Err(AddrError::Overflow));
    }

    #[test]
    fn push_refuses_cancellation() {
        let mut w = Word::from_letters(&[Letter::A]).unwrap();
        assert_eq!(w.push(Letter::AInv), Err(AddrError::NotReduced));
        assert_eq!(Word::from_letters(&[Letter::B, Letter::BInv]), Err(AddrError::NotReduced));
    }
}
