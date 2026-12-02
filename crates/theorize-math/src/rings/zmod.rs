//! The ring ℤ/nℤ: operation tables, units, zero divisors, idempotents, nilpotents, ideals, the
//! Chinese remainder theorem, the structure of the unit group, power maps and discrete logarithms.

use serde::{Deserialize, Serialize};

use super::arith::{
    addmod, divisors_from, gcd, inv_mod, lambda_from, mulmod, order_with_lambda, phi_from, powmod,
    submod,
};
use super::primes::{Factorization, factor, is_prime};
use super::{Result, RingError, check_enumerate, check_table};

/// Whether an element is zero, a unit or a (nonzero) zero divisor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ElementKind {
    /// The zero element.
    Zero,
    /// An invertible element.
    Unit,
    /// A nonzero element with a·b = 0 for some nonzero b.
    ZeroDivisor,
}

/// The ring ℤ/nℤ for n ≥ 1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Zmod {
    n: u64,
    factorization: Factorization,
}

/// Everything v1's inspector says about one element of ℤ/nℤ.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ElementInfo {
    /// The element, reduced.
    pub value: u64,
    /// Zero, unit or zero divisor.
    pub kind: ElementKind,
    /// The additive order n / gcd(a, n).
    pub additive_order: u64,
    /// The inverse, for a unit.
    pub inverse: Option<u64>,
    /// The multiplicative order, for a unit.
    pub multiplicative_order: Option<u64>,
    /// Whether the element generates the unit group.
    pub is_primitive_root: bool,
    /// Whether a² = a.
    pub is_idempotent: bool,
    /// The least k with aᵏ = 0, for a nilpotent a.
    pub nilpotency_index: Option<u32>,
    /// The generator gcd(a, n) of the principal ideal (a).
    pub ideal_generator: u64,
}

/// One cyclic-decomposition factor of the unit group coming from a prime power of n.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrimePowerUnits {
    /// The prime.
    pub p: u64,
    /// Its exponent in n.
    pub k: u32,
    /// pᵏ.
    pub q: u64,
    /// Orders of cyclic groups with (ℤ/pᵏ)ˣ ≅ Π Z_m: `[]`, `[2]`, `[2, 2^(k−2)]` for p = 2 and
    /// `[(p−1)p^(k−1)]` for odd p.
    pub cyclic: Vec<u64>,
}

/// The structure of (ℤ/nℤ)ˣ as a finite abelian group.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnitGroupStructure {
    /// n.
    pub n: u64,
    /// The order φ(n).
    pub order: u64,
    /// The exponent λ(n).
    pub exponent: u64,
    /// Whether the group is cyclic.
    pub cyclic: bool,
    /// The decomposition by the CRT, one entry per prime power of n.
    pub crt: Vec<PrimePowerUnits>,
    /// Primary (elementary divisor) decomposition: prime powers, in increasing order.
    pub primary: Vec<u64>,
    /// Invariant factors d₁ | d₂ | … (each > 1), so the group is Z_{d₁} × Z_{d₂} × ….
    pub invariant_factors: Vec<u64>,
}

impl UnitGroupStructure {
    /// The invariant-factor decomposition as text, such as "Z₂ × Z₂" or "1".
    pub fn describe(&self) -> String {
        if self.invariant_factors.is_empty() {
            return "1".into();
        }
        self.invariant_factors
            .iter()
            .map(|d| format!("Z{}", subscript(*d)))
            .collect::<Vec<_>>()
            .join(" × ")
    }
}

fn subscript(k: u64) -> String {
    k.to_string()
        .chars()
        .map(|c| char::from_u32(0x2080 + c.to_digit(10).unwrap_or(0)).unwrap_or(c))
        .collect()
}

