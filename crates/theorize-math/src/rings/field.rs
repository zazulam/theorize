//! Finite fields 𝔽_{pⁿ} = 𝔽ₚ\[x\]/(f) for irreducible f, and general quotient rings
//! 𝔽ₚ\[x\]/(f) for any f (which v1 also tabulates when f is reducible).
//!
//! Elements are coefficient vectors of length n in the basis 1, α, …, α^{n−1} (α the class of x).
//! When q = pⁿ is small, element k is also identified with its index k = Σ cᵢ pⁱ, which is how
//! tables, logarithms and orbits are reported.

use serde::{Deserialize, Serialize};

use super::arith::{addmod, divisors_from, submod};
use super::poly::{FpPoly, PolyFactorization, first_irreducible, first_primitive};
use super::primes::factor;
use super::{Result, RingError, check_enumerate, check_table};

/// An element of 𝔽_{pⁿ}: n coefficients, lowest first.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct GfElement {
    /// Coefficients of 1, α, …, α^{n−1}.
    pub coeffs: Vec<u64>,
}

/// The finite field 𝔽_{pⁿ} with a chosen irreducible modulus.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FiniteField {
    p: u64,
    n: usize,
    modulus: FpPoly,
    order: u128,
}

/// A subfield 𝔽_{p^d} ⊆ 𝔽_{pⁿ}, d | n.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Subfield {
    /// Its degree d over 𝔽ₚ.
    pub degree: usize,
    /// Its size p^d.
    pub order: u128,
    /// A generator of its multiplicative group: g^((q − 1)/(p^d − 1)) for the field generator g.
    pub generator: GfElement,
}

/// Discrete logarithm tables base a generator g.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogTables {
    /// The index of g.
    pub generator: u64,
    /// `exp[k]` = index of gᵏ, k = 0 … q − 2 (the antilog table).
    pub exp: Vec<u64>,
    /// `log[i]` = k with gᵏ = element i (`None` for 0).
    pub log: Vec<Option<u64>>,
}

/// An orbit of Frobenius a ↦ aᵖ: the roots of one monic irreducible over 𝔽ₚ.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrobeniusOrbit {
    /// Element indices a, aᵖ, a^{p²}, ….
    pub elements: Vec<u64>,
    /// The orbit length: the degree of the minimal polynomial.
    pub degree: usize,
    /// The minimal polynomial Π (x − c) over the orbit.
    pub minimal_polynomial: FpPoly,
}

fn pow_u128(p: u64, n: usize) -> Result<u128> {
    (p as u128)
        .checked_pow(u32::try_from(n).map_err(|_| RingError::Overflow)?)
        .ok_or(RingError::Overflow)
}

impl FiniteField {
    /// 𝔽_{pⁿ} built from the first primitive polynomial of degree n (when pⁿ − 1 < 2⁶⁴, so that
    /// α is a generator), otherwise from the first irreducible; see
    /// [`super::poly::first_primitive`].
    pub fn new(p: u64, n: usize) -> Result<Self> {
        let q = pow_u128(p, n)?;
        let f = if q - 1 <= u64::MAX as u128 {
            first_primitive(p, n)?
        } else {
            first_irreducible(p, n)?
        };
        Self::with_modulus(f)
    }

    /// 𝔽ₚ\[x\]/(f) for an irreducible f (made monic).
    pub fn with_modulus(f: FpPoly) -> Result<Self> {
        if !f.is_irreducible() {
            return Err(RingError::NotIrreducible);
        }
        let n = f.degree().unwrap_or(0);
        Ok(Self {
            p: f.p(),
            n,
            order: pow_u128(f.p(), n)?,
            modulus: f.monic(),
        })
    }

    /// The characteristic p.
    pub fn characteristic(&self) -> u64 {
        self.p
    }

    /// The degree n over 𝔽ₚ.
    pub fn degree(&self) -> usize {
        self.n
    }

    /// The number of elements q = pⁿ.
    pub fn order(&self) -> u128 {
        self.order
    }

