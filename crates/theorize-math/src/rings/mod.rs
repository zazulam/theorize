//! Rings and number theory: a port of the v1 prototype `rings.js`.
//!
//! The module is split by topic:
//!
//! * [`arith`] — gcd, modular arithmetic, CRT, multiplicative functions, orders, primitive roots,
//!   sums of two squares, the logarithmic integral.
//! * [`primes`] — deterministic Miller–Rabin, Pollard rho, factorisation, the smallest-prime-factor
//!   sieve, and the prime-pattern data v1 draws (Ulam and Sacks spirals, prime races, quadratic
//!   polynomials).
//! * [`residues`] — Legendre, Jacobi and Kronecker symbols, Tonelli–Shanks, squares mod *n*,
//!   Gauss's lemma and the reciprocity table.
//! * [`zmod`] — the ring ℤ/*n*ℤ: tables, units, zero divisors, idempotents, nilpotents, ideals,
//!   the CRT, the unit group's structure, power maps and discrete logarithms.
//! * [`quadratic`] — the Gaussian integers ℤ\[i\] and Eisenstein integers ℤ\[ω\]: arithmetic,
//!   Euclid, factorisation, primes, and principal ideals as lattices.
//! * [`poly`] — polynomials over 𝔽ₚ: arithmetic, gcd, square-free, distinct- and equal-degree
//!   factorisation (Cantor–Zassenhaus), irreducibility, primitivity, counting irreducibles, a parser.
//! * [`field`] — finite fields 𝔽_{pⁿ} and general quotient rings 𝔽ₚ\[x\]/(f).
//!
//! Every public function validates its input and returns [`RingError`] rather than panicking.
//! Data that v1 renders (tables, lattice points, orbits, coordinates) is returned as plain
//! `serde`-serialisable structures.

pub mod arith;
pub mod field;
pub mod poly;
pub mod primes;
pub mod quadratic;
pub mod residues;
mod rng;
pub mod zmod;

pub use arith::*;
pub use field::{FiniteField, GfElement, PolyQuotientRing};
pub use poly::FpPoly;
pub use primes::{Factorization, Sieve, factor, is_prime};
pub use quadratic::{QuadInt, QuadRing};
pub use residues::{jacobi, kronecker, legendre, sqrt_mod_prime};
pub use rng::SplitMix64;
pub use zmod::Zmod;

/// Errors from the rings module.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RingError {
    /// A modulus of zero was given where a positive modulus is required.
    #[error("the modulus must be positive")]
    ZeroModulus,
    /// The argument must be prime.
    #[error("{0} is not prime")]
    NotPrime(u64),
    /// The element has no inverse.
    #[error("{0} is not invertible")]
    NotInvertible(String),
    /// Division by zero (an integer, a zero polynomial, a zero ring element).
    #[error("division by zero")]
    DivisionByZero,
    /// An intermediate or final value does not fit the integer type used.
    #[error("arithmetic overflow")]
    Overflow,
    /// The requested object is too large to compute or enumerate.
    #[error("{what} is too large (limit {limit})")]
    TooLarge {
        /// What was too large.
        what: &'static str,
        /// The limit that was exceeded.
        limit: u128,
    },
    /// Two operands belong to different rings (different p, moduli or extension degrees).
    #[error("operands belong to different rings")]
    Mismatch,
    /// The polynomial must be irreducible.
    #[error("the polynomial is not irreducible")]
    NotIrreducible,
    /// A system of congruences has no solution.
    #[error("the congruences are inconsistent")]
    Inconsistent,
    /// Some other invalid argument.
    #[error("invalid input: {0}")]
    Invalid(String),
    /// A polynomial could not be parsed.
    #[error("{0}")]
    Parse(String),
}

/// Result alias for the rings module.
pub type Result<T> = std::result::Result<T, RingError>;

/// The largest number of elements any function will enumerate one by one.
pub const MAX_ENUMERATE: u64 = 1 << 24;
/// The largest side length of any operation table (so at most `MAX_TABLE²` entries).
pub const MAX_TABLE: u64 = 1024;

pub(crate) fn check_enumerate(what: &'static str, size: u128) -> Result<()> {
    if size > MAX_ENUMERATE as u128 {
        Err(RingError::TooLarge {
            what,
            limit: MAX_ENUMERATE as u128,
        })
    } else {
        Ok(())
    }
}

pub(crate) fn check_table(what: &'static str, size: u128) -> Result<()> {
    if size > MAX_TABLE as u128 {
        Err(RingError::TooLarge {
            what,
            limit: MAX_TABLE as u128,
        })
    } else {
        Ok(())
    }
}