/// An ideal (d) = dℤ/nℤ of ℤ/nℤ, one for each divisor d of n.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ZmodIdeal {
    /// The generator d, a divisor of n (d = n is the zero ideal).
    pub generator: u64,
    /// The number of elements n/d.
    pub size: u64,
    /// The quotient is ℤ/dℤ.
    pub quotient: u64,
    /// Maximal (equivalently prime, here): d is prime.
    pub maximal: bool,
    /// Whether this is the nilradical (rad(n)).
    pub nilradical: bool,
}

/// The lattice of ideals of ℤ/nℤ (the divisor lattice of n), with v1's layout data.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IdealLattice {
    /// The ideals, by increasing generator.
    pub ideals: Vec<ZmodIdeal>,
    /// Covering relations `(d, d·p)`: (d·p) ⊂ (d) with nothing in between.
    pub edges: Vec<(u64, u64)>,
    /// For each ideal, the number of prime factors of d with multiplicity (its depth in the
    /// Hasse diagram, the whole ring at depth 0).
    pub depth: Vec<u32>,
}

/// The power map x ↦ xᵏ on (ℤ/nℤ)ˣ as a functional graph.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PowerMap {
    /// The exponent k.
    pub k: u64,
    /// The units in increasing order (the graph's vertices).
    pub units: Vec<u64>,
    /// `image[i]` = index into `units` of `units[i]ᵏ`.
    pub image: Vec<usize>,
    /// Whether `units[i]` lies on a cycle.
    pub periodic: Vec<bool>,
    /// The cycles, as index lists.
    pub cycles: Vec<Vec<usize>>,
    /// The number of k-th powers.
    pub image_size: usize,
    /// The number of x with xᵏ = 1.
    pub kernel_size: usize,
    /// Whether the map is a permutation (gcd(k, λ(n)) = 1).
    pub bijective: bool,
}

/// Discrete logarithms base a primitive root.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DlogTable {
    /// The primitive root g.
    pub generator: u64,
    /// `powers[k] = gᵏ` for k = 0, …, φ(n) − 1.
    pub powers: Vec<u64>,
    /// `index[a] = ind_g a` for units a, `None` for non-units (length n).
    pub index: Vec<Option<u64>>,
}

impl Zmod {
    /// The ring ℤ/nℤ (n ≥ 1).
    pub fn new(n: u64) -> Result<Self> {
        if n == 0 {
            return Err(RingError::ZeroModulus);
        }
        Ok(Self {
            n,
            factorization: factor(n)?,
        })
    }

    /// The modulus n.
    pub fn modulus(&self) -> u64 {
        self.n
    }

    /// The prime factorisation of n.
    pub fn factorization(&self) -> &Factorization {
        &self.factorization
    }

    /// Reduce an integer.
    pub fn reduce(&self, a: i128) -> u64 {
        a.rem_euclid(self.n as i128) as u64
    }

    /// a + b.
    pub fn add(&self, a: u64, b: u64) -> u64 {
        addmod(a, b, self.n)
    }

    /// a − b.
    pub fn sub(&self, a: u64, b: u64) -> u64 {
        submod(a, b, self.n)
    }

    /// −a.
    pub fn neg(&self, a: u64) -> u64 {
        submod(0, a, self.n)
    }

    /// a · b.
    pub fn mul(&self, a: u64, b: u64) -> u64 {
        mulmod(a, b, self.n)
    }

    /// aᵉ.
    pub fn pow(&self, a: u64, e: u64) -> u64 {
        powmod(a, e as u128, self.n)
    }

    /// a⁻¹, if a is a unit.
    pub fn inv(&self, a: u64) -> Result<u64> {
        inv_mod(a % self.n, self.n)
            .ok_or_else(|| RingError::NotInvertible(format!("{a} mod {}", self.n)))
    }

    /// φ(n), the number of units.
    pub fn phi(&self) -> u64 {
        phi_from(&self.factorization)
    }

    /// λ(n), the exponent of the unit group.
    pub fn carmichael(&self) -> u64 {
        // λ(n) ≤ φ(n) < n, so the lcm cannot overflow.
        lambda_from(&self.factorization).unwrap_or(0)
    }

