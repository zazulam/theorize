//! Primes: deterministic Miller–Rabin, Pollard rho, factorisation, the smallest-prime-factor
//! sieve, and the prime-pattern data of v1 (Ulam and Sacks spirals, prime races, quadratic
//! polynomials such as Euler's n² + n + 41).

use serde::{Deserialize, Serialize};

use super::arith::{addmod, gcd, mulmod, powmod};
use super::rng::SplitMix64;
use super::{Result, RingError, check_enumerate};

/// A factorisation as `(prime, exponent)` pairs with increasing primes. `1` factors as `[]`.
pub type Factorization = Vec<(u64, u32)>;

/// Deterministic Miller–Rabin primality test, exact for every `u64`.
pub fn is_prime(n: u64) -> bool {
    const SMALL: [u64; 12] = [2, 3, 5, 7, 11, 13, 17, 19, 23, 29, 31, 37];
    if n < 2 {
        return false;
    }
    for &p in &SMALL {
        if n.is_multiple_of(p) {
            return n == p;
        }
    }
    let mut d = n - 1;
    let s = d.trailing_zeros();
    d >>= s;
    'witness: for &a in &SMALL {
        let mut x = powmod(a, d as u128, n);
        if x == 1 || x == n - 1 {
            continue;
        }
        for _ in 1..s {
            x = mulmod(x, x, n);
            if x == n - 1 {
                continue 'witness;
            }
        }
        return false;
    }
    true
}

/// Pollard's rho (Brent's variant) for a non-trivial factor of a composite `n`.
///
/// Returns `None` if `n` is prime, < 4, or no factor was found with the given seed.
pub fn pollard_rho(n: u64, seed: u64) -> Option<u64> {
    if n < 4 || is_prime(n) {
        return None;
    }
    if n.is_multiple_of(2) {
        return Some(2);
    }
    let mut rng = SplitMix64::new(seed);
    for _ in 0..64 {
        let c = 1 + rng.below(n - 1);
        let mut y = rng.below(n);
        let (mut g, mut r, mut q) = (1u64, 1u64, 1u64);
        let (mut x, mut ys) = (0u64, 0u64);
        let f = |v: u64| addmod(mulmod(v, v, n), c, n);
        const M: u64 = 128;
        while g == 1 {
            x = y;
            for _ in 0..r {
                y = f(y);
            }
            let mut k = 0;
            while k < r && g == 1 {
                ys = y;
                for _ in 0..M.min(r - k) {
                    y = f(y);
                    q = mulmod(q, x.abs_diff(y), n);
                }
                g = gcd(q, n);
                k += M;
            }
            r *= 2;
        }
        if g == n {
            loop {
                ys = f(ys);
                g = gcd(x.abs_diff(ys), n);
                if g > 1 {
                    break;
                }
            }
        }
        if g != n {
            return Some(g);
        }
    }
    None
}

/// Factorises `n ≥ 1` by trial division up to 10⁴ and then Pollard rho.
pub fn factor(n: u64) -> Result<Factorization> {
    if n == 0 {
        return Err(RingError::Invalid("0 has no factorisation".into()));
    }
    let mut out: Factorization = Vec::new();
    let mut n = n;
    let mut push = |p: u64, n: &mut u64| {
        let mut e = 0;
        while (*n).is_multiple_of(p) {
            *n /= p;
            e += 1;
        }
        if e > 0 {
            out.push((p, e));
        }
    };
    push(2, &mut n);
    push(3, &mut n);
    let mut p = 5u64;
    while p <= 10_000 && p * p <= n {
        push(p, &mut n);
        push(p + 2, &mut n);
        p += 6;
    }
    if n > 1 {
        let mut stack = vec![n];
        let mut big = Vec::new();
        while let Some(m) = stack.pop() {
            if m == 1 {
                continue;
            }
            if is_prime(m) {
                big.push(m);
                continue;
            }
            let mut seed = m;
            let d = loop {
                if let Some(d) = pollard_rho(m, seed) {
                    break d;
                }
                seed = seed.wrapping_add(0x9E37_79B9);
            };
            stack.push(d);
            stack.push(m / d);
        }
        big.sort_unstable();
        for p in big {
            match out.last_mut() {
                Some((q, e)) if *q == p => *e += 1,
                _ => out.push((p, 1)),
            }
        }
    }
    out.sort_unstable();
    Ok(out)
}