    /// The monic irreducible modulus f.
    pub fn modulus(&self) -> &FpPoly {
        &self.modulus
    }

    fn check(&self, a: &GfElement) -> Result<()> {
        if a.coeffs.len() == self.n && a.coeffs.iter().all(|&c| c < self.p) {
            Ok(())
        } else {
            Err(RingError::Mismatch)
        }
    }

    fn padded(&self, mut v: Vec<u64>) -> GfElement {
        v.resize(self.n, 0);
        GfElement { coeffs: v }
    }

    /// 0.
    pub fn zero(&self) -> GfElement {
        self.padded(Vec::new())
    }

    /// 1.
    pub fn one(&self) -> GfElement {
        self.from_poly(&FpPoly::from_raw(self.p, vec![1]))
            .unwrap_or_else(|_| self.zero())
    }

    /// α, the class of x.
    pub fn alpha(&self) -> GfElement {
        self.from_poly(&FpPoly::from_raw(self.p, vec![0, 1]))
            .unwrap_or_else(|_| self.zero())
    }

    /// The constant c ∈ 𝔽ₚ.
    pub fn from_int(&self, c: i128) -> GfElement {
        self.padded(vec![c.rem_euclid(self.p as i128) as u64])
    }

    /// The class of a polynomial.
    pub fn from_poly(&self, g: &FpPoly) -> Result<GfElement> {
        Ok(self.padded(g.rem(&self.modulus)?.coeffs().to_vec()))
    }

    /// An element from coefficients (reduced mod p, then mod f).
    pub fn from_coeffs(&self, c: Vec<u64>) -> Result<GfElement> {
        self.from_poly(&FpPoly::new(self.p, c)?)
    }

    /// The element as a polynomial of degree < n.
    pub fn to_poly(&self, a: &GfElement) -> FpPoly {
        FpPoly::from_raw(self.p, a.coeffs.clone())
    }

    /// The element with index k = Σ cᵢ pⁱ (0 ≤ k < q).
    pub fn element(&self, mut k: u128) -> Result<GfElement> {
        if k >= self.order {
            return Err(RingError::Invalid(format!(
                "index {k} ≥ q = {}",
                self.order
            )));
        }
        let mut v = Vec::with_capacity(self.n);
        for _ in 0..self.n {
            v.push((k % self.p as u128) as u64);
            k /= self.p as u128;
        }
        Ok(GfElement { coeffs: v })
    }

    /// The index Σ cᵢ pⁱ of an element.
    pub fn index(&self, a: &GfElement) -> Result<u128> {
        self.check(a)?;
        Ok(a.coeffs
            .iter()
            .rev()
            .fold(0u128, |k, &c| k * self.p as u128 + c as u128))
    }

    /// a + b.
    pub fn add(&self, a: &GfElement, b: &GfElement) -> Result<GfElement> {
        self.check(a)?;
        self.check(b)?;
        Ok(GfElement {
            coeffs: a
                .coeffs
                .iter()
                .zip(&b.coeffs)
                .map(|(&x, &y)| addmod(x, y, self.p))
                .collect(),
        })
    }

    /// a − b.
    pub fn sub(&self, a: &GfElement, b: &GfElement) -> Result<GfElement> {
        self.check(a)?;
        self.check(b)?;
        Ok(GfElement {
            coeffs: a
                .coeffs
                .iter()
                .zip(&b.coeffs)
                .map(|(&x, &y)| submod(x, y, self.p))
                .collect(),
        })
    }

    /// −a.
    pub fn neg(&self, a: &GfElement) -> Result<GfElement> {
        self.sub(&self.zero(), a)
    }

    /// a · b.
    pub fn mul(&self, a: &GfElement, b: &GfElement) -> Result<GfElement> {
        self.check(a)?;
        self.check(b)?;
        self.from_poly(&self.to_poly(a).mul(&self.to_poly(b))?)
    }

    /// aᵉ (with 0⁰ = 1).
    pub fn pow(&self, a: &GfElement, e: u128) -> Result<GfElement> {
        self.check(a)?;
        self.from_poly(&self.to_poly(a).pow_mod(e, &self.modulus)?)
    }

