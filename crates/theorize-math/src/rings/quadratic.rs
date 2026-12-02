//! The Gaussian integers ℤ\[i\] and the Eisenstein integers ℤ\[ω\] (ω = e^{2πi/3}, ω² = −1 − ω).
//!
//! An element is a pair `(a, b)` meaning a + b·i or a + b·ω. Both rings are Euclidean for the
//! norm, so this module offers division with remainder, Euclid's algorithm (with its steps),
//! factorisation into primes up to a unit, the classification of primes (ramified, split, inert),
//! and principal ideals as sublattices of the plane, as drawn by v1.

use serde::{Deserialize, Serialize};

use super::arith::{isqrt, xgcd_raw};
use super::primes::{Sieve, factor, is_prime};
use super::{Result, RingError, check_enumerate};

/// Which quadratic ring.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum QuadRing {
    /// ℤ\[i\], i² = −1.
    Gaussian,
    /// ℤ\[ω\], ω² = −1 − ω.
    Eisenstein,
}

/// An element a + b·θ with θ = i or ω.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct QuadInt {
    /// The rational part.
    pub a: i64,
    /// The coefficient of i or ω.
    pub b: i64,
}

impl QuadInt {
    /// The element a + bθ.
    pub const fn new(a: i64, b: i64) -> Self {
        Self { a, b }
    }
    /// Zero.
    pub const ZERO: Self = Self::new(0, 0);
    /// One.
    pub const ONE: Self = Self::new(1, 0);
    /// Whether this is zero.
    pub fn is_zero(self) -> bool {
        self.a == 0 && self.b == 0
    }
}

/// How a rational prime p behaves in the ring.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SplitType {
    /// p is a unit times the square of a prime (2 in ℤ\[i\], 3 in ℤ\[ω\]).
    Ramified,
    /// p = π·π̄ with non-associate primes of norm p.
    Split,
    /// p stays prime, of norm p².
    Inert,
}

/// One prime-power factor of a factorisation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuadPrimeFactor {
    /// The prime, normalised to the canonical sector.
    pub prime: QuadInt,
    /// Its exponent.
    pub exponent: u32,
    /// The rational prime below it.
    pub rational_prime: u64,
    /// How that rational prime behaves.
    pub kind: SplitType,
}

/// α = unit · Π πᵉ.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuadFactorization {
    /// The unit.
    pub unit: QuadInt,
    /// The prime powers, ordered by rational prime.
    pub factors: Vec<QuadPrimeFactor>,
}

/// One step a = q·b + r of Euclid's algorithm.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct EuclidStep {
    /// Dividend.
    pub a: QuadInt,
    /// Divisor.
    pub b: QuadInt,
    /// Quotient.
    pub q: QuadInt,
    /// Remainder, with N(r) < N(b).
    pub r: QuadInt,
}

/// The result of Euclid's algorithm.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuadGcd {
    /// The gcd, normalised to the canonical sector (0 if both inputs are 0).
    pub gcd: QuadInt,
    /// The last nonzero remainder before normalising.
    pub raw: QuadInt,
    /// The division steps.
    pub steps: Vec<EuclidStep>,
}

/// A point of the lattice with its classification, as v1 plots it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LatticePoint {
    /// The element.
    pub z: QuadInt,
    /// Its position in the complex plane.
    pub x: f64,
    /// Its position in the complex plane.
    pub y: f64,
    /// Its norm.
    pub norm: u64,
    /// Zero, unit, prime (with type) or composite.
    pub kind: PointKind,
}

/// Classification of a lattice point.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PointKind {
    /// 0.
    Zero,
    /// A unit.
    Unit,
    /// A prime, lying over a ramified, split or inert rational prime.
    Prime(SplitType),
    /// Neither 0, a unit nor a prime.
    Composite,
}

/// The principal ideal (α) as a sublattice of ℤ² in (a, b) coordinates.
///
/// Its Hermite normal form basis is (A, 0), (B, C) with A·C = N(α) and 0 ≤ B < A. Every lattice
/// point (x, y) has a class index in 0 … N(α) − 1, which labels the elements of ℤ\[θ\]/(α).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuadIdeal {
    /// The ring.
    pub ring: QuadRing,
    /// The generator α.
    pub generator: QuadInt,
    /// α as a lattice generator.
    pub v1: QuadInt,
    /// α·i or α·ω, the second generator.
    pub v2: QuadInt,
    /// HNF entry A.
    pub hnf_a: u64,
    /// HNF entry B.
    pub hnf_b: u64,
    /// HNF entry C.
    pub hnf_c: u64,
    /// The index N(α) = |ℤ\[θ\]/(α)|.
    pub index: u64,
}

