//! Quadratic residues: Legendre, Jacobi and Kronecker symbols, square roots mod p
//! (Tonelli–Shanks), squares mod n, Gauss's lemma and the quadratic reciprocity table.

use serde::{Deserialize, Serialize};

use super::arith::{gcd, mulmod, powmod};
use super::primes::{Sieve, is_prime};
use super::{Result, RingError, check_enumerate};

/// The Jacobi symbol (a/n) for odd positive n; equals the Legendre symbol when n is prime.
pub fn jacobi(a: i128, n: u64) -> Result<i8> {
    if n == 0 || n.is_multiple_of(2) {
        return Err(RingError::Invalid(format!(
            "the Jacobi symbol needs an odd positive n, not {n}"
        )));
    }
    Ok(jacobi_raw(a.rem_euclid(n as i128) as u64, n))
}

pub(crate) fn jacobi_raw(a: u64, n: u64) -> i8 {
    let (mut a, mut n) = (a % n, n);
    let mut t = 1i8;
    while a != 0 {
        while a % 2 == 0 {
            a /= 2;
            if matches!(n % 8, 3 | 5) {
                t = -t;
            }
        }
        (a, n) = (n, a);
        if a % 4 == 3 && n % 4 == 3 {
            t = -t;
        }
        a %= n;
    }
    if n == 1 { t } else { 0 }
}

/// The Legendre symbol (a/p) for an odd prime p: 0, +1 (a residue) or −1 (a non-residue).
pub fn legendre(a: i128, p: u64) -> Result<i8> {
    if p == 2 || !is_prime(p) {
        return Err(RingError::NotPrime(p));
    }
    jacobi(a, p)
}

/// The Kronecker symbol (a/n), defined for all integers a and n.
pub fn kronecker(a: i128, n: i128) -> i8 {
    if n == 0 {
        return if a.unsigned_abs() == 1 { 1 } else { 0 };
    }
    let mut t = 1i8;
    if n < 0 && a < 0 {
        t = -t;
    }
    let mut n = n.unsigned_abs();
    let v = n.trailing_zeros();
    n >>= v;
    if v > 0 {
        if a % 2 == 0 {
            return 0;
        }
        if v % 2 == 1 && matches!(a.rem_euclid(8), 3 | 5) {
            t = -t;
        }
    }
    if n == 1 {
        return t;
    }
    // n is odd and > 1, so n < 2¹²⁷ fits i128.
    let am = a.rem_euclid(n as i128) as u128;
    t * jacobi_u128(am, n)
}

fn jacobi_u128(a: u128, n: u128) -> i8 {
    let (mut a, mut n) = (a % n, n);
    let mut t = 1i8;
    while a != 0 {
        while a % 2 == 0 {
            a /= 2;
            if matches!(n % 8, 3 | 5) {
                t = -t;
            }
        }
        (a, n) = (n, a);
        if a % 4 == 3 && n % 4 == 3 {
            t = -t;
        }
        a %= n;
    }
    if n == 1 { t } else { 0 }
}

/// Euler's criterion: a^((p−1)/2) mod p, which is 0, 1 or p − 1.
pub fn euler_criterion(a: i128, p: u64) -> Result<u64> {
    if p == 2 || !is_prime(p) {
        return Err(RingError::NotPrime(p));
    }
    Ok(powmod(
        a.rem_euclid(p as i128) as u64,
        ((p - 1) / 2) as u128,
        p,
    ))
}

/// A square root of a mod a prime p, by Tonelli–Shanks: `Ok(None)` for a non-residue.
///
/// Returns the smaller of the two roots r and p − r.
pub fn sqrt_mod_prime(a: i128, p: u64) -> Result<Option<u64>> {
    if !is_prime(p) {
        return Err(RingError::NotPrime(p));
    }
    Ok(sqrt_mod_prime_raw(a.rem_euclid(p as i128) as u64, p).map(|r| r.min(p - r) % p))
}

pub(crate) fn sqrt_mod_prime_raw(a: u64, p: u64) -> Option<u64> {
    let a = a % p;
    if p == 2 || a == 0 {
        return Some(a);
    }
    if powmod(a, ((p - 1) / 2) as u128, p) != 1 {
        return None;
    }
    let mut q = p - 1;
    let s = q.trailing_zeros();
    q >>= s;
    let mut z = 2u64;
    while powmod(z, ((p - 1) / 2) as u128, p) != p - 1 {
        z += 1;
    }
    let (mut m, mut c, mut t, mut r) = (
        s,
        powmod(z, q as u128, p),
        powmod(a, q as u128, p),
        powmod(a, q.div_ceil(2) as u128, p),
    );
    while t != 1 {
        let mut i = 0u32;
        let mut tt = t;
        while tt != 1 {
            tt = mulmod(tt, tt, p);
            i += 1;
        }
        let b = powmod(c, 1u128 << (m - i - 1), p);
        m = i;
        c = mulmod(b, b, p);
        t = mulmod(t, c, p);
        r = mulmod(r, b, p);
    }
    Some(r)
}