    /// a⁻¹.
    pub fn inv(&self, a: &GfElement) -> Result<GfElement> {
        self.check(a)?;
        let pa = self.to_poly(a);
        if pa.is_zero() {
            return Err(RingError::DivisionByZero);
        }
        let (_, s, _) = pa.xgcd(&self.modulus)?;
        self.from_poly(&s)
    }

    /// a / b.
    pub fn div(&self, a: &GfElement, b: &GfElement) -> Result<GfElement> {
        self.mul(a, &self.inv(b)?)
    }

    /// The Frobenius automorphism a ↦ aᵖ.
    pub fn frobenius(&self, a: &GfElement) -> Result<GfElement> {
        self.pow(a, self.p as u128)
    }

    /// The conjugates a, aᵖ, a^{p²}, … (the Frobenius orbit, without repetition).
    pub fn conjugates(&self, a: &GfElement) -> Result<Vec<GfElement>> {
        let mut v = vec![a.clone()];
        let mut x = self.frobenius(a)?;
        while &x != a {
            v.push(x.clone());
            x = self.frobenius(&x)?;
        }
        Ok(v)
    }

    /// The minimal polynomial of a over 𝔽ₚ: Π (x − c) over the conjugates c.
    pub fn minimal_polynomial(&self, a: &GfElement) -> Result<FpPoly> {
        // Multiply out with coefficients in the field; the result has coefficients in 𝔽ₚ.
        let mut m: Vec<GfElement> = vec![self.one()];
        for c in self.conjugates(a)? {
            let nc = self.neg(&c)?;
            let mut next = vec![self.zero(); m.len() + 1];
            for (i, mi) in m.iter().enumerate() {
                next[i + 1] = self.add(&next[i + 1], mi)?;
                next[i] = self.add(&next[i], &self.mul(mi, &nc)?)?;
            }
            m = next;
        }
        FpPoly::new(
            self.p,
            m.iter()
                .map(|e| e.coeffs.first().copied().unwrap_or(0))
                .collect(),
        )
    }

    /// The degree of a over 𝔽ₚ: the smallest d with a ∈ 𝔽_{p^d}.
    pub fn element_degree(&self, a: &GfElement) -> Result<usize> {
        Ok(self.conjugates(a)?.len())
    }

    /// Whether a lies in the subfield 𝔽_{p^d} (a^{p^d} = a).
    pub fn in_subfield(&self, a: &GfElement, d: usize) -> Result<bool> {
        Ok(d > 0 && self.n.is_multiple_of(d) && d.is_multiple_of(self.element_degree(a)?))
    }

    /// The trace Σ a^{pⁱ} (i < n), an element of 𝔽ₚ.
    pub fn trace(&self, a: &GfElement) -> Result<u64> {
        let mut s = self.zero();
        let mut x = a.clone();
        for _ in 0..self.n {
            s = self.add(&s, &x)?;
            x = self.frobenius(&x)?;
        }
        Ok(s.coeffs.first().copied().unwrap_or(0))
    }

    /// The norm Π a^{pⁱ} = a^((q − 1)/(p − 1)), an element of 𝔽ₚ.
    pub fn norm(&self, a: &GfElement) -> Result<u64> {
        let e = (self.order - 1) / (self.p as u128 - 1);
        Ok(self.pow(a, e)?.coeffs.first().copied().unwrap_or(0))
    }

    fn q_minus_1(&self) -> Result<u64> {
        u64::try_from(self.order - 1).map_err(|_| RingError::TooLarge {
            what: "q − 1",
            limit: u64::MAX as u128,
        })
    }

    /// The multiplicative order of a ≠ 0 (needs q − 1 < 2⁶⁴).
    pub fn multiplicative_order(&self, a: &GfElement) -> Result<u64> {
        self.check(a)?;
        if a.coeffs.iter().all(|&c| c == 0) {
            return Err(RingError::DivisionByZero);
        }
        let q1 = self.q_minus_1()?;
        let one = self.one();
        let mut o = q1;
        for (r, _) in factor(q1)? {
            while o % r == 0 && self.pow(a, (o / r) as u128)? == one {
                o /= r;
            }
        }
        Ok(o)
    }