impl QuadIdeal {
    /// The class of z in ℤ\[θ\]/(α), an integer in 0 … N(α) − 1 (0 exactly for z ∈ (α)).
    pub fn class_index(&self, z: QuadInt) -> u64 {
        let (a, b, c) = (self.hnf_a as i128, self.hnf_b as i128, self.hnf_c as i128);
        let (x, y) = (z.a as i128, z.b as i128);
        let q = y.div_euclid(c);
        let yy = y - q * c;
        let xx = (x - q * b).rem_euclid(a);
        (yy * a + xx) as u64
    }

    /// Whether z lies in (α).
    pub fn contains(&self, z: QuadInt) -> bool {
        self.class_index(z) == 0
    }

    /// One representative of each class: (x, y) with 0 ≤ x < A, 0 ≤ y < C.
    pub fn representatives(&self) -> Result<Vec<QuadInt>> {
        check_enumerate("ideal index", self.index as u128)?;
        let mut v = Vec::with_capacity(self.index as usize);
        for y in 0..self.hnf_c as i64 {
            for x in 0..self.hnf_a as i64 {
                v.push(QuadInt::new(x, y));
            }
        }
        Ok(v)
    }

    /// The points of (α) with a in `a_range` and b in `b_range` (inclusive).
    pub fn points_in_box(&self, a_range: (i64, i64), b_range: (i64, i64)) -> Result<Vec<QuadInt>> {
        let w = (a_range.1 as i128 - a_range.0 as i128 + 1).max(0) as u128;
        let h = (b_range.1 as i128 - b_range.0 as i128 + 1).max(0) as u128;
        check_enumerate("box", w * h)?;
        let mut v = Vec::new();
        for b in b_range.0..=b_range.1 {
            for a in a_range.0..=a_range.1 {
                let z = QuadInt::new(a, b);
                if self.contains(z) {
                    v.push(z);
                }
            }
        }
        Ok(v)
    }

    /// The class index of every point in a box, row by row (b outer, a inner): v1's colouring of
    /// the quotient ℤ\[θ\]/(α).
    pub fn classes_in_box(
        &self,
        a_range: (i64, i64),
        b_range: (i64, i64),
    ) -> Result<Vec<Vec<u64>>> {
        let w = (a_range.1 as i128 - a_range.0 as i128 + 1).max(0) as u128;
        let h = (b_range.1 as i128 - b_range.0 as i128 + 1).max(0) as u128;
        check_enumerate("box", w * h)?;
        Ok((b_range.0..=b_range.1)
            .map(|b| {
                (a_range.0..=a_range.1)
                    .map(|a| self.class_index(QuadInt::new(a, b)))
                    .collect()
            })
            .collect())
    }
}

/// What ℤ\[θ\]/(α) is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum QuotientKind {
    /// α is a unit: the zero ring.
    Zero,
    /// α is prime: a field with this many elements (p for split/ramified, p² for inert).
    Field(u64),
    /// Not a field: by the CRT, the product of ℤ\[θ\]/(πᵉ) over the prime powers of α.
    Product(Vec<(QuadInt, u32)>),
}

fn to_i64(v: i128) -> Result<i64> {
    i64::try_from(v).map_err(|_| RingError::Overflow)
}

const SQRT3_2: f64 = 0.866_025_403_784_438_6;