    /// rad(n), the generator of the nilradical.
    pub fn radical(&self) -> u64 {
        self.factorization.iter().map(|&(p, _)| p).product()
    }

    /// Whether ℤ/nℤ is a field (n prime).
    pub fn is_field(&self) -> bool {
        is_prime(self.n)
    }

    /// Whether ℤ/nℤ is local (n a prime power): one maximal ideal.
    pub fn is_local(&self) -> bool {
        self.factorization.len() == 1
    }

    /// Zero, unit or zero divisor.
    pub fn kind(&self, a: u64) -> ElementKind {
        let a = a % self.n;
        if a == 0 {
            ElementKind::Zero
        } else if gcd(a, self.n) == 1 {
            ElementKind::Unit
        } else {
            ElementKind::ZeroDivisor
        }
    }

    fn check_enum(&self) -> Result<()> {
        check_enumerate("modulus", self.n as u128)
    }

    /// The addition table (n ≤ [`super::MAX_TABLE`]).
    pub fn addition_table(&self) -> Result<Vec<Vec<u64>>> {
        check_table("modulus", self.n as u128)?;
        Ok((0..self.n)
            .map(|a| (0..self.n).map(|b| self.add(a, b)).collect())
            .collect())
    }

    /// The multiplication table (n ≤ [`super::MAX_TABLE`]).
    pub fn multiplication_table(&self) -> Result<Vec<Vec<u64>>> {
        check_table("modulus", self.n as u128)?;
        Ok((0..self.n)
            .map(|a| (0..self.n).map(|b| self.mul(a, b)).collect())
            .collect())
    }

    /// The units in increasing order. (For n = 1 this is `[0]`: the zero ring's 0 = 1.)
    pub fn units(&self) -> Result<Vec<u64>> {
        self.check_enum()?;
        if self.n == 1 {
            return Ok(vec![0]);
        }
        Ok((1..self.n).filter(|&a| gcd(a, self.n) == 1).collect())
    }

    /// The nonzero zero divisors.
    pub fn zero_divisors(&self) -> Result<Vec<u64>> {
        self.check_enum()?;
        Ok((1..self.n).filter(|&a| gcd(a, self.n) != 1).collect())
    }

    /// The nilpotent elements: the multiples of rad(n).
    pub fn nilpotents(&self) -> Result<Vec<u64>> {
        self.check_enum()?;
        let r = self.radical();
        Ok((0..self.n).step_by(r as usize).collect())
    }

    /// The idempotents (a² = a); there are 2^ω(n), one per subset of the prime powers, found by
    /// the CRT.
    pub fn idempotents(&self) -> Result<Vec<u64>> {
        let qs: Vec<u64> = self.factorization.iter().map(|&(p, e)| p.pow(e)).collect();
        let mut out = Vec::with_capacity(1 << qs.len());
        for mask in 0u32..(1 << qs.len()) {
            let cong: Vec<(i128, u64)> = qs
                .iter()
                .enumerate()
                .map(|(i, &q)| (((mask >> i) & 1) as i128, q))
                .collect();
            out.push(super::arith::crt(&cong)?.0);
        }
        out.sort_unstable();
        out.dedup();
        Ok(out)
    }

    /// The least k with aᵏ = 0, if a is nilpotent.
    pub fn nilpotency_index(&self, a: u64) -> Option<u32> {
        let a = a % self.n;
        if !a.is_multiple_of(self.radical()) {
            return None;
        }
        let (mut x, mut k) = (a, 1u32);
        while x != 0 {
            x = self.mul(x, a);
            k += 1;
        }
        Some(k)
    }

    /// The nonzero b with a·b = 0 (n ≤ [`super::MAX_ENUMERATE`]).
    pub fn annihilator(&self, a: u64) -> Result<Vec<u64>> {
        self.check_enum()?;
        // a·b ≡ 0 iff (n / gcd(a, n)) | b.
        let step = self.n / gcd(a % self.n, self.n);
        Ok((step..self.n).step_by(step as usize).collect())
    }