    /// Whether a generates the multiplicative group.
    pub fn is_primitive(&self, a: &GfElement) -> Result<bool> {
        if a.coeffs.iter().all(|&c| c == 0) {
            return Ok(false);
        }
        Ok(self.multiplicative_order(a)? == self.q_minus_1()?)
    }

    /// v1's generator: α if the modulus is primitive, otherwise the primitive element of
    /// smallest index.
    pub fn generator(&self) -> Result<GfElement> {
        let a = self.alpha();
        if self.n > 1 && self.is_primitive(&a)? {
            return Ok(a);
        }
        let mut k = 1u128;
        while k < self.order {
            let e = self.element(k)?;
            if self.is_primitive(&e)? {
                return Ok(e);
            }
            k += 1;
        }
        Err(RingError::Invalid("no generator found".into()))
    }

    /// All primitive elements, by index (q ≤ [`super::MAX_ENUMERATE`]); there are φ(q − 1).
    pub fn primitive_elements(&self) -> Result<Vec<u64>> {
        let t = self.log_tables()?;
        let q1 = self.q_minus_1()?;
        Ok({
            let mut v: Vec<u64> = (0..q1)
                .filter(|&k| super::arith::gcd(k, q1) == 1)
                .map(|k| t.exp[k as usize])
                .collect();
            v.sort_unstable();
            v
        })
    }

    /// The subfields 𝔽_{p^d}, one per divisor d of n, with generators.
    pub fn subfields(&self) -> Result<Vec<Subfield>> {
        let g = self.generator()?;
        let mut out = Vec::new();
        for d in divisors_from(&factor(self.n as u64)?) {
            let order = pow_u128(self.p, d as usize)?;
            let generator = self.pow(&g, (self.order - 1) / (order - 1))?;
            out.push(Subfield {
                degree: d as usize,
                order,
                generator,
            });
        }
        Ok(out)
    }

    /// The subfield lattice: inclusions (d, e) with e/d prime, i.e. 𝔽_{p^d} ⊂ 𝔽_{p^e} maximal.
    pub fn subfield_lattice(&self) -> Result<Vec<(usize, usize)>> {
        let ds = divisors_from(&factor(self.n as u64)?);
        let mut edges = Vec::new();
        for &d in &ds {
            for &e in &ds {
                if e > d && e % d == 0 && super::primes::is_prime(e / d) {
                    edges.push((d as usize, e as usize));
                }
            }
        }
        Ok(edges)
    }

    /// The indices of the elements of 𝔽_{p^d} (d | n): 0 and the powers of
    /// g^((q − 1)/(p^d − 1)).
    pub fn subfield_elements(&self, d: usize) -> Result<Vec<u64>> {
        if d == 0 || !self.n.is_multiple_of(d) {
            return Err(RingError::Invalid(format!(
                "{d} does not divide {}",
                self.n
            )));
        }
        let t = self.log_tables()?;
        let step = ((self.order - 1) / (pow_u128(self.p, d)? - 1)) as usize;
        let mut v: Vec<u64> = std::iter::once(0)
            .chain(t.exp.iter().step_by(step).copied())
            .collect();
        v.sort_unstable();
        Ok(v)
    }

