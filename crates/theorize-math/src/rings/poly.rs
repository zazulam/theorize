//! Polynomials over 𝔽ₚ: arithmetic, Euclid, derivatives, square-free decomposition, distinct- and
//! equal-degree factorisation (Cantor–Zassenhaus with a seedable generator), Rabin's
//! irreducibility test, primitivity, counting irreducibles by the necklace formula, and the v1
//! formula parser.

use std::fmt;

use serde::{Deserialize, Serialize};

use super::arith::{addmod, divisors_from, inv_mod, mulmod, submod};
use super::primes::{factor, is_prime};
use super::rng::SplitMix64;
use super::{Result, RingError, check_enumerate};

/// A polynomial over 𝔽ₚ, coefficients lowest degree first, with no trailing zeros.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FpPoly {
    p: u64,
    coeffs: Vec<u64>,
}

/// f = lead · Π gᵉ with distinct monic irreducible g.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PolyFactorization {
    /// The leading coefficient.
    pub lead: u64,
    /// Monic irreducible factors with multiplicities, sorted by degree then coefficients.
    pub factors: Vec<(FpPoly, u32)>,
}

impl PolyFactorization {
    /// Multiply the factorisation back out.
    pub fn product(&self, p: u64) -> Result<FpPoly> {
        let mut r = FpPoly::constant(p, self.lead)?;
        for (g, e) in &self.factors {
            r = r.mul(&g.pow(*e as u64)?)?;
        }
        Ok(r)
    }

    /// Whether the factorised polynomial is irreducible.
    pub fn is_irreducible(&self) -> bool {
        self.factors.len() == 1 && self.factors[0].1 == 1
    }
}

// ---------- slice-level arithmetic (p prime, inputs reduced) ----------

fn trim(mut v: Vec<u64>) -> Vec<u64> {
    while v.last() == Some(&0) {
        v.pop();
    }
    v
}

fn s_add(a: &[u64], b: &[u64], p: u64) -> Vec<u64> {
    let n = a.len().max(b.len());
    trim(
        (0..n)
            .map(|i| addmod(*a.get(i).unwrap_or(&0), *b.get(i).unwrap_or(&0), p))
            .collect(),
    )
}

fn s_sub(a: &[u64], b: &[u64], p: u64) -> Vec<u64> {
    let n = a.len().max(b.len());
    trim(
        (0..n)
            .map(|i| submod(*a.get(i).unwrap_or(&0), *b.get(i).unwrap_or(&0), p))
            .collect(),
    )
}

fn s_scale(a: &[u64], c: u64, p: u64) -> Vec<u64> {
    trim(a.iter().map(|&x| mulmod(x, c, p)).collect())
}

fn s_mul(a: &[u64], b: &[u64], p: u64) -> Vec<u64> {
    if a.is_empty() || b.is_empty() {
        return Vec::new();
    }
    let mut r = vec![0u64; a.len() + b.len() - 1];
    for (i, &x) in a.iter().enumerate() {
        if x == 0 {
            continue;
        }
        for (j, &y) in b.iter().enumerate() {
            r[i + j] = addmod(r[i + j], mulmod(x, y, p), p);
        }
    }
    trim(r)
}

/// (q, r) with a = q·b + r; b must be nonzero.
fn s_divrem(a: &[u64], b: &[u64], p: u64) -> (Vec<u64>, Vec<u64>) {
    let db = b.len() - 1;
    let li = inv_mod(b[db], p).unwrap_or(1);
    let mut r = a.to_vec();
    if r.len() < b.len() {
        return (Vec::new(), trim(r));
    }
    let mut q = vec![0u64; r.len() - db];
    for k in (db..r.len()).rev() {
        let c = mulmod(r[k], li, p);
        if c == 0 {
            continue;
        }
        q[k - db] = c;
        for j in 0..=db {
            r[k - db + j] = submod(r[k - db + j], mulmod(c, b[j], p), p);
        }
    }
    r.truncate(db);
    (trim(q), trim(r))
}

fn s_rem(a: &[u64], b: &[u64], p: u64) -> Vec<u64> {
    s_divrem(a, b, p).1
}

fn s_monic(a: &[u64], p: u64) -> Vec<u64> {
    match a.last() {
        None => Vec::new(),
        Some(&l) => s_scale(a, inv_mod(l, p).unwrap_or(1), p),
    }
}

fn s_gcd(a: &[u64], b: &[u64], p: u64) -> Vec<u64> {
    let (mut a, mut b) = (a.to_vec(), b.to_vec());
    while !b.is_empty() {
        let r = s_rem(&a, &b, p);
        a = b;
        b = r;
    }
    s_monic(&a, p)
}

fn s_deriv(a: &[u64], p: u64) -> Vec<u64> {
    trim(
        a.iter()
            .enumerate()
            .skip(1)
            .map(|(i, &c)| mulmod((i as u64) % p, c, p))
            .collect(),
    )
}

fn s_powmod(base: &[u64], mut e: u128, m: &[u64], p: u64) -> Vec<u64> {
    let mut r = s_rem(&[1], m, p);
    let mut b = s_rem(base, m, p);
    while e > 0 {
        if e & 1 == 1 {
            r = s_rem(&s_mul(&r, &b, p), m, p);
        }
        e >>= 1;
        if e > 0 {
            b = s_rem(&s_mul(&b, &b, p), m, p);
        }
    }
    r
}