impl QuadRing {
    /// The units: 1, i, −1, −i for ℤ\[i\]; the six sixth roots of unity for ℤ\[ω\] (in v1's
    /// order 1, −ω², ω, −1, ω², −ω, i.e. increasing argument).
    pub fn units(self) -> &'static [QuadInt] {
        const GI: [QuadInt; 4] = [
            QuadInt::new(1, 0),
            QuadInt::new(0, 1),
            QuadInt::new(-1, 0),
            QuadInt::new(0, -1),
        ];
        const EI: [QuadInt; 6] = [
            QuadInt::new(1, 0),
            QuadInt::new(1, 1),
            QuadInt::new(0, 1),
            QuadInt::new(-1, 0),
            QuadInt::new(-1, -1),
            QuadInt::new(0, -1),
        ];
        match self {
            Self::Gaussian => &GI,
            Self::Eisenstein => &EI,
        }
    }

    /// Names of the units in the order of [`QuadRing::units`].
    pub fn unit_names(self) -> &'static [&'static str] {
        match self {
            Self::Gaussian => &["1", "i", "−1", "−i"],
            Self::Eisenstein => &["1", "−ω²", "ω", "−1", "ω²", "−ω"],
        }
    }

    /// The symbol "i" or "ω".
    pub fn symbol(self) -> &'static str {
        match self {
            Self::Gaussian => "i",
            Self::Eisenstein => "ω",
        }
    }

    /// x + y.
    pub fn add(self, x: QuadInt, y: QuadInt) -> Result<QuadInt> {
        Ok(QuadInt::new(
            x.a.checked_add(y.a).ok_or(RingError::Overflow)?,
            x.b.checked_add(y.b).ok_or(RingError::Overflow)?,
        ))
    }

    /// x − y.
    pub fn sub(self, x: QuadInt, y: QuadInt) -> Result<QuadInt> {
        Ok(QuadInt::new(
            x.a.checked_sub(y.a).ok_or(RingError::Overflow)?,
            x.b.checked_sub(y.b).ok_or(RingError::Overflow)?,
        ))
    }

    /// −x.
    pub fn neg(self, x: QuadInt) -> Result<QuadInt> {
        self.sub(QuadInt::ZERO, x)
    }

    fn mul_wide(self, x: QuadInt, y: QuadInt) -> (i128, i128) {
        let (a, b, c, d) = (x.a as i128, x.b as i128, y.a as i128, y.b as i128);
        match self {
            Self::Gaussian => (a * c - b * d, a * d + b * c),
            Self::Eisenstein => (a * c - b * d, a * d + b * c - b * d),
        }
    }

    /// x · y.
    pub fn mul(self, x: QuadInt, y: QuadInt) -> Result<QuadInt> {
        let (r, s) = self.mul_wide(x, y);
        Ok(QuadInt::new(to_i64(r)?, to_i64(s)?))
    }

    /// xᵉ.
    pub fn pow(self, x: QuadInt, mut e: u32) -> Result<QuadInt> {
        let (mut r, mut b) = (QuadInt::ONE, x);
        while e > 0 {
            if e & 1 == 1 {
                r = self.mul(r, b)?;
            }
            e >>= 1;
            if e > 0 {
                b = self.mul(b, b)?;
            }
        }
        Ok(r)
    }

    /// The complex conjugate.
    pub fn conj(self, x: QuadInt) -> Result<QuadInt> {
        match self {
            Self::Gaussian => Ok(QuadInt::new(
                x.a,
                x.b.checked_neg().ok_or(RingError::Overflow)?,
            )),
            Self::Eisenstein => Ok(QuadInt::new(
                x.a.checked_sub(x.b).ok_or(RingError::Overflow)?,
                x.b.checked_neg().ok_or(RingError::Overflow)?,
            )),
        }
    }

    /// The norm N(x) = x·x̄ = |x|² (always fits a `u128`).
    pub fn norm(self, x: QuadInt) -> u128 {
        let (ua, ub) = (x.a.unsigned_abs() as u128, x.b.unsigned_abs() as u128);
        match self {
            Self::Gaussian => ua * ua + ub * ub,
            // a² − ab + b²: add |ab| when the signs differ, subtract it otherwise.
            Self::Eisenstein if (x.a < 0) != (x.b < 0) && x.a != 0 && x.b != 0 => {
                ua * ua + ua * ub + ub * ub
            }
            Self::Eisenstein => ua * ua + ub * ub - ua * ub,
        }
    }

    fn norm_i128(self, x: QuadInt) -> Result<i128> {
        i128::try_from(self.norm(x)).map_err(|_| RingError::Overflow)
    }

    /// The point of the complex plane.
    pub fn to_complex(self, x: QuadInt) -> (f64, f64) {
        match self {
            Self::Gaussian => (x.a as f64, x.b as f64),
            Self::Eisenstein => (x.a as f64 - x.b as f64 / 2.0, x.b as f64 * SQRT3_2),
        }
    }

    /// The lattice point nearest to (x, y) in the plane, as v1's click handler finds it.
    pub fn nearest(self, x: f64, y: f64) -> QuadInt {
        let (u, w) = match self {
            Self::Gaussian => (x, y),
            Self::Eisenstein => {
                let b = y / SQRT3_2;
                (x + b / 2.0, b)
            }
        };
        let mut best = QuadInt::ZERO;
        let mut bd = f64::INFINITY;
        for a in [u.floor(), u.ceil()] {
            for b in [w.floor(), w.ceil()] {
                let z = QuadInt::new(a as i64, b as i64);
                let (px, py) = self.to_complex(z);
                let d = (px - x).hypot(py - y);
                if d < bd {
                    bd = d;
                    best = z;
                }
            }
        }
        best
    }

    /// Whether x is a unit (norm 1).
    pub fn is_unit(self, x: QuadInt) -> bool {
        self.norm(x) == 1
    }

    /// x / y if y divides x exactly, `None` otherwise.
    pub fn div_exact(self, x: QuadInt, y: QuadInt) -> Result<Option<QuadInt>> {
        let n = self.norm_i128(y)?;
        if n == 0 {
            return Err(RingError::DivisionByZero);
        }
        let (r, s) = self.mul_wide_conj(x, y)?;
        if r % n != 0 || s % n != 0 {
            return Ok(None);
        }
        Ok(Some(QuadInt::new(to_i64(r / n)?, to_i64(s / n)?)))
    }

    /// x · ȳ in i128 (with i64 inputs the entries are below 2¹²⁷ in absolute value).
    fn mul_wide_conj(self, x: QuadInt, y: QuadInt) -> Result<(i128, i128)> {
        let (c, d) = match self {
            Self::Gaussian => (y.a as i128, -(y.b as i128)),
            Self::Eisenstein => (y.a as i128 - y.b as i128, -(y.b as i128)),
        };
        let (a, b) = (x.a as i128, x.b as i128);
        let mul = |p: i128, q: i128| p.checked_mul(q).ok_or(RingError::Overflow);
        let r = mul(a, c)?
            .checked_sub(mul(b, d)?)
            .ok_or(RingError::Overflow)?;
        let s = mul(a, d)?
            .checked_add(mul(b, c)?)
            .ok_or(RingError::Overflow)?;
        Ok(match self {
            Self::Gaussian => (r, s),
            Self::Eisenstein => (r, s.checked_sub(mul(b, d)?).ok_or(RingError::Overflow)?),
        })
    }

    /// Division with remainder: x = q·y + r with N(r) < N(y), q the lattice point nearest x/y.
    pub fn div_rem(self, x: QuadInt, y: QuadInt) -> Result<(QuadInt, QuadInt)> {
        let n = self.norm_i128(y)?;
        if n == 0 {
            return Err(RingError::DivisionByZero);
        }
        let (r, s) = self.mul_wide_conj(x, y)?;
        let fl = |v: i128| v.div_euclid(n);
        let mut best: Option<(u128, QuadInt, QuadInt)> = None;
        for qa in [fl(r), fl(r) + 1] {
            for qb in [fl(s), fl(s) + 1] {
                let (Ok(qa), Ok(qb)) = (to_i64(qa), to_i64(qb)) else {
                    continue;
                };
                let q = QuadInt::new(qa, qb);
                let Ok(prod) = self.mul(y, q) else { continue };
                let Ok(rem) = self.sub(x, prod) else { continue };
                let nr = self.norm(rem);
                if best.is_none_or(|(bn, _, _)| nr < bn) {
                    best = Some((nr, q, rem));
                }
            }
        }
        best.map(|(_, q, r)| (q, r)).ok_or(RingError::Overflow)
    }

    /// The associate of x in the canonical sector 0 ≤ arg < 2π/|units| (0 stays 0).
    pub fn normalize(self, x: QuadInt) -> QuadInt {
        if x.is_zero() {
            return x;
        }
        for &u in self.units() {
            let Ok(y) = self.mul(u, x) else { continue };
            let inside = match self {
                Self::Gaussian => y.a > 0 && y.b >= 0,
                Self::Eisenstein => y.b >= 0 && y.a > y.b,
            };
            if inside {
                return y;
            }
        }
        x
    }

    /// Whether x and y are associates (differ by a unit).
    pub fn are_associates(self, x: QuadInt, y: QuadInt) -> bool {
        self.normalize(x) == self.normalize(y)
    }

    /// Euclid's algorithm with its steps (v1 stops after 60 steps; the norm strictly decreases,
    /// so this always terminates).
    pub fn gcd(self, x: QuadInt, y: QuadInt) -> Result<QuadGcd> {
        let (mut a, mut b) = (x, y);
        let mut steps = Vec::new();
        while !b.is_zero() {
            let (q, r) = self.div_rem(a, b)?;
            steps.push(EuclidStep { a, b, q, r });
            (a, b) = (b, r);
        }
        Ok(QuadGcd {
            gcd: self.normalize(a),
            raw: a,
            steps,
        })
    }

    /// Bézout: `(g, s, t)` with g = s·x + t·y the normalised gcd.
    pub fn xgcd(self, x: QuadInt, y: QuadInt) -> Result<(QuadInt, QuadInt, QuadInt)> {
        let (mut r0, mut r1) = (x, y);
        let (mut s0, mut s1, mut t0, mut t1) =
            (QuadInt::ONE, QuadInt::ZERO, QuadInt::ZERO, QuadInt::ONE);
        while !r1.is_zero() {
            let (q, r) = self.div_rem(r0, r1)?;
            (r0, r1) = (r1, r);
            (s0, s1) = (s1, self.sub(s0, self.mul(q, s1)?)?);
            (t0, t1) = (t1, self.sub(t0, self.mul(q, t1)?)?);
        }
        let g = self.normalize(r0);
        if r0.is_zero() {
            return Ok((g, QuadInt::ZERO, QuadInt::ZERO));
        }
        // g = u·r0 for a unit u.
        let u = self.div_exact(g, r0)?.ok_or(RingError::Overflow)?;
        Ok((g, self.mul(u, s0)?, self.mul(u, t0)?))
    }

    /// How a rational prime p behaves: for ℤ\[i\], 2 ramifies, p ≡ 1 (4) splits, p ≡ 3 (4) is
    /// inert; for ℤ\[ω\], 3 ramifies, p ≡ 1 (3) splits, p ≡ 2 (3) is inert.
    pub fn split_type(self, p: u64) -> Result<SplitType> {
        if !is_prime(p) {
            return Err(RingError::NotPrime(p));
        }
        Ok(match self {
            Self::Gaussian if p == 2 => SplitType::Ramified,
            Self::Gaussian if p % 4 == 1 => SplitType::Split,
            Self::Gaussian => SplitType::Inert,
            Self::Eisenstein if p == 3 => SplitType::Ramified,
            Self::Eisenstein if p % 3 == 1 => SplitType::Split,
            Self::Eisenstein => SplitType::Inert,
        })
    }

    /// A prime of norm p for split p: (a, b) with a² + b² = p, or a² − ab + b² = p.
    fn split_root(self, p: u64) -> Option<QuadInt> {
        match self {
            Self::Gaussian => {
                let (a, b) = super::arith::sum_of_two_squares(p).ok().flatten()?;
                Some(QuadInt::new(a as i64, b as i64))
            }
            Self::Eisenstein => {
                // 4p = (2a − b)² + 3b²: find s² + 3b² = 4p with s ≡ b (mod 2) via a cube root of
                // unity mod p (Cornacchia for x² + 3y²).
                let r = super::residues::sqrt_mod_prime_raw(p - 3, p)?; // √−3 mod p
                let r = if r % 2 == 1 { r } else { p - r };
                // Cornacchia on 4p with x² + 3y²: start from r0 = 2p, r1 = r.
                let (mut a, mut b) = (2 * p as u128, r as u128);
                let lim = isqrt(4 * p as u128);
                while b > lim {
                    (a, b) = (b, a % b);
                }
                let rest = 4 * p as u128 - b * b;
                let y = isqrt(rest / 3);
                if rest.is_multiple_of(3) && y * y * 3 == rest {
                    // s = 2a − b_coeff = b and b_coeff = y, so a = (s + y)/2 (s ≡ y mod 2).
                    let (s, y) = (b as i64, y as i64);
                    let z = QuadInt::new((s + y) / 2, y);
                    if self.norm(z) == p as u128 {
                        return Some(z);
                    }
                }
                // Fallback (not expected): search s² + 3y² = 4p directly.
                let mut y = 1u128;
                while 3 * y * y <= 4 * p as u128 {
                    let rest = 4 * p as u128 - 3 * y * y;
                    let s = isqrt(rest);
                    if s * s == rest && (s + y).is_multiple_of(2) {
                        return Some(QuadInt::new(((s + y) / 2) as i64, y as i64));
                    }
                    y += 1;
                }
                None
            }
        }
    }

    /// The (normalised) prime above a rational prime p (for split p, one of the two).
    pub fn prime_above(self, p: u64) -> Result<QuadInt> {
        Ok(match self.split_type(p)? {
            SplitType::Inert => QuadInt::new(p as i64, 0),
            SplitType::Ramified => match self {
                Self::Gaussian => QuadInt::new(1, 1),
                Self::Eisenstein => self.normalize(QuadInt::new(1, -1)),
            },
            SplitType::Split => self.normalize(
                self.split_root(p)
                    .ok_or_else(|| RingError::Invalid(format!("no root for {p}")))?,
            ),
        })
    }

    /// The primes over p: two non-associate primes when p splits, one otherwise.
    pub fn primes_above(self, p: u64) -> Result<Vec<QuadInt>> {
        let pi = self.prime_above(p)?;
        let mut v = vec![pi];
        if self.split_type(p)? == SplitType::Split {
            v.push(self.normalize(self.conj(pi)?));
        }
        Ok(v)
    }

    /// Factorisation into primes up to a unit: x = unit · Π πᵉ (x ≠ 0, N(x) < 2⁶⁴).
    pub fn factor(self, x: QuadInt) -> Result<QuadFactorization> {
        let n = self.norm(x);
        if n == 0 {
            return Err(RingError::Invalid("0 has no factorisation".into()));
        }
        let n = u64::try_from(n).map_err(|_| RingError::TooLarge {
            what: "norm",
            limit: u64::MAX as u128,
        })?;
        let mut rest = x;
        let mut factors = Vec::new();
        for (p, _) in factor(n)? {
            let kind = self.split_type(p)?;
            for pi in self.primes_above(p)? {
                let mut e = 0;
                while let Some(q) = self.div_exact(rest, pi)? {
                    rest = q;
                    e += 1;
                }
                if e > 0 {
                    factors.push(QuadPrimeFactor {
                        prime: pi,
                        exponent: e,
                        rational_prime: p,
                        kind,
                    });
                }
            }
        }
        Ok(QuadFactorization {
            unit: rest,
            factors,
        })
    }

    /// Multiply a factorisation back out.
    pub fn unfactor(self, f: &QuadFactorization) -> Result<QuadInt> {
        f.factors.iter().try_fold(f.unit, |acc, pf| {
            self.mul(acc, self.pow(pf.prime, pf.exponent)?)
        })
    }

    /// The type of the prime x, or `None` if x is not prime.
    pub fn prime_type(self, x: QuadInt) -> Option<SplitType> {
        let n = u64::try_from(self.norm(x)).ok()?;
        self.prime_type_with(x, n, is_prime)
    }

    fn prime_type_with(self, x: QuadInt, n: u64, isp: impl Fn(u64) -> bool) -> Option<SplitType> {
        if n > 1 && isp(n) {
            return Some(if self.split_type(n).ok()? == SplitType::Ramified {
                SplitType::Ramified
            } else {
                SplitType::Split
            });
        }
        let r = isqrt(n as u128) as u64;
        if r * r == n
            && isp(r)
            && self.split_type(r).ok()? == SplitType::Inert
            && let Ok(Some(q)) = self.div_exact(x, QuadInt::new(r as i64, 0))
            && self.is_unit(q)
        {
            return Some(SplitType::Inert);
        }
        None
    }

    /// Whether x is a prime element.
    pub fn is_prime(self, x: QuadInt) -> bool {
        self.prime_type(x).is_some()
    }

    /// Every lattice point of norm at most `max_norm`, classified (v1's "primes" picture).
    pub fn lattice_points(self, max_norm: u64) -> Result<Vec<LatticePoint>> {
        check_enumerate("norm bound", max_norm as u128 * 4)?;
        let sieve = Sieve::new(max_norm.max(2))?;
        let bound = isqrt(max_norm as u128 * 4 / 3) as i64 + 1;
        let mut out = Vec::new();
        for b in -bound..=bound {
            for a in -bound..=bound {
                let z = QuadInt::new(a, b);
                let n = self.norm(z) as u64;
                if n > max_norm {
                    continue;
                }
                let kind = match n {
                    0 => PointKind::Zero,
                    1 => PointKind::Unit,
                    _ => self
                        .prime_type_with(z, n, |m| sieve.is_prime(m))
                        .map_or(PointKind::Composite, PointKind::Prime),
                };
                let (x, y) = self.to_complex(z);
                out.push(LatticePoint {
                    z,
                    x,
                    y,
                    norm: n,
                    kind,
                });
            }
        }
        Ok(out)
    }

    /// The principal ideal (α) as a lattice (α ≠ 0).
    pub fn ideal(self, alpha: QuadInt) -> Result<QuadIdeal> {
        // θ = i or ω, both (0, 1) in coordinates.
        let theta = QuadInt::new(0, 1);
        let v1 = alpha;
        let v2 = self.mul(alpha, theta)?;
        let det = (v1.a as i128 * v2.b as i128 - v2.a as i128 * v1.b as i128).unsigned_abs();
        if det == 0 {
            return Err(RingError::Invalid(
                "the zero ideal is not a lattice of full rank".into(),
            ));
        }
        let (c, s, t) = xgcd_raw(v1.b as i128, v2.b as i128);
        let c = c as u128;
        let a = det / c;
        let b = (s * v1.a as i128 + t * v2.a as i128).rem_euclid(a as i128) as u128;
        let to = |v: u128| u64::try_from(v).map_err(|_| RingError::Overflow);
        Ok(QuadIdeal {
            ring: self,
            generator: alpha,
            v1,
            v2,
            hnf_a: to(a)?,
            hnf_b: to(b)?,
            hnf_c: to(c)?,
            index: to(det)?,
        })
    }

    /// What the quotient ℤ\[θ\]/(α) is.
    pub fn quotient_kind(self, alpha: QuadInt) -> Result<QuotientKind> {
        if self.is_unit(alpha) {
            return Ok(QuotientKind::Zero);
        }
        if self.is_prime(alpha) {
            return Ok(QuotientKind::Field(
                u64::try_from(self.norm(alpha)).map_err(|_| RingError::Overflow)?,
            ));
        }
        let f = self.factor(alpha)?;
        Ok(QuotientKind::Product(
            f.factors.iter().map(|pf| (pf.prime, pf.exponent)).collect(),
        ))
    }

    /// The element as text, such as "2 + i", "−ω", "3 − 2i".
    pub fn format(self, x: QuadInt) -> String {
        let sym = self.symbol();
        let neg = |v: i64| {
            if v < 0 {
                format!("−{}", v.unsigned_abs())
            } else {
                v.to_string()
            }
        };
        if x.b == 0 {
            return neg(x.a);
        }
        let m = x.b.unsigned_abs();
        let im = if m == 1 {
            sym.to_string()
        } else {
            format!("{m}{sym}")
        };
        if x.a == 0 {
            return if x.b < 0 { format!("−{im}") } else { im };
        }
        format!("{} {} {im}", neg(x.a), if x.b < 0 { "−" } else { "+" })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    const G: QuadRing = QuadRing::Gaussian;
    const E: QuadRing = QuadRing::Eisenstein;
    fn q(a: i64, b: i64) -> QuadInt {
        QuadInt::new(a, b)
    }

    #[test]
    fn gaussian_facts() {
        let f = G.factor(q(5, 0)).unwrap();
        assert_eq!(f.factors.len(), 2);
        let primes: Vec<QuadInt> = f.factors.iter().map(|p| p.prime).collect();
        assert!(primes.iter().any(|&p| G.are_associates(p, q(2, 1))));
        assert!(primes.iter().any(|&p| G.are_associates(p, q(2, -1))));
        assert_eq!(G.unfactor(&f).unwrap(), q(5, 0));
        assert!(G.is_prime(q(3, 0)));
        assert_eq!(G.prime_type(q(3, 0)), Some(SplitType::Inert));
        assert!(!G.is_prime(q(5, 0)));
        assert!(!G.is_prime(q(2, 0)));
        assert_eq!(G.prime_type(q(1, 1)), Some(SplitType::Ramified));
        // 7 + i = −i (1 + i)(2 + i)² up to the normalisation of the primes.
        let f = G.factor(q(7, 1)).unwrap();
        assert_eq!(G.unfactor(&f).unwrap(), q(7, 1));
        assert_eq!(f.factors.iter().map(|p| p.exponent).sum::<u32>(), 3);
        assert_eq!(G.normalize(q(-2, 3)), q(3, 2));
        let r = G.gcd(q(11, 3), q(1, 8)).unwrap();
        assert_eq!(G.norm(r.gcd), 5);
        let (g, s, t) = G.xgcd(q(11, 3), q(1, 8)).unwrap();
        assert_eq!(
            G.add(G.mul(s, q(11, 3)).unwrap(), G.mul(t, q(1, 8)).unwrap())
                .unwrap(),
            g
        );
        assert_eq!(G.format(q(3, -2)), "3 − 2i");
        assert_eq!(G.format(q(0, -1)), "−i");
    }

    #[test]
    fn eisenstein_facts() {
        assert_eq!(E.split_type(7).unwrap(), SplitType::Split);
        let f = E.factor(q(7, 0)).unwrap();
        assert_eq!(f.factors.len(), 2);
        assert!(f.factors.iter().all(|p| E.norm(p.prime) == 7));
        assert_eq!(E.unfactor(&f).unwrap(), q(7, 0));
        assert!(E.is_prime(q(2, 0)));
        assert!(E.is_prime(q(5, 0)));
        assert!(!E.is_prime(q(3, 0)));
        assert_eq!(E.prime_type(q(1, -1)), Some(SplitType::Ramified));
        for p in [7u64, 13, 19, 31, 37, 43, 61, 67, 73, 79, 97, 1_000_003] {
            let pi = E.prime_above(p).unwrap();
            assert_eq!(E.norm(pi), p as u128);
        }
        for &u in E.units() {
            assert!(E.is_unit(u));
        }
        assert_eq!(E.mul(q(0, 1), q(0, 1)).unwrap(), q(-1, -1)); // ω² = −1 − ω
        assert_eq!(
            E.mul(E.mul(q(0, 1), q(0, 1)).unwrap(), q(0, 1)).unwrap(),
            q(1, 0)
        ); // ω³ = 1
    }

    #[test]
    fn ideals_as_lattices() {
        let i = G.ideal(q(3, 2)).unwrap();
        assert_eq!(i.index, 13);
        assert_eq!(i.hnf_a * i.hnf_c, 13);
        assert!(i.contains(q(3, 2)));
        assert!(i.contains(q(-2, 3)));
        assert!(!i.contains(q(1, 0)));
        let reps = i.representatives().unwrap();
        let mut cls: Vec<u64> = reps.iter().map(|&z| i.class_index(z)).collect();
        cls.sort_unstable();
        assert_eq!(cls, (0..13).collect::<Vec<_>>());
        assert_eq!(G.quotient_kind(q(3, 2)).unwrap(), QuotientKind::Field(13));
        assert_eq!(G.quotient_kind(q(3, 0)).unwrap(), QuotientKind::Field(9));
        let i = E.ideal(q(2, 0)).unwrap();
        assert_eq!(i.index, 4);
        let pts = i.points_in_box((-4, 4), (-4, 4)).unwrap();
        assert!(pts.iter().all(|z| z.a % 2 == 0 && z.b % 2 == 0));
        assert_eq!(pts.len(), 25);
    }

    #[test]
    fn lattice_points() {
        let pts = G.lattice_points(50).unwrap();
        let primes = pts
            .iter()
            .filter(|p| matches!(p.kind, PointKind::Prime(_)))
            .count();
        // Gaussian primes of norm ≤ 50: brute-force count.
        let brute = pts.iter().filter(|p| G.is_prime(p.z)).count();
        assert_eq!(primes, brute);
        assert_eq!(pts.iter().filter(|p| p.kind == PointKind::Unit).count(), 4);
    }

    proptest! {
        #[test]
        fn gaussian_factorisation_remultiplies(a in -3000i64..3000, b in -3000i64..3000) {
            prop_assume!(a != 0 || b != 0);
            let f = G.factor(q(a, b)).unwrap();
            prop_assert!(G.is_unit(f.unit));
            prop_assert_eq!(G.unfactor(&f).unwrap(), q(a, b));
            for pf in &f.factors { prop_assert!(G.is_prime(pf.prime)); }
        }

        #[test]
        fn eisenstein_factorisation_remultiplies(a in -3000i64..3000, b in -3000i64..3000) {
            prop_assume!(a != 0 || b != 0);
            let f = E.factor(q(a, b)).unwrap();
            prop_assert!(E.is_unit(f.unit));
            prop_assert_eq!(E.unfactor(&f).unwrap(), q(a, b));
            for pf in &f.factors { prop_assert!(E.is_prime(pf.prime)); }
        }

        #[test]
        fn division_with_remainder(a in -10_000i64..10_000, b in -10_000i64..10_000, c in -100i64..100, d in -100i64..100) {
            prop_assume!(c != 0 || d != 0);
            for r in [G, E] {
                let (qq, rr) = r.div_rem(q(a, b), q(c, d)).unwrap();
                prop_assert!(r.norm(rr) < r.norm(q(c, d)));
                prop_assert_eq!(r.add(r.mul(qq, q(c, d)).unwrap(), rr).unwrap(), q(a, b));
            }
        }
    }
}