    fn small_order(&self, cap: fn(&'static str, u128) -> Result<()>) -> Result<u64> {
        cap("field order", self.order)?;
        Ok(self.order as u64)
    }

    /// Log and antilog tables base [`FiniteField::generator`] (q ≤ [`super::MAX_ENUMERATE`]).
    pub fn log_tables(&self) -> Result<LogTables> {
        let q = self.small_order(check_enumerate)?;
        let g = self.generator()?;
        let gi = self.index(&g)? as u64;
        let mut exp = Vec::with_capacity(q as usize - 1);
        let mut log = vec![None; q as usize];
        let mut x = self.one();
        for k in 0..q - 1 {
            let i = self.index(&x)? as u64;
            exp.push(i);
            log[i as usize] = Some(k);
            x = self.mul(&x, &g)?;
        }
        Ok(LogTables {
            generator: gi,
            exp,
            log,
        })
    }

    /// The addition table on indices (q ≤ [`super::MAX_TABLE`]).
    pub fn addition_table(&self) -> Result<Vec<Vec<u64>>> {
        let q = self.small_order(check_table)?;
        let els: Vec<GfElement> = (0..q)
            .map(|k| self.element(k as u128))
            .collect::<Result<_>>()?;
        els.iter()
            .map(|a| {
                els.iter()
                    .map(|b| Ok(self.index(&self.add(a, b)?)? as u64))
                    .collect()
            })
            .collect()
    }

    /// The multiplication table on indices (q ≤ [`super::MAX_TABLE`]), via logarithms.
    pub fn multiplication_table(&self) -> Result<Vec<Vec<u64>>> {
        let q = self.small_order(check_table)?;
        let t = self.log_tables()?;
        let q1 = q - 1;
        Ok((0..q as usize)
            .map(|a| {
                (0..q as usize)
                    .map(|b| match (t.log[a], t.log[b]) {
                        (Some(x), Some(y)) => t.exp[((x + y) % q1) as usize],
                        _ => 0,
                    })
                    .collect()
            })
            .collect())
    }

    /// The Frobenius orbits on all elements with their minimal polynomials, sorted as in v1
    /// (by degree, then by the logarithm of the first element; 0 first).
    /// q ≤ [`super::MAX_ENUMERATE`].
    pub fn frobenius_orbits(&self) -> Result<Vec<FrobeniusOrbit>> {
        let q = self.small_order(check_enumerate)?;
        let t = self.log_tables()?;
        let mut seen = vec![false; q as usize];
        let mut orbits = Vec::new();
        for k in 0..q {
            if seen[k as usize] {
                continue;
            }
            let a = self.element(k as u128)?;
            let conj = self.conjugates(&a)?;
            let elements: Vec<u64> = conj
                .iter()
                .map(|c| self.index(c).map(|i| i as u64))
                .collect::<Result<_>>()?;
            for &e in &elements {
                seen[e as usize] = true;
            }
            orbits.push(FrobeniusOrbit {
                degree: elements.len(),
                minimal_polynomial: self.minimal_polynomial(&a)?,
                elements,
            });
        }
        orbits.sort_by_key(|o| {
            (
                o.degree,
                t.log[o.elements[0] as usize].map_or(-1, |l| l as i128),
            )
        });
        Ok(orbits)
    }
}

/// The quotient ring 𝔽ₚ\[x\]/(f) for any f of degree ≥ 1 (a field exactly when f is
/// irreducible), with elements indexed by k = Σ cᵢ pⁱ.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PolyQuotientRing {
    p: u64,
    modulus: FpPoly,
    n: usize,
    size: u64,
}

impl PolyQuotientRing {
    /// 𝔽ₚ\[x\]/(f) (f is made monic); q = pⁿ ≤ [`super::MAX_ENUMERATE`].
    pub fn new(f: FpPoly) -> Result<Self> {
        let n = match f.degree() {
            Some(n) if n >= 1 => n,
            _ => {
                return Err(RingError::Invalid(
                    "the modulus must have degree at least 1".into(),
                ));
            }
        };
        let q = pow_u128(f.p(), n)?;
        check_enumerate("ring size", q)?;
        Ok(Self {
            p: f.p(),
            modulus: f.monic(),
            n,
            size: q as u64,
        })
    }

    /// The number of elements pⁿ.
    pub fn size(&self) -> u64 {
        self.size
    }

    /// The monic modulus.
    pub fn modulus(&self) -> &FpPoly {
        &self.modulus
    }

    /// Whether the ring is a field (f irreducible).
    pub fn is_field(&self) -> bool {
        self.modulus.is_irreducible()
    }