fn deg(a: &[u64]) -> isize {
    a.len() as isize - 1
}

/// x^(p^k) mod m.
fn frob_x(m: &[u64], p: u64, k: usize) -> Vec<u64> {
    let mut w = s_rem(&[0, 1], m, p);
    for _ in 0..k {
        w = s_powmod(&w, p as u128, m, p);
    }
    w
}

fn rabin_irreducible(f: &[u64], p: u64) -> bool {
    let n = deg(f);
    if n < 1 {
        return false;
    }
    if n == 1 {
        return true;
    }
    let n = n as usize;
    let f = s_monic(f, p);
    let x = s_rem(&[0, 1], &f, p);
    if frob_x(&f, p, n) != x {
        return false;
    }
    factor(n as u64).unwrap_or_default().iter().all(|&(q, _)| {
        deg(&s_gcd(
            &f,
            &s_sub(&frob_x(&f, p, n / q as usize), &[0, 1], p),
            p,
        )) == 0
    })
}

/// Square-free decomposition of a monic f: `(g, e)` with f = Π gᵉ, g square-free.
fn s_sqf(f: &[u64], p: u64) -> Vec<(Vec<u64>, u32)> {
    let f = s_monic(f, p);
    let mut out = Vec::new();
    if deg(&f) < 1 {
        return out;
    }
    let mut i = 1u32;
    let mut c = s_gcd(&f, &s_deriv(&f, p), p);
    let mut w = s_divrem(&f, &c, p).0;
    while deg(&w) > 0 {
        let y = s_gcd(&w, &c, p);
        let fac = s_divrem(&w, &y, p).0;
        if deg(&fac) > 0 {
            out.push((fac, i));
        }
        w = y;
        c = s_divrem(&c, &w, p).0;
        i += 1;
    }
    if deg(&c) > 0 {
        // c = g(x^p): take the p-th root coefficientwise (a^p = a in 𝔽ₚ).
        let root: Vec<u64> = c.iter().step_by(p as usize).copied().collect();
        for (g, e) in s_sqf(&root, p) {
            out.push((g, e * p as u32));
        }
    }
    out
}

/// Distinct-degree factorisation of a monic square-free f: `(h, d)` with h the product of the
/// irreducible factors of degree d.
fn s_ddf(f: &[u64], p: u64) -> Vec<(Vec<u64>, usize)> {
    let mut out = Vec::new();
    let mut g = s_monic(f, p);
    let mut w = vec![0, 1];
    let mut d = 0usize;
    while deg(&g) >= 2 * (d as isize + 1) {
        d += 1;
        w = s_powmod(&w, p as u128, &g, p);
        let h = s_gcd(&g, &s_sub(&w, &[0, 1], p), p);
        if deg(&h) > 0 {
            g = s_divrem(&g, &h, p).0;
            w = s_rem(&w, &g, p);
            out.push((h, d));
        }
    }
    if deg(&g) > 0 {
        let d = deg(&g) as usize;
        out.push((s_monic(&g, p), d));
    }
    out
}

/// Equal-degree splitting (Cantor–Zassenhaus) of a monic square-free h whose irreducible factors
/// all have degree d.
fn s_edf(h: &[u64], d: usize, p: u64, rng: &mut SplitMix64) -> Result<Vec<Vec<u64>>> {
    let n = deg(h);
    if n <= d as isize {
        return Ok(vec![s_monic(h, p)]);
    }
    let n = n as usize;
    for _ in 0..1000 {
        let r = trim((0..n).map(|_| rng.below(p)).collect());
        if deg(&r) < 1 {
            continue;
        }
        let t = if p == 2 {
            // Trace map r + r² + r⁴ + … + r^(2^(d−1)).
            let (mut t, mut s) = (r.clone(), r.clone());
            for _ in 1..d {
                s = s_rem(&s_mul(&s, &s, p), h, p);
                t = s_add(&t, &s, p);
            }
            t
        } else {
            // r^((p^d − 1)/2) = (r · r^p · … · r^(p^(d−1)))^((p − 1)/2).
            let (mut prod, mut s) = (s_rem(&r, h, p), s_rem(&r, h, p));
            for _ in 1..d {
                s = s_powmod(&s, p as u128, h, p);
                prod = s_rem(&s_mul(&prod, &s, p), h, p);
            }
            s_sub(&s_powmod(&prod, ((p - 1) / 2) as u128, h, p), &[1], p)
        };
        let g = s_gcd(h, &t, p);
        if deg(&g) > 0 && (deg(&g) as usize) < n {
            let mut v = s_edf(&g, d, p, rng)?;
            v.extend(s_edf(&s_divrem(h, &g, p).0, d, p, rng)?);
            return Ok(v);
        }
    }
    Err(RingError::Invalid(
        "equal-degree factorisation did not split (unlucky seed)".into(),
    ))
}

/// v1's order on polynomials: by degree, then coefficients from the top.
fn poly_key(a: &[u64]) -> (usize, Vec<u64>) {
    (a.len(), a.iter().rev().copied().collect())
}

// ---------- the public type ----------