    /// The multiplicative order of a unit, `None` for a non-unit.
    pub fn order(&self, a: u64) -> Option<u64> {
        if self.n == 1 {
            return Some(1);
        }
        let a = a % self.n;
        if gcd(a, self.n) != 1 {
            return None;
        }
        order_with_lambda(a, self.n, self.carmichael()).ok()
    }

    /// The smallest primitive root, if the unit group is cyclic.
    pub fn primitive_root(&self) -> Result<Option<u64>> {
        super::arith::primitive_root(self.n)
    }

    /// All primitive roots.
    pub fn primitive_roots(&self) -> Result<Vec<u64>> {
        super::arith::primitive_roots(self.n)
    }

    /// Everything about one element.
    pub fn element_info(&self, a: u64) -> ElementInfo {
        let a = a % self.n;
        let kind = self.kind(a);
        let g = gcd(a, self.n);
        let (inverse, ord) = if self.n == 1 || kind == ElementKind::Unit {
            (inv_mod(a, self.n), self.order(a))
        } else {
            (None, None)
        };
        ElementInfo {
            value: a,
            kind,
            additive_order: self.n / g,
            inverse,
            multiplicative_order: ord,
            is_primitive_root: self.n > 2 && ord == Some(self.phi()),
            is_idempotent: self.mul(a, a) == a,
            nilpotency_index: if a == 0 {
                Some(1)
            } else {
                self.nilpotency_index(a)
            },
            ideal_generator: g,
        }
    }

    /// The structure of (ℤ/nℤ)ˣ: by the CRT, primary parts, invariant factors.
    pub fn unit_group(&self) -> UnitGroupStructure {
        let crt: Vec<PrimePowerUnits> = self
            .factorization
            .iter()
            .map(|&(p, k)| {
                let q = p.pow(k);
                let cyclic = if p == 2 {
                    match k {
                        1 => vec![],
                        2 => vec![2],
                        _ => vec![2, 1 << (k - 2)],
                    }
                } else {
                    vec![(p - 1) * p.pow(k - 1)]
                };
                PrimePowerUnits { p, k, q, cyclic }
            })
            .collect();
        // Primary parts grouped by prime, each group sorted descending.
        let mut by_prime: std::collections::BTreeMap<u64, Vec<u64>> = Default::default();
        for c in &crt {
            for &m in &c.cyclic {
                for (r, e) in factor(m).unwrap_or_default() {
                    by_prime.entry(r).or_default().push(r.pow(e));
                }
            }
        }
        let mut primary: Vec<u64> = by_prime.values().flatten().copied().collect();
        primary.sort_unstable();
        for v in by_prime.values_mut() {
            v.sort_unstable_by(|a, b| b.cmp(a));
        }
        let mut inv = Vec::new();
        for i in 0.. {
            let parts: Vec<u64> = by_prime
                .values()
                .filter_map(|v| v.get(i).copied())
                .collect();
            if parts.is_empty() {
                break;
            }
            inv.push(parts.iter().product());
        }
        inv.reverse();
        UnitGroupStructure {
            n: self.n,
            order: self.phi(),
            exponent: self.carmichael(),
            cyclic: inv.len() <= 1,
            crt,
            primary,
            invariant_factors: inv,
        }
    }

    /// The multiplicative order of every unit, as `(unit, order)` pairs.
    pub fn unit_orders(&self) -> Result<Vec<(u64, u64)>> {
        Ok(self
            .units()?
            .into_iter()
            .map(|a| (a, self.order(a).unwrap_or(1)))
            .collect())
    }

    /// How many units have each order, as `(order, count)` pairs by increasing order.
    pub fn order_histogram(&self) -> Result<Vec<(u64, u64)>> {
        let mut h: std::collections::BTreeMap<u64, u64> = Default::default();
        for (_, o) in self.unit_orders()? {
            *h.entry(o).or_default() += 1;
        }
        Ok(h.into_iter().collect())
    }