/// Multiplies a factorisation back out (errors on overflow).
pub fn unfactor(f: &[(u64, u32)]) -> Result<u64> {
    f.iter().try_fold(1u64, |acc, &(p, e)| {
        p.checked_pow(e)
            .and_then(|q| acc.checked_mul(q))
            .ok_or(RingError::Overflow)
    })
}

/// The smallest-prime-factor sieve up to a bound, as in v1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sieve {
    spf: Vec<u32>,
}

impl Sieve {
    /// The largest supported bound.
    pub const MAX: u64 = 1 << 26;

    /// Sieve the integers `0..=limit`.
    pub fn new(limit: u64) -> Result<Self> {
        if limit > Self::MAX {
            return Err(RingError::TooLarge {
                what: "sieve bound",
                limit: Self::MAX as u128,
            });
        }
        let n = limit as usize;
        let mut spf = vec![0u32; n + 1];
        for i in 2..=n {
            if spf[i] != 0 {
                continue;
            }
            spf[i] = i as u32;
            if let Some(sq) = i.checked_mul(i) {
                let mut j = sq;
                while j <= n {
                    if spf[j] == 0 {
                        spf[j] = i as u32;
                    }
                    j += i;
                }
            }
        }
        Ok(Self { spf })
    }

    /// The bound the sieve covers.
    pub fn limit(&self) -> u64 {
        self.spf.len() as u64 - 1
    }

    /// The smallest prime factor of `n` (0 for n < 2), if `n` is within the bound.
    pub fn smallest_prime_factor(&self, n: u64) -> Option<u64> {
        self.spf.get(n as usize).map(|&p| p as u64)
    }

    /// Whether `n` is prime (falls back to Miller–Rabin beyond the bound).
    pub fn is_prime(&self, n: u64) -> bool {
        match self.spf.get(n as usize) {
            Some(&p) => n >= 2 && p as u64 == n,
            None => is_prime(n),
        }
    }

    /// Factorises `n ≥ 1` by repeated lookups (falls back to [`factor`] beyond the bound).
    pub fn factor(&self, n: u64) -> Result<Factorization> {
        if n == 0 || n > self.limit() {
            return factor(n);
        }
        let mut n = n as usize;
        let mut out = Vec::new();
        while n > 1 {
            let p = self.spf[n] as usize;
            let mut e = 0;
            while n.is_multiple_of(p) {
                n /= p;
                e += 1;
            }
            out.push((p as u64, e));
        }
        Ok(out)
    }

    /// All primes up to the bound.
    pub fn primes(&self) -> Vec<u64> {
        (2..self.spf.len())
            .filter(|&i| self.spf[i] as usize == i)
            .map(|i| i as u64)
            .collect()
    }

    /// π(x) for every x in `0..=limit` (the prime-counting function as a table).
    pub fn prime_counts(&self) -> Vec<u32> {
        let mut c = 0u32;
        (0..self.spf.len())
            .map(|i| {
                if i >= 2 && self.spf[i] as usize == i {
                    c += 1;
                }
                c
            })
            .collect()
    }
}

/// All primes `≤ n`.
pub fn primes_up_to(n: u64) -> Result<Vec<u64>> {
    Ok(Sieve::new(n)?.primes())
}

/// The prime-counting function π(x) (by sieving, so x ≤ [`Sieve::MAX`]).
pub fn prime_pi(x: u64) -> Result<u64> {
    Ok(Sieve::new(x)?.primes().len() as u64)
}

/// The m-th number of the Ulam spiral as a lattice point (m = 0 at the origin, first step to the
/// right, counter-clockwise), as in v1.
pub fn ulam_position(m: u64) -> (i64, i64) {
    if m == 0 {
        return (0, 0);
    }
    // k is the ring: the least k ≥ 1 with (2k + 1)² > m. Work in i128 so no square overflows.
    let m = m as i128;
    let mut k = ((((m + 1) as f64).sqrt() - 1.0) / 2.0).ceil().max(1.0) as i128;
    while k > 1 && (2 * k - 1) * (2 * k - 1) > m {
        k -= 1;
    }
    while (2 * k + 1) * (2 * k + 1) <= m {
        k += 1;
    }
    let o = m - (2 * k - 1) * (2 * k - 1);
    let (x, y) = if o < 2 * k {
        (k, -k + 1 + o)
    } else if o < 4 * k {
        (k - (o - 2 * k + 1), k)
    } else if o < 6 * k {
        (-k, k - (o - 4 * k + 1))
    } else {
        (-k + (o - 6 * k + 1), -k)
    };
    (x as i64, y as i64)
}