fn check_prime(p: u64) -> Result<()> {
    if is_prime(p) {
        Ok(())
    } else {
        Err(RingError::NotPrime(p))
    }
}

impl FpPoly {
    /// The polynomial Σ cᵢ xⁱ over 𝔽ₚ (coefficients are reduced mod p; p must be prime).
    pub fn new(p: u64, coeffs: Vec<u64>) -> Result<Self> {
        check_prime(p)?;
        Ok(Self {
            p,
            coeffs: trim(coeffs.into_iter().map(|c| c % p).collect()),
        })
    }

    /// From signed integer coefficients, lowest degree first.
    pub fn from_i64(p: u64, coeffs: &[i64]) -> Result<Self> {
        check_prime(p)?;
        Ok(Self {
            p,
            coeffs: trim(
                coeffs
                    .iter()
                    .map(|&c| (c as i128).rem_euclid(p as i128) as u64)
                    .collect(),
            ),
        })
    }

    pub(crate) fn from_raw(p: u64, coeffs: Vec<u64>) -> Self {
        Self {
            p,
            coeffs: trim(coeffs),
        }
    }

    /// The zero polynomial.
    pub fn zero(p: u64) -> Result<Self> {
        Self::new(p, Vec::new())
    }

    /// The constant c.
    pub fn constant(p: u64, c: u64) -> Result<Self> {
        Self::new(p, vec![c])
    }

    /// The polynomial x.
    pub fn x(p: u64) -> Result<Self> {
        Self::new(p, vec![0, 1])
    }

    /// c·xᵏ.
    pub fn monomial(p: u64, c: u64, k: usize) -> Result<Self> {
        check_enumerate("degree", k as u128)?;
        let mut v = vec![0; k + 1];
        v[k] = c;
        Self::new(p, v)
    }

    /// The monic polynomial of degree n whose lower coefficients are the base-p digits of k
    /// (k = Σ cᵢ pⁱ): enumerating k = 0, 1, … lists the monic polynomials of degree n in v1's
    /// order (by c_{n−1}, then c_{n−2}, …).
    pub fn monic_from_index(p: u64, n: usize, mut k: u64) -> Result<Self> {
        check_prime(p)?;
        check_enumerate("degree", n as u128)?;
        let mut v = Vec::with_capacity(n + 1);
        for _ in 0..n {
            v.push(k % p);
            k /= p;
        }
        v.push(1);
        Ok(Self { p, coeffs: v })
    }

    /// The characteristic p.
    pub fn p(&self) -> u64 {
        self.p
    }

    /// The coefficients, lowest degree first (empty for 0).
    pub fn coeffs(&self) -> &[u64] {
        &self.coeffs
    }

    /// The coefficient of xⁱ.
    pub fn coeff(&self, i: usize) -> u64 {
        self.coeffs.get(i).copied().unwrap_or(0)
    }

    /// The degree, `None` for the zero polynomial.
    pub fn degree(&self) -> Option<usize> {
        self.coeffs.len().checked_sub(1)
    }

    /// Whether this is 0.
    pub fn is_zero(&self) -> bool {
        self.coeffs.is_empty()
    }

    /// Whether this is 1.
    pub fn is_one(&self) -> bool {
        self.coeffs == [1]
    }

    /// The leading coefficient (0 for the zero polynomial).
    pub fn leading_coeff(&self) -> u64 {
        self.coeffs.last().copied().unwrap_or(0)
    }

    /// Whether the leading coefficient is 1.
    pub fn is_monic(&self) -> bool {
        self.leading_coeff() == 1
    }

    /// The monic associate (0 stays 0).
    pub fn monic(&self) -> Self {
        Self {
            p: self.p,
            coeffs: s_monic(&self.coeffs, self.p),
        }
    }

    fn same(&self, o: &Self) -> Result<()> {
        if self.p == o.p {
            Ok(())
        } else {
            Err(RingError::Mismatch)
        }
    }

    /// self + o.
    pub fn add(&self, o: &Self) -> Result<Self> {
        self.same(o)?;
        Ok(Self::from_raw(
            self.p,
            s_add(&self.coeffs, &o.coeffs, self.p),
        ))
    }

    /// self − o.
    pub fn sub(&self, o: &Self) -> Result<Self> {
        self.same(o)?;
        Ok(Self::from_raw(
            self.p,
            s_sub(&self.coeffs, &o.coeffs, self.p),
        ))
    }

    /// −self.
    pub fn neg(&self) -> Self {
        Self::from_raw(self.p, s_sub(&[], &self.coeffs, self.p))
    }

    /// self · o.
    pub fn mul(&self, o: &Self) -> Result<Self> {
        self.same(o)?;
        Ok(Self::from_raw(
            self.p,
            s_mul(&self.coeffs, &o.coeffs, self.p),
        ))
    }

    /// c · self.
    pub fn scale(&self, c: u64) -> Self {
        Self::from_raw(self.p, s_scale(&self.coeffs, c % self.p, self.p))
    }

    /// selfᵉ.
    pub fn pow(&self, mut e: u64) -> Result<Self> {
        let mut r = vec![1u64];
        let mut b = self.coeffs.clone();
        let target = self.coeffs.len().saturating_sub(1) as u128 * e as u128;
        check_enumerate("degree", target)?;
        while e > 0 {
            if e & 1 == 1 {
                r = s_mul(&r, &b, self.p);
            }
            e >>= 1;
            if e > 0 {
                b = s_mul(&b, &b, self.p);
            }
        }
        Ok(Self::from_raw(self.p, r))
    }