    /// The multiplication table of the units (φ(n) ≤ [`super::MAX_TABLE`]), rows and columns in
    /// the order of [`Zmod::units`].
    pub fn unit_table(&self) -> Result<(Vec<u64>, Vec<Vec<u64>>)> {
        check_table("number of units", self.phi() as u128)?;
        let u = self.units()?;
        let t = u
            .iter()
            .map(|&a| u.iter().map(|&b| self.mul(a, b)).collect())
            .collect();
        Ok((u, t))
    }

    /// The divisors of n, in increasing order.
    pub fn divisors(&self) -> Vec<u64> {
        divisors_from(&self.factorization)
    }

    /// All ideals: one (d) for each divisor d of n.
    pub fn ideals(&self) -> Vec<ZmodIdeal> {
        let rad = self.radical();
        self.divisors()
            .into_iter()
            .map(|d| ZmodIdeal {
                generator: d,
                size: self.n / d,
                quotient: d,
                maximal: is_prime(d),
                nilradical: d == rad && self.n > 1,
            })
            .collect()
    }

    /// The ideal lattice with its covering relations.
    pub fn ideal_lattice(&self) -> IdealLattice {
        let ideals = self.ideals();
        let mut edges = Vec::new();
        let mut depth = Vec::new();
        for i in &ideals {
            let d = i.generator;
            depth.push(factor(d).unwrap_or_default().iter().map(|&(_, e)| e).sum());
            for &(p, _) in &self.factorization {
                if let Some(dp) = d.checked_mul(p)
                    && self.n.is_multiple_of(dp)
                {
                    edges.push((d, dp));
                }
            }
        }
        IdealLattice {
            ideals,
            edges,
            depth,
        }
    }

    /// The elements of the ideal (d) (d is reduced to gcd(d, n)).
    pub fn ideal_elements(&self, d: u64) -> Result<Vec<u64>> {
        let d = gcd(d % self.n, self.n);
        check_enumerate("ideal", (self.n / d) as u128)?;
        Ok((0..self.n).step_by(d as usize).collect())
    }

    /// The cosets r + (d) for r = 0, …, d − 1 (d is reduced to gcd(d, n)).
    pub fn cosets(&self, d: u64) -> Result<Vec<Vec<u64>>> {
        self.check_enum()?;
        let d = gcd(d % self.n, self.n);
        Ok((0..d)
            .map(|r| (r..self.n).step_by(d as usize).collect())
            .collect())
    }

    /// The prime-power factors pᵏ of n: ℤ/nℤ ≅ Π ℤ/pᵏℤ.
    pub fn crt_factors(&self) -> Vec<u64> {
        self.factorization.iter().map(|&(p, e)| p.pow(e)).collect()
    }

    /// Splittings n = m·k with gcd(m, k) = 1 and 1 < m < k, as v1 offers for its CRT grid.
    pub fn crt_splittings(&self) -> Vec<(u64, u64)> {
        self.divisors()
            .into_iter()
            .filter(|&m| {
                m > 1 && (m as u128) * (m as u128) < self.n as u128 && gcd(m, self.n / m) == 1
            })
            .map(|m| (m, self.n / m))
            .collect()
    }

    /// The CRT map x ↦ (x mod m, x mod k) for a splitting n = m·k.
    pub fn crt_map(&self, x: u64, m: u64) -> Result<(u64, u64)> {
        if m == 0 || !self.n.is_multiple_of(m) || gcd(m, self.n / m) != 1 {
            return Err(RingError::Invalid(format!(
                "{m} is not a unitary divisor of {}",
                self.n
            )));
        }
        let k = self.n / m;
        Ok((x % m, x % k))
    }