    /// The element with index k as a polynomial of degree < n.
    pub fn element(&self, mut k: u64) -> Result<FpPoly> {
        if k >= self.size {
            return Err(RingError::Invalid(format!("index {k} ≥ {}", self.size)));
        }
        let mut v = Vec::with_capacity(self.n);
        for _ in 0..self.n {
            v.push(k % self.p);
            k /= self.p;
        }
        Ok(FpPoly::from_raw(self.p, v))
    }

    /// The index of (the reduction of) a polynomial.
    pub fn index(&self, g: &FpPoly) -> Result<u64> {
        let r = g.rem(&self.modulus)?;
        Ok(r.coeffs().iter().rev().fold(0u64, |k, &c| k * self.p + c))
    }

    /// The product of elements with indices a and b.
    pub fn mul(&self, a: u64, b: u64) -> Result<u64> {
        self.index(&self.element(a)?.mul(&self.element(b)?)?)
    }

    /// The sum of elements with indices a and b.
    pub fn add(&self, a: u64, b: u64) -> Result<u64> {
        self.index(&self.element(a)?.add(&self.element(b)?)?)
    }

    /// The multiplication table (q ≤ [`super::MAX_TABLE`]).
    pub fn multiplication_table(&self) -> Result<Vec<Vec<u64>>> {
        check_table("ring size", self.size as u128)?;
        (0..self.size)
            .map(|a| (0..self.size).map(|b| self.mul(a, b)).collect())
            .collect()
    }

    /// The addition table (q ≤ [`super::MAX_TABLE`]).
    pub fn addition_table(&self) -> Result<Vec<Vec<u64>>> {
        check_table("ring size", self.size as u128)?;
        let p = self.p;
        Ok((0..self.size)
            .map(|a| {
                (0..self.size)
                    .map(|b| {
                        // Digit-wise addition mod p.
                        let (mut x, mut y, mut r, mut w) = (a, b, 0u64, 1u64);
                        for _ in 0..self.n {
                            r += addmod(x % p, y % p, p) * w;
                            x /= p;
                            y /= p;
                            w = w.saturating_mul(p);
                        }
                        r
                    })
                    .collect()
            })
            .collect())
    }

    /// Whether element a is a unit (gcd with f is 1).
    pub fn is_unit(&self, a: u64) -> Result<bool> {
        Ok(self.element(a)?.gcd(&self.modulus)?.is_one())
    }

    /// The indices of the units.
    pub fn units(&self) -> Result<Vec<u64>> {
        (0..self.size)
            .filter_map(|a| self.is_unit(a).map(|u| u.then_some(a)).transpose())
            .collect()
    }

    /// The indices of the nonzero zero divisors.
    pub fn zero_divisors(&self) -> Result<Vec<u64>> {
        (1..self.size)
            .filter_map(|a| self.is_unit(a).map(|u| (!u).then_some(a)).transpose())
            .collect()
    }