    /// Division with remainder: self = q·d + r with deg r < deg d.
    pub fn div_rem(&self, d: &Self) -> Result<(Self, Self)> {
        self.same(d)?;
        if d.is_zero() {
            return Err(RingError::DivisionByZero);
        }
        let (q, r) = s_divrem(&self.coeffs, &d.coeffs, self.p);
        Ok((Self::from_raw(self.p, q), Self::from_raw(self.p, r)))
    }

    /// self mod d.
    pub fn rem(&self, d: &Self) -> Result<Self> {
        Ok(self.div_rem(d)?.1)
    }

    /// The monic gcd (0 if both are 0).
    pub fn gcd(&self, o: &Self) -> Result<Self> {
        self.same(o)?;
        Ok(Self::from_raw(
            self.p,
            s_gcd(&self.coeffs, &o.coeffs, self.p),
        ))
    }

    /// Bézout: `(g, s, t)` with g = s·self + t·o the monic gcd.
    pub fn xgcd(&self, o: &Self) -> Result<(Self, Self, Self)> {
        self.same(o)?;
        let p = self.p;
        let (mut r0, mut r1) = (self.coeffs.clone(), o.coeffs.clone());
        let (mut s0, mut s1, mut t0, mut t1) = (vec![1u64], Vec::new(), Vec::new(), vec![1u64]);
        while !r1.is_empty() {
            let (q, r) = s_divrem(&r0, &r1, p);
            (r0, r1) = (r1, r);
            let ns = s_sub(&s0, &s_mul(&q, &s1, p), p);
            (s0, s1) = (s1, ns);
            let nt = s_sub(&t0, &s_mul(&q, &t1, p), p);
            (t0, t1) = (t1, nt);
        }
        let c = r0.last().map_or(1, |&l| inv_mod(l, p).unwrap_or(1));
        Ok((
            Self::from_raw(p, s_scale(&r0, c, p)),
            Self::from_raw(p, s_scale(&s0, c, p)),
            Self::from_raw(p, s_scale(&t0, c, p)),
        ))
    }

    /// The formal derivative.
    pub fn derivative(&self) -> Self {
        Self::from_raw(self.p, s_deriv(&self.coeffs, self.p))
    }

    /// self(x) for x ∈ 𝔽ₚ (Horner).
    pub fn eval(&self, x: u64) -> u64 {
        let x = x % self.p;
        self.coeffs
            .iter()
            .rev()
            .fold(0, |s, &c| addmod(mulmod(s, x, self.p), c, self.p))
    }

    /// selfᵉ mod m.
    pub fn pow_mod(&self, e: u128, m: &Self) -> Result<Self> {
        self.same(m)?;
        if m.is_zero() {
            return Err(RingError::DivisionByZero);
        }
        Ok(Self::from_raw(
            self.p,
            s_powmod(&self.coeffs, e, &m.coeffs, self.p),
        ))
    }

    /// Whether the polynomial is irreducible over 𝔽ₚ (Rabin's test). Constants are not.
    pub fn is_irreducible(&self) -> bool {
        rabin_irreducible(&self.coeffs, self.p)
    }

    /// Whether the polynomial is square-free (gcd(f, f′) = 1).
    pub fn is_square_free(&self) -> bool {
        !self.is_zero() && deg(&s_gcd(&self.coeffs, &s_deriv(&self.coeffs, self.p), self.p)) == 0
    }

    /// Square-free decomposition of the monic associate: `(g, e)` with f/lead = Π gᵉ.
    pub fn square_free_decomposition(&self) -> Vec<(Self, u32)> {
        s_sqf(&self.coeffs, self.p)
            .into_iter()
            .map(|(g, e)| (Self::from_raw(self.p, g), e))
            .collect()
    }

    /// Distinct-degree factorisation of a square-free polynomial: `(h, d)` with h the product of
    /// its monic irreducible factors of degree d.
    pub fn distinct_degree_factorization(&self) -> Result<Vec<(Self, usize)>> {
        if !self.is_square_free() {
            return Err(RingError::Invalid(
                "distinct-degree factorisation needs a square-free polynomial".into(),
            ));
        }
        Ok(s_ddf(&self.coeffs, self.p)
            .into_iter()
            .map(|(h, d)| (Self::from_raw(self.p, h), d))
            .collect())
    }

    /// Equal-degree factorisation (Cantor–Zassenhaus) of a square-free polynomial whose
    /// irreducible factors all have degree d, using the given generator.
    pub fn equal_degree_factorization(&self, d: usize, rng: &mut SplitMix64) -> Result<Vec<Self>> {
        let n = self
            .degree()
            .ok_or(RingError::Invalid("the zero polynomial".into()))?;
        if d == 0 || n % d != 0 || !self.is_square_free() {
            return Err(RingError::Invalid(format!(
                "not a square-free product of degree-{d} factors"
            )));
        }
        let mut v: Vec<Self> = s_edf(&self.coeffs, d, self.p, rng)?
            .into_iter()
            .map(|h| Self::from_raw(self.p, h))
            .collect();
        v.sort_by_key(|g| poly_key(&g.coeffs));
        Ok(v)
    }