    /// The power map x ↦ xᵏ on the units, with its cycles (v1's functional graph).
    pub fn power_map(&self, k: u64) -> Result<PowerMap> {
        let units = self.units()?;
        let pos = |a: u64| units.binary_search(&a).unwrap_or(0);
        let image: Vec<usize> = units.iter().map(|&a| pos(self.pow(a, k))).collect();
        let n = units.len();
        let mut state = vec![0u8; n];
        let mut periodic = vec![false; n];
        let mut cycles = Vec::new();
        for i in 0..n {
            if state[i] != 0 {
                continue;
            }
            let mut path = Vec::new();
            let mut x = i;
            while state[x] == 0 {
                state[x] = 1;
                path.push(x);
                x = image[x];
            }
            if state[x] == 1 {
                let start = path.iter().position(|&y| y == x).unwrap_or(0);
                let cyc = path[start..].to_vec();
                for &y in &cyc {
                    periodic[y] = true;
                }
                cycles.push(cyc);
            }
            for &y in &path {
                state[y] = 2;
            }
        }
        let mut seen = vec![false; n];
        image.iter().for_each(|&j| seen[j] = true);
        let image_size = seen.iter().filter(|&&s| s).count();
        let one = 1 % self.n;
        let kernel_size = units.iter().filter(|&&a| self.pow(a, k) == one).count();
        Ok(PowerMap {
            k,
            units,
            image,
            periodic,
            cycles,
            image_size,
            kernel_size,
            bijective: image_size == n,
        })
    }

    /// Discrete logarithms base the smallest primitive root, if there is one.
    pub fn dlog_table(&self) -> Result<Option<DlogTable>> {
        self.check_enum()?;
        let Some(g) = self.primitive_root()? else {
            return Ok(None);
        };
        let ph = self.phi();
        let mut powers = Vec::with_capacity(ph as usize);
        let mut index = vec![None; self.n as usize];
        let mut x = 1 % self.n;
        for k in 0..ph {
            powers.push(x);
            index[x as usize] = Some(k);
            x = self.mul(x, g);
        }
        Ok(Some(DlogTable {
            generator: g,
            powers,
            index,
        }))
    }