    /// The CRT decomposition 𝔽ₚ\[x\]/(f) ≅ Π 𝔽ₚ\[x\]/(gᵉ) as the factorisation of f.
    pub fn crt_decomposition(&self) -> Result<PolyFactorization> {
        self.modulus.factor()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn poly(p: u64, c: &[i64]) -> FpPoly {
        FpPoly::from_i64(p, c).unwrap()
    }

    fn mul_index(f: &FiniteField, a: u64, b: u64) -> Result<u64> {
        Ok(f.index(&f.mul(&f.element(a as u128)?, &f.element(b as u128)?)?)? as u64)
    }

    #[test]
    fn f9() {
        let f = FiniteField::with_modulus(poly(3, &[1, 0, 1])).unwrap();
        assert_eq!(f.order(), 9);
        let prims = f.primitive_elements().unwrap();
        assert_eq!(prims.len(), 4);
        let t = f.log_tables().unwrap();
        assert_eq!(t.exp.len(), 8);
        // α = x has α² = −1, order 4: not primitive; the generator is something else.
        assert_eq!(f.multiplicative_order(&f.alpha()).unwrap(), 4);
        assert!(!f.is_primitive(&f.alpha()).unwrap());
        assert_eq!(f.multiplicative_order(&f.generator().unwrap()).unwrap(), 8);
        let subs = f.subfields().unwrap();
        assert_eq!(subs.iter().map(|s| s.order).collect::<Vec<_>>(), vec![3, 9]);
        assert_eq!(f.subfield_elements(1).unwrap(), vec![0, 1, 2]);
        assert_eq!(f.subfield_lattice().unwrap(), vec![(1, 2)]);
        // Every element's minimal polynomial is irreducible and has it as a root.
        for k in 0..9 {
            let a = f.element(k).unwrap();
            let m = f.minimal_polynomial(&a).unwrap();
            assert!(m.is_irreducible());
            // Evaluate m at a.
            let mut acc = f.zero();
            for &c in m.coeffs().iter().rev() {
                acc = f
                    .add(&f.mul(&acc, &a).unwrap(), &f.from_int(c as i128))
                    .unwrap();
            }
            assert_eq!(acc, f.zero());
        }
    }

    #[test]
    fn arithmetic_and_frobenius() {
        let f = FiniteField::new(2, 4).unwrap();
        assert_eq!(f.modulus(), &poly(2, &[1, 1, 0, 0, 1]));
        assert_eq!(f.generator().unwrap(), f.alpha());
        for k in 1..16u128 {
            let a = f.element(k).unwrap();
            assert_eq!(f.mul(&a, &f.inv(&a).unwrap()).unwrap(), f.one());
            assert_eq!(f.pow(&a, 15).unwrap(), f.one());
        }
        assert!(f.inv(&f.zero()).is_err());
        let orbits = f.frobenius_orbits().unwrap();
        let by_degree = |d| orbits.iter().filter(|o| o.degree == d).count();
        // 0 and 1 (degree 1), one orbit of degree 2 (𝔽₄ \ 𝔽₂), three of degree 4.
        assert_eq!((by_degree(1), by_degree(2), by_degree(4)), (2, 1, 3));
        let t = f.multiplication_table().unwrap();
        for a in 0..16u64 {
            for b in 0..16u64 {
                assert_eq!(t[a as usize][b as usize], mul_index(&f, a, b).unwrap());
            }
        }
        let a = f.alpha();
        assert_eq!(f.trace(&a).unwrap(), 0);
        assert_eq!(f.norm(&a).unwrap(), 1);
        assert!(FiniteField::with_modulus(poly(5, &[1, 0, 1])).is_err());
        let big = FiniteField::new(3, 50).unwrap();
        let x = big.alpha();
        assert_eq!(big.pow(&x, big.order() - 1).unwrap(), big.one());
    }

    #[test]
    fn aes_field() {
        let f = FiniteField::with_modulus(poly(2, &[1, 1, 0, 1, 1, 0, 0, 0, 1])).unwrap();
        // The AES inverse of 0x53 is 0xCA.
        let a = f.element(0x53).unwrap();
        assert_eq!(f.index(&f.inv(&a).unwrap()).unwrap(), 0xCA);
        assert_eq!(f.multiplicative_order(&f.alpha()).unwrap(), 51);
        assert_eq!(f.index(&f.generator().unwrap()).unwrap(), 3);
        assert_eq!(f.subfields().unwrap().len(), 4);
    }

    #[test]
    fn quotient_ring() {
        let r = PolyQuotientRing::new(poly(3, &[1, 0, 0, 0, 1])).unwrap();
        assert!(!r.is_field());
        assert_eq!(r.size(), 81);
        // x⁴ + 1 = (x² + x + 2)(x² + 2x + 2) over 𝔽₃: units = 81 − 9 − 9 + 1 = 64.
        assert_eq!(r.units().unwrap().len(), 64);
        assert_eq!(r.crt_decomposition().unwrap().factors.len(), 2);
        let t = r.multiplication_table().unwrap();
        assert_eq!(t[1][5], 5);
        let add = r.addition_table().unwrap();
        for a in 0..81u64 {
            for b in 0..81u64 {
                assert_eq!(add[a as usize][b as usize], r.add(a, b).unwrap());
            }
        }
    }
}