    /// Factorisation into monic irreducibles with a fixed default seed (deterministic).
    pub fn factor(&self) -> Result<PolyFactorization> {
        // v1 seeds with 12345 + 7p + 31·len.
        let seed = 12345u64
            .wrapping_add(self.p.wrapping_mul(7))
            .wrapping_add(31 * self.coeffs.len() as u64);
        self.factor_with_seed(seed)
    }

    /// Factorisation into monic irreducibles: square-free, then distinct-degree, then
    /// Cantor–Zassenhaus seeded with `seed`.
    pub fn factor_with_seed(&self, seed: u64) -> Result<PolyFactorization> {
        if self.is_zero() {
            return Err(RingError::Invalid("0 has no factorisation".into()));
        }
        let p = self.p;
        let mut rng = SplitMix64::new(seed);
        let mut mult: std::collections::BTreeMap<(usize, Vec<u64>), (Vec<u64>, u32)> =
            Default::default();
        for (g, e) in s_sqf(&self.coeffs, p) {
            for (h, d) in s_ddf(&g, p) {
                for u in s_edf(&h, d, p, &mut rng)? {
                    mult.entry(poly_key(&u)).or_insert((u, 0)).1 += e;
                }
            }
        }
        Ok(PolyFactorization {
            lead: self.leading_coeff(),
            factors: mult
                .into_values()
                .map(|(u, e)| (Self::from_raw(p, u), e))
                .collect(),
        })
    }

    /// The roots in 𝔽ₚ with multiplicities, from the linear factors.
    pub fn roots(&self) -> Result<Vec<(u64, u32)>> {
        let f = self.factor()?;
        let mut r: Vec<(u64, u32)> = f
            .factors
            .iter()
            .filter(|(g, _)| g.degree() == Some(1))
            .map(|(g, e)| (submod(0, g.coeff(0), self.p), *e))
            .collect();
        r.sort_unstable();
        Ok(r)
    }

    fn field_order_minus_one(&self) -> Result<u64> {
        let n = self.degree().unwrap_or(0) as u32;
        (self.p as u128)
            .checked_pow(n)
            .and_then(|q| u64::try_from(q - 1).ok())
            .ok_or(RingError::TooLarge {
                what: "pⁿ − 1",
                limit: u64::MAX as u128,
            })
    }

    /// The multiplicative order of x modulo an irreducible f with f(0) ≠ 0 (a divisor of pⁿ − 1).
    pub fn order_of_x(&self) -> Result<u64> {
        if !self.is_irreducible() {
            return Err(RingError::NotIrreducible);
        }
        if self.coeff(0) == 0 {
            return Err(RingError::NotInvertible("x mod a multiple of x".into()));
        }
        let q1 = self.field_order_minus_one()?;
        let f = self.monic();
        let mut o = q1;
        for (r, _) in factor(q1)? {
            while o % r == 0 && s_powmod(&[0, 1], (o / r) as u128, &f.coeffs, self.p) == [1] {
                o /= r;
            }
        }
        Ok(o)
    }

    /// Whether f is primitive: irreducible, and x generates (𝔽ₚ\[x\]/f)ˣ. Needs pⁿ − 1 < 2⁶⁴.
    pub fn is_primitive(&self) -> Result<bool> {
        if !self.is_irreducible() || self.coeff(0) == 0 {
            return Ok(false);
        }
        Ok(self.order_of_x()? == self.field_order_minus_one()?)
    }

    /// Parse sums and products of whole numbers and x, with ^, brackets, implicit
    /// multiplication and Unicode superscripts (as v1); coefficients are reduced mod p.
    /// The degree is limited to 1024.
    pub fn parse(src: &str, p: u64) -> Result<Self> {
        Self::parse_with_max_degree(src, p, 1024)
    }

    /// [`FpPoly::parse`] with an explicit degree limit (v1 uses 40).
    pub fn parse_with_max_degree(src: &str, p: u64, max_deg: usize) -> Result<Self> {
        check_prime(p)?;
        let mut s = String::new();
        let mut in_sup = false;
        for c in src.chars() {
            if let Some(d) = "⁰¹²³⁴⁵⁶⁷⁸⁹".chars().position(|x| x == c) {
                if !in_sup {
                    s.push('^');
                    in_sup = true;
                }
                s.push(char::from(b'0' + d as u8));
                continue;
            }
            in_sup = false;
            match c {
                '−' | '–' => s.push('-'),
                '·' | '×' => s.push('*'),
                'X' => s.push('x'),
                c if c.is_whitespace() => {}
                c => s.push(c),
            }
        }
        if s.is_empty() {
            return Err(RingError::Parse(
                "Type a polynomial in x, such as x^4 + x + 1.".into(),
            ));
        }
        let mut parser = Parser {
            s: s.chars().collect(),
            i: 0,
            p,
            max_deg,
            depth: 0,
        };
        let v = parser.expr()?;
        if let Some(c) = parser.peek() {
            return Err(RingError::Parse(format!("Unexpected “{c}”.")));
        }
        Ok(Self::from_raw(p, v))
    }
}