    /// The discrete logarithm of a to base g (baby-step giant-step), if a is a power of g.
    pub fn discrete_log(&self, g: u64, a: u64) -> Result<Option<u64>> {
        let (g, a) = (g % self.n, a % self.n);
        let Some(ord) = self.order(g) else {
            return Err(RingError::NotInvertible(format!("{g} mod {}", self.n)));
        };
        let m = (super::arith::isqrt(ord as u128) as u64) + 1;
        check_enumerate("baby steps", m as u128)?;
        let mut table = std::collections::HashMap::with_capacity(m as usize);
        let mut x = 1 % self.n;
        for j in 0..m {
            table.entry(x).or_insert(j);
            x = self.mul(x, g);
        }
        let step = self.inv(self.pow(g, m))?;
        let mut y = a;
        for i in 0..m {
            if let Some(&j) = table.get(&y) {
                return Ok(Some((i * m + j) % ord));
            }
            y = self.mul(y, step);
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_groups() {
        let z8 = Zmod::new(8).unwrap().unit_group();
        assert_eq!(z8.invariant_factors, vec![2, 2]);
        assert_eq!(z8.describe(), "Z₂ × Z₂");
        assert!(!z8.cyclic);
        let z9 = Zmod::new(9).unwrap().unit_group();
        assert_eq!(z9.invariant_factors, vec![6]);
        assert!(z9.cyclic);
        assert_eq!(z9.order, 6);
        let z16 = Zmod::new(16).unwrap().unit_group();
        assert_eq!(z16.invariant_factors, vec![2, 4]);
        let z24 = Zmod::new(24).unwrap().unit_group();
        assert_eq!(z24.invariant_factors, vec![2, 2, 2]);
        let z105 = Zmod::new(105).unwrap().unit_group();
        assert_eq!(z105.invariant_factors, vec![2, 2, 12]);
        assert_eq!(z105.primary, vec![2, 2, 3, 4]);
        assert_eq!(Zmod::new(2).unwrap().unit_group().describe(), "1");
        // The invariant factors always multiply to φ and the last is λ.
        for n in 2..400u64 {
            let z = Zmod::new(n).unwrap();
            let u = z.unit_group();
            assert_eq!(u.invariant_factors.iter().product::<u64>(), z.phi());
            assert_eq!(
                u.invariant_factors.last().copied().unwrap_or(1),
                z.carmichael()
            );
            assert_eq!(u.cyclic, z.primitive_root().unwrap().is_some());
            for w in u.invariant_factors.windows(2) {
                assert_eq!(w[1] % w[0], 0);
            }
        }
    }

    #[test]
    fn elements() {
        let z = Zmod::new(12).unwrap();
        assert_eq!(z.units().unwrap(), vec![1, 5, 7, 11]);
        assert_eq!(z.zero_divisors().unwrap(), vec![2, 3, 4, 6, 8, 9, 10]);
        assert_eq!(z.idempotents().unwrap(), vec![0, 1, 4, 9]);
        assert_eq!(z.nilpotents().unwrap(), vec![0, 6]);
        assert_eq!(z.nilpotency_index(6), Some(2));
        assert_eq!(z.annihilator(4).unwrap(), vec![3, 6, 9]);
        assert_eq!(z.crt_splittings(), vec![(3, 4)]);
        assert_eq!(z.crt_map(7, 3).unwrap(), (1, 3));
        let info = z.element_info(5);
        assert_eq!(info.inverse, Some(5));
        assert_eq!(info.multiplicative_order, Some(2));
        assert_eq!(info.kind, ElementKind::Unit);
        let t = z.multiplication_table().unwrap();
        assert_eq!(t[3][4], 0);
        assert_eq!(z.addition_table().unwrap()[7][8], 3);
        let ideals = z.ideals();
        assert_eq!(ideals.len(), 6);
        assert!(ideals.iter().any(|i| i.generator == 6 && i.nilradical));
        assert_eq!(z.ideal_lattice().edges.len(), 7);
        assert_eq!(z.ideal_elements(8).unwrap(), vec![0, 4, 8]);
        // Brute-force idempotents agree.
        for n in 1..200u64 {
            let z = Zmod::new(n).unwrap();
            let brute: Vec<u64> = (0..n).filter(|&a| z.mul(a, a) == a).collect();
            assert_eq!(z.idempotents().unwrap(), brute);
        }
    }

    #[test]
    fn roots_and_logs() {
        let z = Zmod::new(7).unwrap();
        assert_eq!(z.primitive_root().unwrap(), Some(3));
        let d = z.dlog_table().unwrap().unwrap();
        assert_eq!(d.powers, vec![1, 3, 2, 6, 4, 5]);
        assert_eq!(d.index[6], Some(3));
        assert_eq!(z.discrete_log(3, 6).unwrap(), Some(3));
        let z = Zmod::new(1_000_003).unwrap();
        let g = z.primitive_root().unwrap().unwrap();
        let k = z.discrete_log(g, 123_456).unwrap().unwrap();
        assert_eq!(z.pow(g, k), 123_456);
        assert_eq!(Zmod::new(8).unwrap().primitive_root().unwrap(), None);
    }

    #[test]
    fn power_maps() {
        let z = Zmod::new(19).unwrap();
        let m = z.power_map(3).unwrap();
        assert_eq!(m.image_size, 6);
        assert_eq!(m.kernel_size, 3);
        assert!(!m.bijective);
        let m = z.power_map(5).unwrap();
        assert!(m.bijective);
        assert_eq!(m.periodic.iter().filter(|&&p| p).count(), 18);
        let h = Zmod::new(8).unwrap().order_histogram().unwrap();
        assert_eq!(h, vec![(1, 1), (2, 3)]);
    }

    #[test]
    fn bad_input() {
        assert!(Zmod::new(0).is_err());
        assert!(Zmod::new(5000).unwrap().multiplication_table().is_err());
        assert!(Zmod::new(12).unwrap().inv(4).is_err());
    }
}