/// The inverse of [`ulam_position`]: the offset of the lattice point (x, y) along the spiral
/// (`None` if it does not fit a `u64`).
pub fn ulam_index(x: i64, y: i64) -> Option<u64> {
    let (x, y) = (x as i128, y as i128);
    let k = x.abs().max(y.abs());
    if k == 0 {
        return Some(0);
    }
    let b = (2 * k - 1).checked_mul(2 * k - 1)?;
    let off = if x == k && y > -k {
        y + k - 1
    } else if y == k {
        2 * k - 1 + (k - x)
    } else if x == -k {
        4 * k - 1 + (k - y)
    } else {
        6 * k - 1 + (x + k)
    };
    u64::try_from(b + off).ok()
}

/// The point of the Sacks spiral for k: radius √k, angle 2π√k.
pub fn sacks_point(k: u64) -> (f64, f64) {
    let r = (k as f64).sqrt();
    let t = std::f64::consts::TAU * r;
    (r * t.cos(), r * t.sin())
}

/// A cell of the Ulam spiral: number, position and primality.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct UlamCell {
    /// The number shown.
    pub value: u64,
    /// Its lattice point.
    pub x: i64,
    /// Its lattice point.
    pub y: i64,
    /// Whether it is prime.
    pub prime: bool,
}

/// The first `count` numbers of the Ulam spiral starting from `start` at the centre.
pub fn ulam_spiral(start: u64, count: u64) -> Result<Vec<UlamCell>> {
    check_enumerate("spiral length", count as u128)?;
    let end = start.checked_add(count).ok_or(RingError::Overflow)?;
    let sieve = Sieve::new(end.min(Sieve::MAX))?;
    Ok((0..count)
        .map(|m| {
            let (x, y) = ulam_position(m);
            let value = start + m;
            UlamCell {
                value,
                x,
                y,
                prime: sieve.is_prime(value),
            }
        })
        .collect())
}

/// The count of primes ≤ `limit` in each residue class r mod m with gcd(r, m) = 1, as
/// `(r, count)` pairs (the prime race / Dirichlet's theorem view of v1).
pub fn prime_race(limit: u64, m: u64) -> Result<Vec<(u64, u64)>> {
    if m == 0 {
        return Err(RingError::ZeroModulus);
    }
    check_enumerate("modulus", m as u128)?;
    let sieve = Sieve::new(limit)?;
    let mut counts: Vec<(u64, u64)> = (1..m.max(2))
        .filter(|&r| gcd(r, m) == 1)
        .map(|r| (r, 0))
        .collect();
    if m == 1 {
        counts = vec![(0, 0)];
    }
    for p in sieve.primes() {
        let r = p % m;
        if let Ok(i) = counts.binary_search_by_key(&r, |&(r, _)| r) {
            counts[i].1 += 1;
        }
    }
    Ok(counts)
}

/// Facts about a quadratic P(n) = a n² + b n + c, as v1 shows next to the spirals.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuadraticPrimes {
    /// The coefficients (a, b, c).
    pub coeffs: (i64, i64, i64),
    /// The discriminant b² − 4ac.
    pub discriminant: i128,
    /// The number of consecutive n = 0, 1, 2, … (capped at 2000) for which P(n) is prime.
    pub streak: u32,
    /// The first value that is not prime (P(streak)).
    pub first_failure: i128,
}

/// Evaluate a quadratic exactly.
pub fn quadratic_value(coeffs: (i64, i64, i64), n: i64) -> i128 {
    let (a, b, c) = (coeffs.0 as i128, coeffs.1 as i128, coeffs.2 as i128);
    let n = n as i128;
    // |a n²| < 2⁶³·2¹²⁶ could overflow; saturate instead (such values are never prime here).
    a.saturating_mul(n.saturating_mul(n))
        .saturating_add(b.saturating_mul(n))
        .saturating_add(c)
}

fn value_is_prime(v: i128) -> bool {
    v >= 2 && v <= u64::MAX as i128 && is_prime(v as u64)
}