struct Parser {
    s: Vec<char>,
    i: usize,
    p: u64,
    max_deg: usize,
    depth: usize,
}

impl Parser {
    fn peek(&self) -> Option<char> {
        self.s.get(self.i).copied()
    }

    fn too_big(&self) -> RingError {
        RingError::Parse(format!("Keep the degree at most {}.", self.max_deg))
    }

    fn num(&mut self) -> String {
        let st = self.i;
        while self.peek().is_some_and(|c| c.is_ascii_digit()) {
            self.i += 1;
        }
        self.s[st..self.i].iter().collect()
    }

    fn expr(&mut self) -> Result<Vec<u64>> {
        let mut neg = false;
        if let Some(c @ ('+' | '-')) = self.peek() {
            neg = c == '-';
            self.i += 1;
        }
        let mut v = self.term()?;
        if neg {
            v = s_sub(&[], &v, self.p);
        }
        while let Some(o @ ('+' | '-')) = self.peek() {
            self.i += 1;
            let t = self.term()?;
            v = if o == '+' {
                s_add(&v, &t, self.p)
            } else {
                s_sub(&v, &t, self.p)
            };
        }
        Ok(v)
    }

    fn term(&mut self) -> Result<Vec<u64>> {
        let mut v = self.power()?;
        loop {
            match self.peek() {
                Some('*') => {
                    self.i += 1;
                    let r = self.power()?;
                    v = s_mul(&v, &r, self.p);
                }
                Some(c) if c == 'x' || c == '(' || c.is_ascii_digit() => {
                    let r = self.power()?;
                    v = s_mul(&v, &r, self.p);
                }
                _ => break,
            }
            if deg(&v) > self.max_deg as isize {
                return Err(self.too_big());
            }
        }
        Ok(v)
    }

    fn power(&mut self) -> Result<Vec<u64>> {
        let v = self.atom()?;
        if self.peek() != Some('^') {
            return Ok(v);
        }
        self.i += 1;
        let e = self.num();
        if e.is_empty() {
            return Err(RingError::Parse(
                "Exponents must be whole numbers, as in x^3.".into(),
            ));
        }
        let k: usize = e.parse().map_err(|_| self.too_big())?;
        if k.checked_mul(deg(&v).max(0) as usize)
            .is_none_or(|d| d > self.max_deg)
        {
            return Err(self.too_big());
        }
        let mut r = vec![1u64];
        if v.is_empty() && k > 0 {
            return Ok(Vec::new());
        }
        // Repeated squaring keeps large constant powers cheap.
        let (mut b, mut k) = (v, k);
        while k > 0 {
            if k & 1 == 1 {
                r = s_mul(&r, &b, self.p);
            }
            k >>= 1;
            if k > 0 {
                b = s_mul(&b, &b, self.p);
            }
        }
        Ok(r)
    }

    fn atom(&mut self) -> Result<Vec<u64>> {
        match self.peek() {
            Some('x') => {
                self.i += 1;
                Ok(vec![0, 1])
            }
            Some(c) if c.is_ascii_digit() => {
                let t = self.num();
                // Reduce the decimal string mod p digit by digit (it may be huge).
                let r = t.bytes().fold(0u64, |acc, d| {
                    addmod(
                        mulmod(acc, 10 % self.p, self.p),
                        (d - b'0') as u64 % self.p,
                        self.p,
                    )
                });
                Ok(trim(vec![r]))
            }
            Some('(') => {
                self.i += 1;
                self.depth += 1;
                if self.depth > 200 {
                    return Err(RingError::Parse("Brackets are nested too deeply.".into()));
                }
                let v = self.expr()?;
                self.depth -= 1;
                if self.peek() != Some(')') {
                    return Err(RingError::Parse("A bracket is not closed.".into()));
                }
                self.i += 1;
                Ok(v)
            }
            None => Err(RingError::Parse("The formula ends too early.".into())),
            Some(c) if c.is_alphabetic() => Err(RingError::Parse(format!(
                "Use x for the variable (found “{c}”)."
            ))),
            Some(c) => Err(RingError::Parse(format!("Unexpected “{c}”."))),
        }
    }
}

impl fmt::Display for FpPoly {
    /// Formats as, for example, `x^4 + 2x + 1` (`0` for the zero polynomial).
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut parts = Vec::new();
        for (k, &c) in self.coeffs.iter().enumerate().rev() {
            if c == 0 {
                continue;
            }
            let x = match k {
                0 => String::new(),
                1 => "x".into(),
                _ => format!("x^{k}"),
            };
            parts.push(if c == 1 && k > 0 {
                x
            } else {
                format!("{c}{x}")
            });
        }
        if parts.is_empty() {
            write!(f, "0")
        } else {
            write!(f, "{}", parts.join(" + "))
        }
    }
}

/// The number of monic irreducible polynomials of degree n over 𝔽ₚ, by the necklace formula
/// (1/n) Σ_{d | n} μ(d) p^(n/d).
pub fn count_monic_irreducibles(p: u64, n: u32) -> Result<u128> {
    check_prime(p)?;
    if n == 0 {
        return Ok(0);
    }
    let fac = factor(n as u64)?;
    let mut s: i128 = 0;
    for d in divisors_from(&fac) {
        let mu = super::arith::mobius(d)?;
        if mu == 0 {
            continue;
        }
        let t = (p as i128)
            .checked_pow((n as u64 / d) as u32)
            .ok_or(RingError::Overflow)?;
        s = if mu > 0 {
            s.checked_add(t)
        } else {
            s.checked_sub(t)
        }
        .ok_or(RingError::Overflow)?;
    }
    Ok((s / n as i128) as u128)
}