/// All square roots of a mod n, by search (n ≤ [`super::MAX_ENUMERATE`]); for prime n
/// Tonelli–Shanks is used instead.
pub fn sqrt_mod(a: i128, n: u64) -> Result<Vec<u64>> {
    if n == 0 {
        return Err(RingError::ZeroModulus);
    }
    let a = a.rem_euclid(n as i128) as u64;
    if is_prime(n) {
        return Ok(match sqrt_mod_prime_raw(a, n) {
            None => vec![],
            Some(r) if r == 0 || 2 * r == n => vec![r],
            Some(r) => {
                let mut v = vec![r, n - r];
                v.sort_unstable();
                v
            }
        });
    }
    check_enumerate("modulus", n as u128)?;
    Ok((0..n).filter(|&x| mulmod(x, x, n) == a).collect())
}

/// The quadratic residues mod n: the units of ℤ/nℤ that are squares, in increasing order.
pub fn quadratic_residues(n: u64) -> Result<Vec<u64>> {
    Ok(SquaresMod::new(n)?.residues)
}

/// Squares mod n, as v1's "Residues" view shows them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SquaresMod {
    /// The modulus.
    pub n: u64,
    /// Whether n is prime.
    pub prime: bool,
    /// `square_of[x] = x² mod n` (the squaring map's arrows).
    pub square_of: Vec<u64>,
    /// `roots[a]` = the x with x² ≡ a.
    pub roots: Vec<Vec<u64>>,
    /// All squares (units or not), in increasing order.
    pub squares: Vec<u64>,
    /// The units that are squares (the quadratic residues).
    pub residues: Vec<u64>,
    /// The units that are not squares.
    pub non_residues: Vec<u64>,
    /// For odd n: units with Jacobi symbol +1 that are not squares.
    pub pseudosquares: Vec<u64>,
    /// For odd n: `jacobi[a] = (a/n)`.
    pub jacobi: Option<Vec<i8>>,
}

impl SquaresMod {
    /// The largest modulus tabulated.
    pub const MAX: u64 = 1 << 20;

    /// Tabulate the squares mod n (n ≤ [`SquaresMod::MAX`]).
    pub fn new(n: u64) -> Result<Self> {
        if n == 0 {
            return Err(RingError::ZeroModulus);
        }
        if n > Self::MAX {
            return Err(RingError::TooLarge {
                what: "modulus",
                limit: Self::MAX as u128,
            });
        }
        let nu = n as usize;
        let mut roots = vec![Vec::new(); nu];
        let mut square_of = Vec::with_capacity(nu);
        for x in 0..n {
            let y = mulmod(x, x, n);
            square_of.push(y);
            roots[y as usize].push(x);
        }
        let squares: Vec<u64> = (0..n).filter(|&a| !roots[a as usize].is_empty()).collect();
        let units: Vec<u64> = (1..n).filter(|&a| gcd(a, n) == 1).collect();
        let residues = units
            .iter()
            .copied()
            .filter(|&a| !roots[a as usize].is_empty())
            .collect();
        let non_residues: Vec<u64> = units
            .iter()
            .copied()
            .filter(|&a| roots[a as usize].is_empty())
            .collect();
        let jac = (n % 2 == 1).then(|| (0..n).map(|a| jacobi_raw(a, n)).collect::<Vec<i8>>());
        let pseudosquares = match &jac {
            Some(j) => non_residues
                .iter()
                .copied()
                .filter(|&a| j[a as usize] == 1)
                .collect(),
            None => Vec::new(),
        };
        Ok(Self {
            n,
            prime: is_prime(n),
            square_of,
            roots,
            squares,
            residues,
            non_residues,
            pseudosquares,
            jacobi: jac,
        })
    }
}

/// Gauss's lemma for (a/p): of a, 2a, …, ((p−1)/2)a mod p, count those above p/2.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GaussLemma {
    /// The residues k·a mod p for k = 1, …, (p−1)/2.
    pub multiples: Vec<u64>,
    /// How many exceed p/2.
    pub count: u64,
    /// (−1)^count, which equals the Legendre symbol when p ∤ a.
    pub sign: i8,
}

/// Gauss's lemma data for a mod an odd prime p.
pub fn gauss_lemma(a: i128, p: u64) -> Result<GaussLemma> {
    if p == 2 || !is_prime(p) {
        return Err(RingError::NotPrime(p));
    }
    check_enumerate("prime", p as u128)?;
    let a = a.rem_euclid(p as i128) as u64;
    let multiples: Vec<u64> = (1..=(p - 1) / 2).map(|k| mulmod(k, a, p)).collect();
    let count = multiples.iter().filter(|&&v| 2 * v > p).count() as u64;
    Ok(GaussLemma {
        multiples,
        count,
        sign: if count % 2 == 1 { -1 } else { 1 },
    })
}

