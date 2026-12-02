//! Linear algebra and multivariable calculus: a port of v1 `js/linalg.js`, extended to the
//! scope of the technical design (§5.2).
//!
//! * [`dense`]: owned row-major [`Matrix`] (f64) and [`CMatrix`] (c64) with LU, QR, eigen,
//!   SVD, norms, condition numbers and structural properties; the heavy routines go
//!   through `faer`.
//! * [`exact`]: small exact rational matrices ([`RatMatrix`], `malachite` rationals): RREF,
//!   rank, nullspace, characteristic polynomial, rational eigenvalues and the Jordan normal
//!   form (≤ 6 × 6) with an exact transformation matrix.
//! * [`geometry`]: what v1 drew for 2 × 2 and 3 × 3 matrices as maps of space (eigenlines,
//!   singular axes, invariant planes, image of the grid, unit circle/square/cube/sphere,
//!   classification, polar and rotation-scale-shear decompositions), as plain data.
//! * [`iterative`]: matrix-free [`LinearOperator`]s, Lanczos, stochastic Lanczos quadrature
//!   and Hutchinson trace estimation.
//! * [`random`]: a seedable PRNG (no OS randomness), GOE/GUE/Wishart samplers and reference
//!   densities (semicircle, Marchenko–Pastur, Tracy–Widom β = 1, 2).
//! * [`spectra`]: histograms, Marchenko–Pastur and semicircle fits with KS distances,
//!   densities from Lanczos tridiagonals computed elsewhere.
//! * [`calculus`]: surfaces `z = f(x, y)` given as closures: gradients, Hessians, directional
//!   derivatives, Taylor quadratics, gradient fields and critical points with Hessian
//!   classification.

// Negated float comparisons (`!(x > 0.0)`) are used deliberately so NaN takes the
// rejecting branch.
#![allow(clippy::neg_cmp_op_on_partial_ord)]

pub mod calculus;
pub mod dense;
pub mod exact;
pub mod geometry;
pub mod iterative;
pub mod random;
pub mod spectra;

pub use dense::{CMatrix, DenseMatrix, Matrix, Scalar};
pub use exact::RatMatrix;
pub use iterative::LinearOperator;

use thiserror::Error;

/// Errors from the linear-algebra routines. Bad input is reported here, never by panicking.
#[derive(Debug, Clone, PartialEq, Error)]
pub enum LinalgError {
    /// Operand shapes do not fit together.
    #[error("dimension mismatch: {0}")]
    DimensionMismatch(String),
    /// The operation needs a square matrix.
    #[error("matrix is not square ({rows} × {cols})")]
    NotSquare { rows: usize, cols: usize },
    /// The operation needs a non-empty matrix.
    #[error("matrix is empty")]
    Empty,
    /// The matrix is singular (to working precision for floating-point matrices).
    #[error("matrix is singular")]
    Singular,
    /// An entry is NaN or infinite.
    #[error("matrix has a non-finite entry")]
    NonFinite,
    /// An iterative algorithm did not converge.
    #[error("{0} did not converge")]
    NoConvergence(&'static str),
    /// The input is larger than the routine supports.
    #[error("too large: {0}")]
    TooLarge(String),
    /// Any other invalid argument.
    #[error("invalid argument: {0}")]
    InvalidArgument(String),
}

/// Result alias for this module.
pub type Result<T> = core::result::Result<T, LinalgError>;