fn monic_count(p: u64, n: usize) -> Result<u64> {
    let q = (p as u128)
        .checked_pow(n as u32)
        .ok_or(RingError::Overflow)?;
    check_enumerate("number of monic polynomials", q)?;
    Ok(q as u64)
}

/// All monic irreducible polynomials of degree n over 𝔽ₚ, in v1's order (by brute force over
/// the pⁿ monic polynomials, so pⁿ ≤ [`super::MAX_ENUMERATE`]).
pub fn monic_irreducibles(p: u64, n: usize) -> Result<Vec<FpPoly>> {
    let q = monic_count(p, n)?;
    let mut v = Vec::new();
    for k in 0..q {
        let f = FpPoly::monic_from_index(p, n, k)?;
        if f.is_irreducible() {
            v.push(f);
        }
    }
    Ok(v)
}

/// The first monic irreducible of degree n ≥ 1 over 𝔽ₚ in v1's order (lower coefficients as a
/// base-p number k = Σ cᵢ pⁱ, smallest k first): e.g. x⁴ + x + 1 over 𝔽₂, x² + 1 over 𝔽₃.
pub fn first_irreducible(p: u64, n: usize) -> Result<FpPoly> {
    first_where(p, n, |f| Ok(f.is_irreducible()))
}

/// The first primitive polynomial of degree n ≥ 1 over 𝔽ₚ in the same order (needs pⁿ < 2⁶⁴).
///
/// This is a "Conway-like" choice: primitive and canonical, but without the compatibility
/// conditions that define true Conway polynomials.
pub fn first_primitive(p: u64, n: usize) -> Result<FpPoly> {
    first_where(p, n, |f| f.is_primitive())
}

fn first_where(p: u64, n: usize, ok: impl Fn(&FpPoly) -> Result<bool>) -> Result<FpPoly> {
    check_prime(p)?;
    if n == 0 {
        return Err(RingError::Invalid("the degree must be at least 1".into()));
    }
    // A primitive polynomial of every degree exists; the first is found quickly in practice,
    // but cap the search so bad input cannot loop for ever.
    let q = (p as u128)
        .checked_pow(n as u32)
        .unwrap_or(u128::MAX)
        .min(u64::MAX as u128) as u64;
    for k in 0..q.min(1 << 32) {
        let f = FpPoly::monic_from_index(p, n, k)?;
        if ok(&f)? {
            return Ok(f);
        }
    }
    Err(RingError::TooLarge {
        what: "search",
        limit: 1 << 32,
    })
}

