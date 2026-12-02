//! Elementary number theory on machine integers: gcd, modular arithmetic, the Chinese remainder
//! theorem, multiplicative functions, multiplicative orders and primitive roots.

use super::primes::{Factorization, factor};
use super::{Result, RingError};

/// Greatest common divisor of two unsigned integers (`gcd(0, 0) = 0`).
pub fn gcd(mut a: u64, mut b: u64) -> u64 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

/// Greatest common divisor of two signed integers, as a non-negative number.
pub fn gcd_i128(a: i128, b: i128) -> u128 {
    let (mut a, mut b) = (a.unsigned_abs(), b.unsigned_abs());
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

/// Least common multiple (`lcm(a, 0) = 0`); errors on overflow.
pub fn lcm(a: u64, b: u64) -> Result<u64> {
    if a == 0 || b == 0 {
        return Ok(0);
    }
    (a / gcd(a, b)).checked_mul(b).ok_or(RingError::Overflow)
}

/// Extended Euclid: returns `(g, s, t)` with `g = gcd(a, b) ≥ 0` and `g = s·a + t·b`.
///
/// Inputs are limited to `|a|, |b| < 2¹²⁶` so that no intermediate overflows; larger
/// inputs give [`RingError::Overflow`].
pub fn xgcd(a: i128, b: i128) -> Result<(i128, i128, i128)> {
    const LIM: u128 = 1 << 126;
    if a.unsigned_abs() >= LIM || b.unsigned_abs() >= LIM {
        return Err(RingError::Overflow);
    }
    Ok(xgcd_raw(a, b))
}

pub(crate) fn xgcd_raw(a: i128, b: i128) -> (i128, i128, i128) {
    let (mut r0, mut r1, mut s0, mut s1, mut t0, mut t1) = (a, b, 1i128, 0i128, 0i128, 1i128);
    while r1 != 0 {
        let q = r0.div_euclid(r1);
        (r0, r1) = (r1, r0 - q * r1);
        (s0, s1) = (s1, s0 - q * s1);
        (t0, t1) = (t1, t0 - q * t1);
    }
    if r0 < 0 {
        (-r0, -s0, -t0)
    } else {
        (r0, s0, t0)
    }
}

/// The least non-negative residue of `a` mod `n`.
pub fn modulo(a: i128, n: u64) -> Result<u64> {
    if n == 0 {
        return Err(RingError::ZeroModulus);
    }
    Ok(a.rem_euclid(n as i128) as u64)
}

#[inline]
pub(crate) fn mulmod(a: u64, b: u64, n: u64) -> u64 {
    ((a as u128 * b as u128) % n as u128) as u64
}

#[inline]
pub(crate) fn addmod(a: u64, b: u64, n: u64) -> u64 {
    ((a as u128 + b as u128) % n as u128) as u64
}

#[inline]
pub(crate) fn submod(a: u64, b: u64, n: u64) -> u64 {
    let (a, b) = (a % n, b % n);
    if a >= b { a - b } else { n - (b - a) }
}

pub(crate) fn powmod(a: u64, mut e: u128, n: u64) -> u64 {
    if n == 1 {
        return 0;
    }
    let mut r = 1u64;
    let mut b = a % n;
    while e > 0 {
        if e & 1 == 1 {
            r = mulmod(r, b, n);
        }
        b = mulmod(b, b, n);
        e >>= 1;
    }
    r
}

/// `a·b mod n`.
pub fn mul_mod(a: u64, b: u64, n: u64) -> Result<u64> {
    if n == 0 {
        return Err(RingError::ZeroModulus);
    }
    Ok(mulmod(a, b, n))
}

/// `aᵉ mod n` by repeated squaring (`a⁰ = 1 mod n`).
pub fn pow_mod(a: u64, e: u64, n: u64) -> Result<u64> {
    if n == 0 {
        return Err(RingError::ZeroModulus);
    }
    Ok(powmod(a, e as u128, n))
}

/// The inverse of `a` mod `n`, if `gcd(a, n) = 1`.
pub fn mod_inverse(a: i128, n: u64) -> Result<u64> {
    if n == 0 {
        return Err(RingError::ZeroModulus);
    }
    let a = a.rem_euclid(n as i128);
    let (g, s, _) = xgcd_raw(a, n as i128);
    if g != 1 {
        return Err(RingError::NotInvertible(format!("{a} mod {n}")));
    }
    Ok(s.rem_euclid(n as i128) as u64)
}

pub(crate) fn inv_mod(a: u64, n: u64) -> Option<u64> {
    let (g, s, _) = xgcd_raw((a % n) as i128, n as i128);
    (g == 1).then(|| s.rem_euclid(n as i128) as u64)
}

/// Chinese remainder theorem for a system `x ≡ rᵢ (mod mᵢ)`.
///
/// The moduli need not be coprime; the system is checked for consistency. Returns `(x, m)` with
/// `m = lcm(mᵢ)` and `0 ≤ x < m`. An empty system gives `(0, 1)`.
pub fn crt(congruences: &[(i128, u64)]) -> Result<(u64, u64)> {
    let (mut x, mut m) = (0u64, 1u64);
    for &(r, n) in congruences {
        if n == 0 {
            return Err(RingError::ZeroModulus);
        }
        let r = r.rem_euclid(n as i128) as u64;
        // Solve x + m·t ≡ r (mod n).
        let g = gcd(m, n);
        let diff = (r as i128 - x as i128).rem_euclid(n as i128) as u64;
        if !diff.is_multiple_of(g) {
            return Err(RingError::Inconsistent);
        }
        let n_g = n / g;
        let new_m = (m as u128) * (n_g as u128);
        if new_m > u64::MAX as u128 {
            return Err(RingError::Overflow);
        }
        let t = if n_g == 1 {
            0
        } else {
            let inv = inv_mod((m / g) % n_g, n_g).ok_or(RingError::Inconsistent)?;
            mulmod((diff / g) % n_g, inv, n_g)
        };
        let new_m = new_m as u64;
        x = ((x as u128 + m as u128 * t as u128) % new_m as u128) as u64;
        m = new_m;
    }
    Ok((x, m))
}

fn require_positive(n: u64) -> Result<()> {
    if n == 0 {
        Err(RingError::Invalid("n must be positive".into()))
    } else {
        Ok(())
    }
}

/// Euler's totient φ(n): the number of units of ℤ/nℤ.
pub fn euler_phi(n: u64) -> Result<u64> {
    require_positive(n)?;
    Ok(phi_from(&factor(n)?))
}

pub(crate) fn phi_from(f: &Factorization) -> u64 {
    f.iter()
        .fold(1u64, |acc, &(p, e)| acc * (p - 1) * p.pow(e - 1))
}

/// Carmichael's λ(n): the exponent of (ℤ/nℤ)ˣ, the least m with aᵐ ≡ 1 for every unit a.
pub fn carmichael_lambda(n: u64) -> Result<u64> {
    require_positive(n)?;
    lambda_from(&factor(n)?)
}

pub(crate) fn lambda_from(f: &Factorization) -> Result<u64> {
    let mut l = 1u64;
    for &(p, e) in f {
        let part = if p == 2 && e >= 3 {
            1u64 << (e - 2)
        } else {
            (p - 1) * p.pow(e - 1)
        };
        l = lcm(l, part)?;
    }
    Ok(l)
}

/// The positive divisors of `n`, in increasing order.
pub fn divisors(n: u64) -> Result<Vec<u64>> {
    require_positive(n)?;
    Ok(divisors_from(&factor(n)?))
}

pub(crate) fn divisors_from(f: &Factorization) -> Vec<u64> {
    let mut d = vec![1u64];
    for &(p, e) in f {
        let mut next = Vec::with_capacity(d.len() * (e as usize + 1));
        for &x in &d {
            let mut y = x;
            for k in 0..=e {
                next.push(y);
                if k < e {
                    y *= p;
                }
            }
        }
        d = next;
    }
    d.sort_unstable();
    d
}

/// The Möbius function μ(n): 0 if n has a square factor, else (−1)^(number of prime factors).
pub fn mobius(n: u64) -> Result<i8> {
    require_positive(n)?;
    let f = factor(n)?;
    Ok(if f.iter().any(|&(_, e)| e > 1) {
        0
    } else if f.len() % 2 == 1 {
        -1
    } else {
        1
    })
}

/// The radical rad(n): the product of the distinct primes dividing n.
pub fn radical(n: u64) -> Result<u64> {
    require_positive(n)?;
    Ok(factor(n)?.iter().map(|&(p, _)| p).product())
}

/// The number ω(n) of distinct prime factors of n.
pub fn omega(n: u64) -> Result<usize> {
    require_positive(n)?;
    Ok(factor(n)?.len())
}

/// The multiplicative order of `a` mod `n`, or `None` if `a` is not a unit (order 1 when n = 1).
pub fn multiplicative_order(a: u64, n: u64) -> Result<Option<u64>> {
    require_positive(n)?;
    if n == 1 {
        return Ok(Some(1));
    }
    if gcd(a % n, n) != 1 {
        return Ok(None);
    }
    let fac = factor(n)?;
    Ok(Some(order_with_lambda(a % n, n, lambda_from(&fac)?)?))
}

/// Order of a unit `a` mod `n`, given a multiple `m` of it (such as λ(n)).
pub(crate) fn order_with_lambda(a: u64, n: u64, m: u64) -> Result<u64> {
    let mut o = m;
    for (q, _) in factor(m)? {
        while o.is_multiple_of(q) && powmod(a, (o / q) as u128, n) == 1 % n {
            o /= q;
        }
    }
    Ok(o)
}

/// Whether (ℤ/nℤ)ˣ is cyclic, i.e. n is 1, 2, 4, pᵏ or 2pᵏ for an odd prime p.
pub fn has_primitive_root(n: u64) -> Result<bool> {
    require_positive(n)?;
    if n <= 4 {
        return Ok(true);
    }
    let m = if n.is_multiple_of(2) { n / 2 } else { n };
    if m % 2 == 0 {
        return Ok(false);
    }
    Ok(factor(m)?.len() == 1)
}

/// The smallest primitive root mod n (a generator of (ℤ/nℤ)ˣ), or `None` if there is none.
///
/// Matches v1: the answer for n = 1 is 0 and for n = 2 it is 1.
pub fn primitive_root(n: u64) -> Result<Option<u64>> {
    if !has_primitive_root(n)? {
        return Ok(None);
    }
    if n <= 2 {
        return Ok(Some(n - 1));
    }
    let ph = euler_phi(n)?;
    let qs: Vec<u64> = factor(ph)?.into_iter().map(|(q, _)| q).collect();
    let mut g = 2u64;
    while g < n {
        if gcd(g, n) == 1 && qs.iter().all(|&q| powmod(g, (ph / q) as u128, n) != 1) {
            return Ok(Some(g));
        }
        g += 1;
    }
    Ok(None)
}

/// All primitive roots mod n in increasing order (empty if there are none).
///
/// These are gᵏ for the smallest root g and gcd(k, φ(n)) = 1; there are φ(φ(n)) of them.
pub fn primitive_roots(n: u64) -> Result<Vec<u64>> {
    let Some(g) = primitive_root(n)? else {
        return Ok(Vec::new());
    };
    if n <= 2 {
        return Ok(vec![g]);
    }
    let ph = euler_phi(n)?;
    super::check_enumerate("φ(n)", ph as u128)?;
    let mut out = Vec::new();
    let mut x = 1u64;
    for k in 0..ph {
        if gcd(k, ph) == 1 {
            out.push(x);
        }
        x = mulmod(x, g, n);
    }
    out.sort_unstable();
    Ok(out)
}

/// Cornacchia/Hermite–Serret: write a prime p ≡ 1 (mod 4) (or p = 2) as a² + b² with a ≥ b > 0.
fn two_squares_prime(p: u64) -> Option<(u64, u64)> {
    if p == 2 {
        return Some((1, 1));
    }
    if p % 4 != 1 {
        return None;
    }
    let r = super::residues::sqrt_mod_prime_raw(p - 1, p)?;
    let (mut a, mut b) = (p, r.max(p - r));
    let lim = isqrt(p as u128) as u64;
    while b > lim {
        (a, b) = (b, a % b);
    }
    let rest = p - b * b;
    let c = isqrt(rest as u128) as u64;
    (c * c == rest).then_some((b.max(c), b.min(c)))
}

/// Integer square root ⌊√n⌋.
pub fn isqrt(n: u128) -> u128 {
    if n < 2 {
        return n;
    }
    let mut x = (n as f64).sqrt() as u128;
    while x.checked_mul(x).is_none_or(|s| s > n) {
        x -= 1;
    }
    while (x + 1).checked_mul(x + 1).is_some_and(|s| s <= n) {
        x += 1;
    }
    x
}

/// A representation n = a² + b² with a ≥ b ≥ 0, if one exists.
///
/// By Fermat and Euler, it exists exactly when every prime ≡ 3 (mod 4) divides n to an even power.
/// The representation is built from the primes with the Brahmagupta–Fibonacci identity (the
/// Gaussian-integer product).
pub fn sum_of_two_squares(n: u64) -> Result<Option<(u64, u64)>> {
    if n == 0 {
        return Ok(Some((0, 0)));
    }
    let (mut a, mut b) = (1u128, 0u128);
    let mut scale = 1u128;
    for (p, e) in factor(n)? {
        if p % 4 == 3 {
            if e % 2 == 1 {
                return Ok(None);
            }
            scale *= (p as u128).pow(e / 2);
            continue;
        }
        let Some((c, d)) = two_squares_prime(p) else {
            return Ok(None);
        };
        let (c, d) = (c as i128, d as i128);
        for _ in 0..e {
            let (x, y) = (a as i128, b as i128);
            a = (x * c - y * d).unsigned_abs();
            b = (x * d + y * c).unsigned_abs();
        }
    }
    let (a, b) = (a * scale, b * scale);
    Ok(Some((a.max(b) as u64, a.min(b) as u64)))
}

/// The logarithmic integral li(x) by Ramanujan's series (−∞ for x ≤ 1), as in v1.
pub fn li(x: f64) -> f64 {
    if x.is_nan() {
        return f64::NAN;
    }
    if x <= 1.0 {
        return f64::NEG_INFINITY;
    }
    let l = x.ln();
    let (mut s, mut term, mut inner) = (0.0f64, 1.0f64, 0.0f64);
    for n in 1..200 {
        term *= l / n as f64;
        if (n - 1) % 2 == 0 {
            inner += 1.0 / n as f64;
        }
        let sign = if n % 2 == 1 { 1.0 } else { -1.0 };
        let add = sign * term / 2f64.powi(n - 1) * inner;
        s += add;
        if add.abs() < 1e-17 * s.abs() {
            break;
        }
    }
    std::f64::consts::EULER_GAMMA + l.ln() + x.sqrt() * s
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn known_values() {
        assert_eq!(gcd(12, 18), 6);
        assert_eq!(lcm(4, 6).unwrap(), 12);
        assert_eq!(euler_phi(36).unwrap(), 12);
        assert_eq!(euler_phi(1).unwrap(), 1);
        assert_eq!(carmichael_lambda(8).unwrap(), 2);
        assert_eq!(carmichael_lambda(15).unwrap(), 4);
        assert_eq!(divisors(12).unwrap(), vec![1, 2, 3, 4, 6, 12]);
        assert_eq!(mobius(30).unwrap(), -1);
        assert_eq!(mobius(12).unwrap(), 0);
        assert_eq!(mobius(1).unwrap(), 1);
        assert_eq!(radical(72).unwrap(), 6);
        assert_eq!(mod_inverse(3, 7).unwrap(), 5);
        assert!(mod_inverse(2, 4).is_err());
        assert_eq!(pow_mod(2, 10, 1000).unwrap(), 24);
        assert!(pow_mod(2, 10, 0).is_err());
        assert_eq!(primitive_root(7).unwrap(), Some(3));
        assert_eq!(primitive_root(8).unwrap(), None);
        assert_eq!(primitive_root(9).unwrap(), Some(2));
        assert_eq!(primitive_roots(7).unwrap(), vec![3, 5]);
        assert_eq!(primitive_roots(19).unwrap().len(), 6);
        assert_eq!(multiplicative_order(2, 7).unwrap(), Some(3));
        assert_eq!(multiplicative_order(2, 4).unwrap(), None);
        assert!(has_primitive_root(50).unwrap());
        assert!(!has_primitive_root(15).unwrap());
        assert_eq!(xgcd(240, 46).unwrap().0, 2);
    }

    #[test]
    fn crt_cases() {
        assert_eq!(crt(&[(2, 3), (3, 5), (2, 7)]).unwrap(), (23, 105));
        assert_eq!(crt(&[(1, 4), (3, 6)]).unwrap(), (9, 12));
        assert_eq!(crt(&[(0, 4), (1, 6)]), Err(RingError::Inconsistent));
        assert_eq!(crt(&[]).unwrap(), (0, 1));
    }

    #[test]
    fn two_squares() {
        assert_eq!(sum_of_two_squares(5).unwrap(), Some((2, 1)));
        assert_eq!(sum_of_two_squares(3).unwrap(), None);
        assert_eq!(sum_of_two_squares(9).unwrap(), Some((3, 0)));
        for n in 1..2000u64 {
            if let Some((a, b)) = sum_of_two_squares(n).unwrap() {
                assert_eq!(a * a + b * b, n);
            }
        }
        assert_eq!(sum_of_two_squares(21).unwrap(), None);
    }

    #[test]
    fn li_values() {
        assert!((li(2.0) - 1.045_163_780_117_493).abs() < 1e-9);
        assert!((li(1e6) - 78_627.549_159_5).abs() < 1e-3);
    }

    proptest! {
        #[test]
        fn crt_round_trips(x in 0u64..1_000_000, a in 1u64..2000, b in 1u64..2000) {
            let (r, m) = crt(&[(x as i128, a), (x as i128, b)]).unwrap();
            prop_assert_eq!(m, lcm(a, b).unwrap());
            prop_assert_eq!(r % a, x % a);
            prop_assert_eq!(r % b, x % b);
            prop_assert_eq!(r, x % m);
        }

        #[test]
        fn xgcd_bezout(a in -1_000_000i128..1_000_000, b in -1_000_000i128..1_000_000) {
            let (g, s, t) = xgcd(a, b).unwrap();
            prop_assert_eq!(g, gcd_i128(a, b) as i128);
            prop_assert_eq!(s * a + t * b, g);
        }
    }
}