/// The table of Legendre symbols (p/q) for odd primes p, q ≤ `limit` (v1's reciprocity view).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReciprocityTable {
    /// The odd primes, in increasing order.
    pub primes: Vec<u64>,
    /// `symbol[i][j] = (pᵢ/pⱼ)` (0 on the diagonal).
    pub symbol: Vec<Vec<i8>>,
}

impl ReciprocityTable {
    /// Build the table for odd primes up to `limit` (at most [`super::MAX_TABLE`] primes).
    pub fn new(limit: u64) -> Result<Self> {
        let primes: Vec<u64> = Sieve::new(limit)?
            .primes()
            .into_iter()
            .filter(|&p| p > 2)
            .collect();
        super::check_table("number of primes", primes.len() as u128)?;
        let symbol = primes
            .iter()
            .map(|&p| primes.iter().map(|&q| jacobi_raw(p % q, q)).collect())
            .collect();
        Ok(Self { primes, symbol })
    }

    /// (pᵢ/pⱼ)(pⱼ/pᵢ), which is −1 exactly when both are 3 mod 4 (quadratic reciprocity).
    pub fn product(&self, i: usize, j: usize) -> Option<i8> {
        Some(self.symbol.get(i)?.get(j)? * self.symbol.get(j)?.get(i)?)
    }

    /// The primes sorted by residue mod 4, then by size (v1's "sort by p mod 4").
    pub fn sorted_by_mod4(&self) -> Vec<u64> {
        let mut v = self.primes.clone();
        v.sort_by_key(|&p| (p % 4, p));
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn symbols() {
        assert_eq!(legendre(2, 7).unwrap(), 1);
        assert_eq!(legendre(3, 7).unwrap(), -1);
        assert_eq!(legendre(14, 7).unwrap(), 0);
        assert_eq!(jacobi(5, 21).unwrap(), 1);
        assert_eq!(jacobi(2, 15).unwrap(), 1);
        assert!(jacobi(1, 8).is_err());
        assert!(legendre(1, 9).is_err());
        assert_eq!(kronecker(5, 21), 1);
        assert_eq!(kronecker(2, 8), 0);
        assert_eq!(kronecker(3, 8), -1);
        assert_eq!(kronecker(-1, -1), -1);
        assert_eq!(kronecker(5, 0), 0);
        // Kronecker agrees with Jacobi for odd positive n.
        for n in (1..200u64).step_by(2) {
            for a in -50i128..50 {
                assert_eq!(kronecker(a, n as i128), jacobi(a, n).unwrap());
            }
        }
    }

    #[test]
    fn tonelli_shanks() {
        let r = sqrt_mod_prime(2, 7).unwrap().unwrap();
        assert!(r == 3 || r == 4);
        assert_eq!(sqrt_mod_prime(3, 7).unwrap(), None);
        for p in [3u64, 5, 13, 17, 41, 97, 193, 1_000_000_007, 998_244_353] {
            for a in 1..60u64 {
                if let Some(r) = sqrt_mod_prime(a as i128, p).unwrap() {
                    assert_eq!(mulmod(r, r, p), a % p);
                } else {
                    assert_eq!(legendre(a as i128, p).unwrap(), -1);
                }
            }
        }
        assert_eq!(sqrt_mod(2, 7).unwrap(), vec![3, 4]);
        assert_eq!(sqrt_mod(1, 8).unwrap(), vec![1, 3, 5, 7]);
    }

    #[test]
    fn squares() {
        let s = SquaresMod::new(15).unwrap();
        assert_eq!(s.residues, vec![1, 4]);
        assert_eq!(s.pseudosquares, vec![2, 8]);
        let s = SquaresMod::new(23).unwrap();
        assert_eq!(s.residues.len(), 11);
        assert!(s.pseudosquares.is_empty());
    }

    #[test]
    fn gauss_and_reciprocity() {
        let g = gauss_lemma(3, 7).unwrap();
        assert_eq!(g.multiples, vec![3, 6, 2]);
        assert_eq!(g.count, 1);
        assert_eq!(g.sign, legendre(3, 7).unwrap());
        for p in [3u64, 5, 7, 11, 13, 101] {
            for a in 1..p {
                assert_eq!(
                    gauss_lemma(a as i128, p).unwrap().sign,
                    legendre(a as i128, p).unwrap()
                );
            }
        }
        let t = ReciprocityTable::new(100).unwrap();
        for i in 0..t.primes.len() {
            for j in 0..t.primes.len() {
                if i == j {
                    continue;
                }
                let (p, q) = (t.primes[i], t.primes[j]);
                let expect = if p % 4 == 3 && q % 4 == 3 { -1 } else { 1 };
                assert_eq!(t.product(i, j), Some(expect));
            }
        }
    }
}