/// All primitive polynomials of degree n over 𝔽ₚ (pⁿ ≤ [`super::MAX_ENUMERATE`]); there are
/// φ(pⁿ − 1)/n of them.
pub fn primitive_polynomials(p: u64, n: usize) -> Result<Vec<FpPoly>> {
    let mut v = Vec::new();
    for f in monic_irreducibles(p, n)? {
        if f.is_primitive()? {
            v.push(f);
        }
    }
    Ok(v)
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn poly(p: u64, c: &[i64]) -> FpPoly {
        FpPoly::from_i64(p, c).unwrap()
    }

    #[test]
    fn x4_plus_1_factors_everywhere() {
        let mut p = 2u64;
        while p < 200 {
            if is_prime(p) {
                let f = poly(p, &[1, 0, 0, 0, 1]);
                let fac = f.factor().unwrap();
                assert!(!fac.is_irreducible(), "x^4 + 1 over F_{p}");
                assert_eq!(fac.product(p).unwrap(), f);
                assert!(fac.factors.iter().all(|(g, _)| g.is_irreducible()));
            }
            p += 1;
        }
    }

    #[test]
    fn counting() {
        assert_eq!(count_monic_irreducibles(2, 4).unwrap(), 3);
        assert_eq!(monic_irreducibles(2, 4).unwrap().len(), 3);
        for p in [2u64, 3, 5, 7] {
            for n in 1..=5usize {
                if (p as u128).pow(n as u32) > 20_000 {
                    continue;
                }
                assert_eq!(
                    count_monic_irreducibles(p, n as u32).unwrap(),
                    monic_irreducibles(p, n).unwrap().len() as u128
                );
            }
        }
        assert_eq!(count_monic_irreducibles(2, 8).unwrap(), 30);
    }

    #[test]
    fn irreducibility_and_primitivity() {
        assert!(poly(3, &[1, 0, 1]).is_irreducible());
        assert!(!poly(5, &[1, 0, 1]).is_irreducible());
        assert!(poly(2, &[1, 1, 0, 0, 1]).is_primitive().unwrap());
        let f = poly(2, &[1, 1, 1, 1, 1]);
        assert!(f.is_irreducible());
        assert!(!f.is_primitive().unwrap());
        assert_eq!(f.order_of_x().unwrap(), 5);
        let aes = poly(2, &[1, 1, 0, 1, 1, 0, 0, 0, 1]);
        assert!(aes.is_irreducible());
        assert!(!aes.is_primitive().unwrap());
        assert_eq!(aes.order_of_x().unwrap(), 51);
        assert_eq!(first_irreducible(2, 4).unwrap(), poly(2, &[1, 1, 0, 0, 1]));
        assert_eq!(first_irreducible(3, 2).unwrap(), poly(3, &[1, 0, 1]));
        assert_eq!(first_primitive(3, 2).unwrap(), poly(3, &[2, 1, 1]));
        assert_eq!(primitive_polynomials(2, 4).unwrap().len(), 2);
        assert_eq!(primitive_polynomials(3, 2).unwrap().len(), 2);
        assert!(first_primitive(2, 32).unwrap().is_primitive().unwrap());
    }

    #[test]
    fn square_free_and_roots() {
        // (x + 1)^3 (x^2 + 1) over F_3.
        let f = poly(3, &[1, 1])
            .pow(3)
            .unwrap()
            .mul(&poly(3, &[1, 0, 1]))
            .unwrap();
        let sqf = f.square_free_decomposition();
        assert!(sqf.iter().any(|(g, e)| *e == 3 && *g == poly(3, &[1, 1])));
        assert_eq!(f.roots().unwrap(), vec![(2, 3)]);
        let g = FpPoly::parse("x^5 - x", 5).unwrap();
        assert_eq!(
            g.roots().unwrap(),
            vec![(0, 1), (1, 1), (2, 1), (3, 1), (4, 1)]
        );
        let h = FpPoly::parse("x^2 - 2", 5).unwrap();
        assert!(h.is_irreducible());
    }

    #[test]
    fn parser() {
        assert_eq!(
            FpPoly::parse("x⁴ + x + 1", 2).unwrap(),
            poly(2, &[1, 1, 0, 0, 1])
        );
        assert_eq!(
            FpPoly::parse("(x+1)^3 + x", 2).unwrap(),
            poly(2, &[1, 0, 1, 1])
        );
        assert_eq!(FpPoly::parse("2x·3", 7).unwrap(), poly(7, &[0, 6]));
        assert_eq!(FpPoly::parse("−x", 5).unwrap(), poly(5, &[0, 4]));
        assert!(FpPoly::parse("y + 1", 5).is_err());
        assert!(FpPoly::parse("(x + 1", 5).is_err());
        assert!(FpPoly::parse("x^99999999999999999999", 5).is_err());
        assert!(FpPoly::parse("", 5).is_err());
        assert!(FpPoly::parse(&"(".repeat(100_000), 5).is_err());
        assert_eq!(
            FpPoly::parse("12345678901234567890123", 7)
                .unwrap()
                .coeff(0),
            (12345678901234567890123u128 % 7) as u64
        );
        assert_eq!(poly(5, &[1, 2, 0, 1]).to_string(), "x^3 + 2x + 1");
    }

    #[test]
    fn errors() {
        assert!(FpPoly::new(4, vec![1]).is_err());
        let a = poly(3, &[1, 1]);
        let b = poly(5, &[1, 1]);
        assert_eq!(a.add(&b), Err(RingError::Mismatch));
        assert_eq!(
            a.div_rem(&FpPoly::zero(3).unwrap()),
            Err(RingError::DivisionByZero)
        );
        assert!(FpPoly::zero(3).unwrap().factor().is_err());
    }

    fn arb_poly(p: u64) -> impl Strategy<Value = FpPoly> {
        proptest::collection::vec(0..p, 0..12).prop_map(move |c| FpPoly::new(p, c).unwrap())
    }

    proptest! {
        #[test]
        fn division_identity(p in prop::sample::select(vec![2u64, 3, 5, 7, 13, 101]), seed in any::<u64>()) {
            let mut rng = SplitMix64::new(seed);
            let mk = |rng: &mut SplitMix64, len: usize| FpPoly::new(p, (0..len).map(|_| rng.below(p)).collect()).unwrap();
            let a = mk(&mut rng, 1 + (seed % 15) as usize);
            let b = mk(&mut rng, 1 + (seed % 7) as usize);
            prop_assume!(!b.is_zero());
            let (q, r) = a.div_rem(&b).unwrap();
            prop_assert_eq!(q.mul(&b).unwrap().add(&r).unwrap(), a.clone());
            prop_assert!(r.is_zero() || r.degree() < b.degree());
            let (g, s, t) = a.xgcd(&b).unwrap();
            prop_assert_eq!(s.mul(&a).unwrap().add(&t.mul(&b).unwrap()).unwrap(), g.clone());
            prop_assert_eq!(g, a.gcd(&b).unwrap());
        }

        #[test]
        fn cantor_zassenhaus_multiplies_back(f in prop_oneof![arb_poly(2), arb_poly(3), arb_poly(5), arb_poly(7), arb_poly(31)], seed in any::<u64>()) {
            prop_assume!(!f.is_zero());
            let fac = f.factor_with_seed(seed).unwrap();
            prop_assert_eq!(fac.product(f.p()).unwrap(), f.clone());
            for (g, _) in &fac.factors {
                prop_assert!(g.is_monic());
                prop_assert!(g.is_irreducible());
            }
        }
    }
}