/// The prime streak and discriminant of a quadratic (Euler's n² + n + 41 has a streak of 40).
pub fn quadratic_primes(coeffs: (i64, i64, i64)) -> QuadraticPrimes {
    let mut streak = 0u32;
    while streak < 2000 && value_is_prime(quadratic_value(coeffs, streak as i64)) {
        streak += 1;
    }
    let (a, b, c) = (coeffs.0 as i128, coeffs.1 as i128, coeffs.2 as i128);
    QuadraticPrimes {
        coeffs,
        discriminant: b * b - 4 * a * c,
        streak,
        first_failure: quadratic_value(coeffs, streak as i64),
    }
}

/// The values P(n) for n ≥ 0 that lie in `lo..=hi`, as `(n, P(n), prime)`, scanning n up to
/// `max_n` (v1 uses 200 000).
pub fn quadratic_values_in_range(
    coeffs: (i64, i64, i64),
    lo: u64,
    hi: u64,
    max_n: u64,
) -> Result<Vec<(u64, u64, bool)>> {
    check_enumerate("number of n", max_n as u128)?;
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for n in 0..max_n {
        let v = quadratic_value(coeffs, n as i64);
        if v >= lo as i128 && v <= hi as i128 && seen.insert(v) {
            out.push((n, v as u64, value_is_prime(v)));
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn primality() {
        let small: Vec<u64> = (0..50).filter(|&n| is_prime(n)).collect();
        assert_eq!(
            small,
            vec![2, 3, 5, 7, 11, 13, 17, 19, 23, 29, 31, 37, 41, 43, 47]
        );
        assert!(is_prime(18_446_744_073_709_551_557));
        assert!(!is_prime(3_215_031_751)); // strong pseudoprime to bases 2, 3, 5, 7
        assert!(!is_prime(561));
    }

    #[test]
    fn pollard_rho_project_euler() {
        assert_eq!(
            factor(600_851_475_143).unwrap(),
            vec![(71, 1), (839, 1), (1471, 1), (6857, 1)]
        );
        let n = 1_000_000_007u64 * 998_244_353;
        assert_eq!(
            factor(n).unwrap(),
            vec![(998_244_353, 1), (1_000_000_007, 1)]
        );
        let d = pollard_rho(n, 1).unwrap();
        assert!(d == 998_244_353 || d == 1_000_000_007);
        assert_eq!(factor(1).unwrap(), vec![]);
        assert!(factor(0).is_err());
    }

    #[test]
    fn sieve_agrees() {
        let s = Sieve::new(10_000).unwrap();
        for n in 0..10_000 {
            assert_eq!(s.is_prime(n), is_prime(n));
        }
        assert_eq!(s.factor(360).unwrap(), vec![(2, 3), (3, 2), (5, 1)]);
        assert_eq!(s.prime_counts()[100], 25);
        assert_eq!(prime_pi(1_000_000).unwrap(), 78_498);
    }

    #[test]
    fn ulam_round_trip() {
        assert_eq!(ulam_position(1), (1, 0));
        assert_eq!(ulam_position(2), (1, 1));
        assert_eq!(ulam_position(3), (0, 1));
        for m in 0..10_000 {
            let (x, y) = ulam_position(m);
            assert_eq!(ulam_index(x, y), Some(m));
        }
    }

    #[test]
    fn ulam_extremes() {
        let (x, y) = ulam_position(u64::MAX);
        assert_eq!(ulam_index(x, y), Some(u64::MAX));
        assert_eq!(ulam_index(i64::MAX, 0), None);
    }

    #[test]
    fn euler_polynomial() {
        let q = quadratic_primes((1, 1, 41));
        assert_eq!(q.streak, 40);
        assert_eq!(q.discriminant, -163);
        assert_eq!(q.first_failure, 1681);
    }

    #[test]
    fn race() {
        let r = prime_race(100, 4).unwrap();
        assert_eq!(r, vec![(1, 11), (3, 13)]);
    }

    proptest! {
        #[test]
        fn factorisation_remultiplies(n in 1u64..u64::MAX) {
            let f = factor(n).unwrap();
            prop_assert_eq!(unfactor(&f).unwrap(), n);
            for &(p, _) in &f { prop_assert!(is_prime(p)); }
        }
    }
}
