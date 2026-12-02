//! Dense matrices over f64 and c64.
//!
//! [`DenseMatrix<T>`] is a small owned row-major matrix that serialises with serde as
//! `{ "rows": r, "cols": c, "data": [...] }`. [`Matrix`] and [`CMatrix`] are its real and
//! complex instances. Cheap operations (products, transposes, norms, structural checks) are
//! implemented directly; factorisations (LU, QR, eigen, SVD, Cholesky) convert to `faer` and
//! back. Use [`DenseMatrix::to_faer`] / [`DenseMatrix::from_faer`] to hand matrices to `faer`
//! yourself.

use core::fmt::Debug;
use core::ops::{Add, Div, Index, Mul, Neg, Sub, SubAssign};

use faer::{Mat, MatRef, Side};
use num_complex::Complex64;
use serde::{Deserialize, Deserializer, Serialize};

use super::{LinalgError, Result};

/// Relative tolerance used by the structural predicates when none is given.
pub const DEFAULT_RTOL: f64 = 1e-10;

/// Entry type of a [`DenseMatrix`]: implemented for `f64` and [`Complex64`].
pub trait Scalar:
    Copy
    + PartialEq
    + Debug
    + Add<Output = Self>
    + Sub<Output = Self>
    + Mul<Output = Self>
    + Div<Output = Self>
    + Neg<Output = Self>
    + SubAssign
    + Send
    + Sync
    + 'static
{
    /// Additive identity.
    const ZERO: Self;
    /// Multiplicative identity.
    const ONE: Self;
    /// Complex conjugate (identity for reals).
    fn conj(self) -> Self;
    /// Modulus.
    fn modulus(self) -> f64;
    /// Real part.
    fn re(self) -> f64;
    /// Embed a real number.
    fn from_f64(x: f64) -> Self;
    /// Whether every component is finite.
    fn finite(self) -> bool;
}

impl Scalar for f64 {
    const ZERO: Self = 0.0;
    const ONE: Self = 1.0;
    fn conj(self) -> Self {
        self
    }
    fn modulus(self) -> f64 {
        self.abs()
    }
    fn re(self) -> f64 {
        self
    }
    fn from_f64(x: f64) -> Self {
        x
    }
    fn finite(self) -> bool {
        self.is_finite()
    }
}

impl Scalar for Complex64 {
    const ZERO: Self = Complex64::new(0.0, 0.0);
    const ONE: Self = Complex64::new(1.0, 0.0);
    fn conj(self) -> Self {
        Complex64::conj(&self)
    }
    fn modulus(self) -> f64 {
        self.norm()
    }
    fn re(self) -> f64 {
        self.re
    }
    fn from_f64(x: f64) -> Self {
        Complex64::new(x, 0.0)
    }
    fn finite(self) -> bool {
        self.re.is_finite() && self.im.is_finite()
    }
}

/// An owned dense matrix stored row-major.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DenseMatrix<T> {
    rows: usize,
    cols: usize,
    data: Vec<T>,
}

/// Real dense matrix.
pub type Matrix = DenseMatrix<f64>;
/// Complex dense matrix.
pub type CMatrix = DenseMatrix<Complex64>;

impl<'de, T: Deserialize<'de>> Deserialize<'de> for DenseMatrix<T> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> core::result::Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct Repr<T> {
            rows: usize,
            cols: usize,
            data: Vec<T>,
        }
        let r = Repr::<T>::deserialize(d)?;
        if r.rows.checked_mul(r.cols) != Some(r.data.len()) {
            return Err(serde::de::Error::custom(format!(
                "matrix data has {} entries, expected {} × {}",
                r.data.len(),
                r.rows,
                r.cols
            )));
        }
        Ok(DenseMatrix {
            rows: r.rows,
            cols: r.cols,
            data: r.data,
        })
    }
}

impl<T> Index<(usize, usize)> for DenseMatrix<T> {
    type Output = T;
    /// Entry `(i, j)`. Panics when out of range, like slice indexing; use
    /// [`DenseMatrix::get`] for a checked lookup.
    fn index(&self, (i, j): (usize, usize)) -> &T {
        assert!(i < self.rows && j < self.cols, "matrix index out of range");
        &self.data[i * self.cols + j]
    }
}

/// LU factorisation with partial pivoting: row `perm[i]` of `A` is row `i` of `L·U`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Lu<T> {
    /// Row permutation.
    pub perm: Vec<usize>,
    /// Unit lower-triangular factor.
    pub l: DenseMatrix<T>,
    /// Upper-triangular factor.
    pub u: DenseMatrix<T>,
}

/// Thin QR factorisation `A = Q·R`, `Q` with orthonormal columns, `R` upper triangular with
/// a real non-negative diagonal.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Qr<T> {
    pub q: DenseMatrix<T>,
    pub r: DenseMatrix<T>,
}

/// Thin singular value decomposition `A = U·diag(s)·Vᴴ`, `s` non-increasing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Svd<T> {
    pub u: DenseMatrix<T>,
    pub s: Vec<f64>,
    pub v: DenseMatrix<T>,
}

/// General eigendecomposition: `A·vectors[:, k] = values[k]·vectors[:, k]`, unit-norm
/// eigenvectors, sorted by real part then imaginary part, both descending.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Eigen {
    pub values: Vec<Complex64>,
    pub vectors: CMatrix,
}

/// Eigendecomposition of a symmetric / Hermitian matrix: real eigenvalues in ascending order
/// and orthonormal eigenvectors (columns).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HermitianEigen<T> {
    pub values: Vec<f64>,
    pub vectors: DenseMatrix<T>,
}

/// Polar decomposition `A = U·P`: `U` unitary (orthogonal), `P` Hermitian positive
/// semidefinite. `U` is the rotation/reflection part, `P` the stretch.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Polar<T> {
    pub unitary: DenseMatrix<T>,
    pub positive: DenseMatrix<T>,
}

/// Structural properties, each checked to a relative tolerance.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Properties {
    pub square: bool,
    /// `A = Aᵀ`.
    pub symmetric: bool,
    /// `A = Aᴴ` (same as `symmetric` for real matrices).
    pub hermitian: bool,
    /// `A = −Aᴴ`.
    pub skew_hermitian: bool,
    /// `AᴴA = I` (orthogonal for real matrices).
    pub unitary: bool,
    /// `AᴴA = AAᴴ`.
    pub normal: bool,
    /// Hermitian with all eigenvalues positive.
    pub positive_definite: bool,
    /// Full rank (square only).
    pub invertible: bool,
    pub diagonal: bool,
    pub upper_triangular: bool,
    pub lower_triangular: bool,
}

impl<T: Scalar> DenseMatrix<T> {
    /// A matrix from row-major data.
    pub fn new(rows: usize, cols: usize, data: Vec<T>) -> Result<Self> {
        if rows.checked_mul(cols) != Some(data.len()) {
            return Err(LinalgError::DimensionMismatch(format!(
                "{} entries for a {rows} × {cols} matrix",
                data.len()
            )));
        }
        Ok(Self { rows, cols, data })
    }

    /// The zero matrix.
    pub fn zeros(rows: usize, cols: usize) -> Self {
        Self {
            rows,
            cols,
            data: vec![T::ZERO; rows * cols],
        }
    }

    /// The `n × n` identity.
    pub fn identity(n: usize) -> Self {
        Self::from_fn(n, n, |i, j| if i == j { T::ONE } else { T::ZERO })
    }

    /// A matrix with entry `(i, j)` equal to `f(i, j)`.
    pub fn from_fn(rows: usize, cols: usize, mut f: impl FnMut(usize, usize) -> T) -> Self {
        let mut data = Vec::with_capacity(rows * cols);
        for i in 0..rows {
            for j in 0..cols {
                data.push(f(i, j));
            }
        }
        Self { rows, cols, data }
    }

    /// A matrix from a slice of rows, which must all have the same length.
    pub fn from_rows<R: AsRef<[T]>>(rows: &[R]) -> Result<Self> {
        let cols = rows.first().map_or(0, |r| r.as_ref().len());
        let mut data = Vec::with_capacity(rows.len() * cols);
        for r in rows {
            let r = r.as_ref();
            if r.len() != cols {
                return Err(LinalgError::DimensionMismatch("ragged rows".into()));
            }
            data.extend_from_slice(r);
        }
        Ok(Self {
            rows: rows.len(),
            cols,
            data,
        })
    }

    /// The diagonal matrix with the given diagonal.
    pub fn diagonal(d: &[T]) -> Self {
        Self::from_fn(d.len(), d.len(), |i, j| if i == j { d[i] } else { T::ZERO })
    }

    pub fn rows(&self) -> usize {
        self.rows
    }
    pub fn cols(&self) -> usize {
        self.cols
    }
    /// `(rows, cols)`.
    pub fn shape(&self) -> (usize, usize) {
        (self.rows, self.cols)
    }
    pub fn is_square(&self) -> bool {
        self.rows == self.cols
    }
    /// Row-major entries.
    pub fn data(&self) -> &[T] {
        &self.data
    }
    pub fn into_data(self) -> Vec<T> {
        self.data
    }
    /// Entry `(i, j)`, or `None` when out of range.
    pub fn get(&self, i: usize, j: usize) -> Option<T> {
        (i < self.rows && j < self.cols).then(|| self.data[i * self.cols + j])
    }
    /// Set entry `(i, j)`.
    pub fn set(&mut self, i: usize, j: usize, x: T) -> Result<()> {
        if i >= self.rows || j >= self.cols {
            return Err(LinalgError::InvalidArgument(format!(
                "index ({i}, {j}) out of range"
            )));
        }
        self.data[i * self.cols + j] = x;
        Ok(())
    }
    /// Row `i`.
    pub fn row(&self, i: usize) -> Option<&[T]> {
        (i < self.rows).then(|| &self.data[i * self.cols..(i + 1) * self.cols])
    }
    /// Column `j`, copied.
    pub fn col(&self, j: usize) -> Option<Vec<T>> {
        (j < self.cols).then(|| {
            (0..self.rows)
                .map(|i| self.data[i * self.cols + j])
                .collect()
        })
    }
    #[inline]
    pub(crate) fn at(&self, i: usize, j: usize) -> T {
        self.data[i * self.cols + j]
    }

    /// Whether every entry is finite.
    pub fn is_finite(&self) -> bool {
        self.data.iter().all(|x| x.finite())
    }

    /// Apply `f` to every entry.
    pub fn map<U: Scalar>(&self, f: impl Fn(T) -> U) -> DenseMatrix<U> {
        DenseMatrix {
            rows: self.rows,
            cols: self.cols,
            data: self.data.iter().map(|&x| f(x)).collect(),
        }
    }

    /// `Aᵀ`.
    pub fn transpose(&self) -> Self {
        Self::from_fn(self.cols, self.rows, |i, j| self.at(j, i))
    }

    /// `Aᴴ` (conjugate transpose; same as the transpose for reals).
    pub fn adjoint(&self) -> Self {
        Self::from_fn(self.cols, self.rows, |i, j| self.at(j, i).conj())
    }

    /// `A·B`.
    pub fn matmul(&self, b: &Self) -> Result<Self> {
        if self.cols != b.rows {
            return Err(LinalgError::DimensionMismatch(format!(
                "({} × {}) · ({} × {})",
                self.rows, self.cols, b.rows, b.cols
            )));
        }
        let mut out = Self::zeros(self.rows, b.cols);
        for i in 0..self.rows {
            for k in 0..self.cols {
                let a = self.at(i, k);
                if a == T::ZERO {
                    continue;
                }
                for j in 0..b.cols {
                    out.data[i * b.cols + j] = out.data[i * b.cols + j] + a * b.at(k, j);
                }
            }
        }
        Ok(out)
    }

    /// `A·x`.
    pub fn matvec(&self, x: &[T]) -> Result<Vec<T>> {
        if x.len() != self.cols {
            return Err(LinalgError::DimensionMismatch(format!(
                "vector of length {} for a matrix with {} columns",
                x.len(),
                self.cols
            )));
        }
        Ok((0..self.rows)
            .map(|i| (0..self.cols).fold(T::ZERO, |s, j| s + self.at(i, j) * x[j]))
            .collect())
    }

    fn zip_with(&self, b: &Self, f: impl Fn(T, T) -> T) -> Result<Self> {
        if self.shape() != b.shape() {
            return Err(LinalgError::DimensionMismatch("shapes differ".into()));
        }
        Ok(Self {
            rows: self.rows,
            cols: self.cols,
            data: self
                .data
                .iter()
                .zip(&b.data)
                .map(|(&x, &y)| f(x, y))
                .collect(),
        })
    }

    /// `A + B`.
    pub fn add(&self, b: &Self) -> Result<Self> {
        self.zip_with(b, |x, y| x + y)
    }

    /// `A − B`.
    pub fn sub(&self, b: &Self) -> Result<Self> {
        self.zip_with(b, |x, y| x - y)
    }

    /// `c·A`.
    pub fn scale(&self, c: T) -> Self {
        self.map(|x| c * x)
    }

    /// Trace (square matrices only).
    pub fn trace(&self) -> Result<T> {
        self.require_square()?;
        Ok((0..self.rows).fold(T::ZERO, |s, i| s + self.at(i, i)))
    }

    /// Largest entry modulus.
    pub fn max_abs(&self) -> f64 {
        self.data.iter().fold(0.0, |m, x| m.max(x.modulus()))
    }

    /// Frobenius norm.
    pub fn norm_fro(&self) -> f64 {
        self.data
            .iter()
            .map(|x| x.modulus().powi(2))
            .sum::<f64>()
            .sqrt()
    }

    /// Operator 1-norm (largest column sum of moduli).
    pub fn norm_1(&self) -> f64 {
        (0..self.cols)
            .map(|j| (0..self.rows).map(|i| self.at(i, j).modulus()).sum::<f64>())
            .fold(0.0, f64::max)
    }

    /// Operator ∞-norm (largest row sum of moduli).
    pub fn norm_inf(&self) -> f64 {
        (0..self.rows)
            .map(|i| (0..self.cols).map(|j| self.at(i, j).modulus()).sum::<f64>())
            .fold(0.0, f64::max)
    }

    /// Copy into a `faer` matrix.
    pub fn to_faer(&self) -> Mat<T> {
        Mat::from_fn(self.rows, self.cols, |i, j| self.at(i, j))
    }

    /// Copy from a `faer` matrix view.
    pub fn from_faer(m: MatRef<'_, T>) -> Self {
        Self::from_fn(m.nrows(), m.ncols(), |i, j| m[(i, j)])
    }

    pub(crate) fn require_square(&self) -> Result<()> {
        if self.rows != self.cols {
            return Err(LinalgError::NotSquare {
                rows: self.rows,
                cols: self.cols,
            });
        }
        Ok(())
    }

    pub(crate) fn require_finite(&self) -> Result<()> {
        if self.is_finite() {
            Ok(())
        } else {
            Err(LinalgError::NonFinite)
        }
    }

    fn require_factorisable(&self) -> Result<()> {
        if self.rows == 0 || self.cols == 0 {
            return Err(LinalgError::Empty);
        }
        self.require_finite()
    }

    fn tol_abs(&self, rtol: f64) -> f64 {
        rtol * self.max_abs().max(1.0)
    }

    fn close(&self, b: &Self, tol: f64) -> bool {
        self.shape() == b.shape()
            && self
                .data
                .iter()
                .zip(&b.data)
                .all(|(&x, &y)| (x - y).modulus() <= tol)
    }

    /// `A = Aᵀ` to relative tolerance `rtol`.
    pub fn is_symmetric(&self, rtol: f64) -> bool {
        self.is_square() && self.close(&self.transpose(), self.tol_abs(rtol))
    }

    /// `A = Aᴴ` to relative tolerance `rtol`.
    pub fn is_hermitian(&self, rtol: f64) -> bool {
        self.is_square() && self.close(&self.adjoint(), self.tol_abs(rtol))
    }

    /// `A = −Aᴴ` to relative tolerance `rtol`.
    pub fn is_skew_hermitian(&self, rtol: f64) -> bool {
        self.is_square() && self.close(&self.adjoint().scale(-T::ONE), self.tol_abs(rtol))
    }

    /// `AᴴA = I` to relative tolerance `rtol` (orthogonal / unitary).
    pub fn is_unitary(&self, rtol: f64) -> bool {
        if !self.is_square() {
            return false;
        }
        let Ok(p) = self.adjoint().matmul(self) else {
            return false;
        };
        p.close(
            &Self::identity(self.rows),
            rtol * self.max_abs().powi(2).max(1.0),
        )
    }

    /// Alias of [`is_unitary`](Self::is_unitary), the usual word for real matrices.
    pub fn is_orthogonal(&self, rtol: f64) -> bool {
        self.is_unitary(rtol)
    }

    /// `AᴴA = AAᴴ` to relative tolerance `rtol`.
    pub fn is_normal(&self, rtol: f64) -> bool {
        if !self.is_square() {
            return false;
        }
        let h = self.adjoint();
        match (h.matmul(self), self.matmul(&h)) {
            (Ok(a), Ok(b)) => a.close(&b, rtol * self.max_abs().powi(2).max(1.0)),
            _ => false,
        }
    }

    fn is_triangular(&self, upper: bool, tol: f64) -> bool {
        (0..self.rows).all(|i| {
            (0..self.cols).all(|j| {
                let outside = if upper { i > j } else { i < j };
                !outside || self.at(i, j).modulus() <= tol
            })
        })
    }
}

impl Matrix {
    /// Complexify.
    pub fn to_complex(&self) -> CMatrix {
        self.map(Complex64::from)
    }
}

impl CMatrix {
    /// Real parts.
    pub fn re(&self) -> Matrix {
        self.map(|z| z.re)
    }
    /// Imaginary parts.
    pub fn im(&self) -> Matrix {
        self.map(|z| z.im)
    }
}

/// Factorisations backed by `faer`, stamped out for `f64` and `c64`.
macro_rules! impl_faer {
    ($t:ty) => {
        impl DenseMatrix<$t> {
            /// Determinant (square matrices; `1` for the empty matrix).
            pub fn det(&self) -> Result<$t> {
                self.require_square()?;
                self.require_finite()?;
                if self.rows == 0 {
                    return Ok(<$t as Scalar>::ONE);
                }
                Ok(self.to_faer().determinant())
            }

            /// LU factorisation with partial pivoting (square matrices).
            pub fn lu(&self) -> Result<Lu<$t>> {
                self.require_square()?;
                self.require_factorisable()?;
                let f = self.to_faer();
                let lu = f.partial_piv_lu();
                let (fwd, _) = lu.P().arrays();
                Ok(Lu {
                    perm: fwd.to_vec(),
                    l: Self::from_faer(lu.L()),
                    u: Self::from_faer(lu.U()),
                })
            }

            /// Solve `A·X = B` for square non-singular `A`.
            pub fn solve(&self, b: &Self) -> Result<Self> {
                self.require_square()?;
                if b.rows != self.rows {
                    return Err(LinalgError::DimensionMismatch(format!(
                        "right-hand side has {} rows, expected {}",
                        b.rows, self.rows
                    )));
                }
                b.require_finite()?;
                let Lu { perm, l, u } = self.lu()?;
                let n = self.rows;
                let umax = (0..n).fold(0.0f64, |m, i| m.max(u.at(i, i).modulus()));
                let tiny = umax * (n as f64) * f64::EPSILON;
                if (0..n).any(|i| u.at(i, i).modulus() <= tiny) {
                    return Err(LinalgError::Singular);
                }
                let mut x = Self::from_fn(n, b.cols, |i, j| b.at(perm[i], j));
                for c in 0..b.cols {
                    for i in 0..n {
                        let mut s = x.at(i, c);
                        for k in 0..i {
                            s -= l.at(i, k) * x.at(k, c);
                        }
                        x.data[i * b.cols + c] = s;
                    }
                    for i in (0..n).rev() {
                        let mut s = x.at(i, c);
                        for k in i + 1..n {
                            s -= u.at(i, k) * x.at(k, c);
                        }
                        x.data[i * b.cols + c] = s / u.at(i, i);
                    }
                }
                Ok(x)
            }

            /// Solve `A·x = b` for a vector `b`.
            pub fn solve_vec(&self, b: &[$t]) -> Result<Vec<$t>> {
                Ok(self.solve(&Self::new(b.len(), 1, b.to_vec())?)?.data)
            }

            /// `A⁻¹`.
            pub fn inverse(&self) -> Result<Self> {
                self.solve(&Self::identity(self.rows))
            }

            /// Thin QR factorisation with non-negative real diagonal of `R`.
            pub fn qr(&self) -> Result<Qr<$t>> {
                self.require_factorisable()?;
                let f = self.to_faer();
                let qr = f.qr();
                let mut q = Self::from_faer(qr.compute_thin_Q().as_ref());
                let mut r = Self::from_faer(qr.thin_R());
                for i in 0..r.rows.min(r.cols) {
                    let d = r.at(i, i);
                    let m = d.modulus();
                    if m > 0.0 {
                        let ph = d / <$t as Scalar>::from_f64(m);
                        for j in 0..r.cols {
                            r.data[i * r.cols + j] = ph.conj() * r.at(i, j);
                        }
                        for k in 0..q.rows {
                            q.data[k * q.cols + i] = q.at(k, i) * ph;
                        }
                    }
                }
                Ok(Qr { q, r })
            }

            /// Thin SVD `A = U·diag(s)·Vᴴ`.
            pub fn svd(&self) -> Result<Svd<$t>> {
                self.require_factorisable()?;
                let f = self.to_faer();
                let svd = f
                    .thin_svd()
                    .map_err(|_| LinalgError::NoConvergence("SVD"))?;
                Ok(Svd {
                    u: Self::from_faer(svd.U()),
                    s: svd.S().column_vector().iter().map(|x| x.re()).collect(),
                    v: Self::from_faer(svd.V()),
                })
            }

            /// Singular values, non-increasing.
            pub fn singular_values(&self) -> Result<Vec<f64>> {
                self.require_factorisable()?;
                let f = self.to_faer();
                let s = f
                    .singular_values()
                    .map_err(|_| LinalgError::NoConvergence("SVD"))?;
                Ok(s.into_iter().map(|x| x.re()).collect())
            }

            /// Numerical rank: singular values above `tol`, by default
            /// `max(m, n)·σ₁·ε`.
            pub fn rank(&self, tol: Option<f64>) -> Result<usize> {
                if self.rows == 0 || self.cols == 0 {
                    return Ok(0);
                }
                let s = self.singular_values()?;
                let s1 = s.first().copied().unwrap_or(0.0);
                let tol = tol.unwrap_or(self.rows.max(self.cols) as f64 * s1 * f64::EPSILON);
                Ok(s.iter().filter(|&&x| x > tol).count())
            }

            /// Spectral norm `σ₁`.
            pub fn norm_2(&self) -> Result<f64> {
                if self.rows == 0 || self.cols == 0 {
                    return Ok(0.0);
                }
                Ok(self.singular_values()?.first().copied().unwrap_or(0.0))
            }

            /// 2-norm condition number `σ₁/σₘᵢₙ` (`∞` when rank-deficient).
            pub fn cond(&self) -> Result<f64> {
                let s = self.singular_values()?;
                let (hi, lo) = (s[0], s[s.len() - 1]);
                Ok(if lo > 0.0 { hi / lo } else { f64::INFINITY })
            }

            /// Eigenvalues and eigenvectors of a general square matrix.
            pub fn eigen(&self) -> Result<Eigen> {
                self.require_square()?;
                self.require_factorisable()?;
                let f = self.to_faer();
                let e = f
                    .eigen()
                    .map_err(|_| LinalgError::NoConvergence("eigendecomposition"))?;
                let values: Vec<Complex64> = e.S().column_vector().iter().copied().collect();
                let vecs = CMatrix::from_faer(e.U());
                Ok(sort_eigen(values, vecs))
            }

            /// Eigenvalues of a general square matrix, sorted like [`eigen`](Self::eigen).
            pub fn eigenvalues(&self) -> Result<Vec<Complex64>> {
                self.require_square()?;
                self.require_factorisable()?;
                let f = self.to_faer();
                let mut v = f
                    .eigenvalues()
                    .map_err(|_| LinalgError::NoConvergence("eigenvalues"))?;
                v.sort_by(cmp_eig);
                Ok(v)
            }

            /// Eigendecomposition of a symmetric / Hermitian matrix (checked to relative
            /// tolerance 1e-8): ascending real eigenvalues, orthonormal eigenvectors.
            pub fn hermitian_eigen(&self) -> Result<HermitianEigen<$t>> {
                self.require_square()?;
                self.require_factorisable()?;
                if !self.is_hermitian(1e-8) {
                    return Err(LinalgError::InvalidArgument(
                        "matrix is not symmetric/Hermitian".into(),
                    ));
                }
                let f = self.to_faer();
                let e = f
                    .self_adjoint_eigen(Side::Lower)
                    .map_err(|_| LinalgError::NoConvergence("eigendecomposition"))?;
                Ok(HermitianEigen {
                    values: e.S().column_vector().iter().map(|x| x.re()).collect(),
                    vectors: Self::from_faer(e.U()),
                })
            }

            /// Eigenvalues of a symmetric / Hermitian matrix, ascending.
            pub fn hermitian_eigenvalues(&self) -> Result<Vec<f64>> {
                self.require_square()?;
                self.require_factorisable()?;
                if !self.is_hermitian(1e-8) {
                    return Err(LinalgError::InvalidArgument(
                        "matrix is not symmetric/Hermitian".into(),
                    ));
                }
                let f = self.to_faer();
                let v = f
                    .self_adjoint_eigenvalues(Side::Lower)
                    .map_err(|_| LinalgError::NoConvergence("eigenvalues"))?;
                Ok(v.into_iter().map(|x| x.re()).collect())
            }

            /// Hermitian (symmetric) and positive definite, decided by Cholesky.
            pub fn is_positive_definite(&self) -> bool {
                self.rows > 0
                    && self.is_finite()
                    && self.is_hermitian(DEFAULT_RTOL)
                    && self.to_faer().llt(Side::Lower).is_ok()
            }

            /// Polar decomposition `A = U·P` of a square matrix (via the SVD).
            pub fn polar(&self) -> Result<Polar<$t>> {
                self.require_square()?;
                let Svd { u, s, v } = self.svd()?;
                let vh = v.adjoint();
                let unitary = u.matmul(&vh)?;
                let vs = Self::from_fn(v.rows, v.cols, |i, j| {
                    v.at(i, j) * <$t as Scalar>::from_f64(s[j])
                });
                let positive = vs.matmul(&vh)?;
                Ok(Polar { unitary, positive })
            }

            /// Moore–Penrose pseudoinverse with singular values below `max(m, n)·σ₁·ε`
            /// treated as zero.
            pub fn pseudoinverse(&self) -> Result<Self> {
                let Svd { u, s, v } = self.svd()?;
                let tol = self.rows.max(self.cols) as f64 * s[0] * f64::EPSILON;
                let vs = Self::from_fn(v.rows, v.cols, |i, j| {
                    if s[j] > tol {
                        v.at(i, j) / <$t as Scalar>::from_f64(s[j])
                    } else {
                        <$t as Scalar>::ZERO
                    }
                });
                vs.matmul(&u.adjoint())
            }

            /// All structural properties, at relative tolerance `rtol`.
            pub fn properties(&self, rtol: f64) -> Properties {
                let square = self.is_square();
                let tol = self.tol_abs(rtol);
                let invertible = square
                    && self.rows > 0
                    && self.is_finite()
                    && self.rank(None).map(|r| r == self.rows).unwrap_or(false);
                let upper = self.is_triangular(true, tol);
                let lower = self.is_triangular(false, tol);
                Properties {
                    square,
                    symmetric: self.is_symmetric(rtol),
                    hermitian: self.is_hermitian(rtol),
                    skew_hermitian: self.is_skew_hermitian(rtol),
                    unitary: self.is_unitary(rtol),
                    normal: self.is_normal(rtol),
                    positive_definite: self.is_positive_definite(),
                    invertible,
                    diagonal: square && upper && lower,
                    upper_triangular: upper,
                    lower_triangular: lower,
                }
            }
        }
    };
}

impl_faer!(f64);
impl_faer!(Complex64);

fn cmp_eig(a: &Complex64, b: &Complex64) -> core::cmp::Ordering {
    b.re.total_cmp(&a.re).then(b.im.total_cmp(&a.im))
}

fn sort_eigen(values: Vec<Complex64>, vecs: CMatrix) -> Eigen {
    let n = values.len();
    let mut idx: Vec<usize> = (0..n).collect();
    idx.sort_by(|&i, &j| cmp_eig(&values[i], &values[j]));
    let vectors = CMatrix::from_fn(vecs.rows, n, |i, k| vecs.at(i, idx[k]));
    let mut vectors = vectors;
    for k in 0..n {
        let nrm = (0..vectors.rows)
            .map(|i| vectors.at(i, k).norm_sqr())
            .sum::<f64>()
            .sqrt();
        if nrm > 0.0 {
            for i in 0..vectors.rows {
                vectors.data[i * n + k] /= nrm;
            }
        }
    }
    Eigen {
        values: idx.iter().map(|&i| values[i]).collect(),
        vectors,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn m(rows: &[&[f64]]) -> Matrix {
        Matrix::from_rows(rows).unwrap()
    }

    fn max_diff<T: Scalar>(a: &DenseMatrix<T>, b: &DenseMatrix<T>) -> f64 {
        assert_eq!(a.shape(), b.shape());
        a.data()
            .iter()
            .zip(b.data())
            .map(|(&x, &y)| (x - y).modulus())
            .fold(0.0, f64::max)
    }

    #[test]
    fn det_of_1234_is_minus_2() {
        let a = m(&[&[1.0, 2.0], &[3.0, 4.0]]);
        assert!((a.det().unwrap() + 2.0).abs() < 1e-12);
        assert_eq!(a.trace().unwrap(), 5.0);
        assert_eq!(a.rank(None).unwrap(), 2);
    }

    #[test]
    fn rotation_eigenvalues_are_unit_circle() {
        let th = 0.7f64;
        let a = m(&[&[th.cos(), -th.sin()], &[th.sin(), th.cos()]]);
        let e = a.eigen().unwrap();
        let want = [
            Complex64::from_polar(1.0, th),
            Complex64::from_polar(1.0, -th),
        ];
        for (z, w) in e.values.iter().zip(want) {
            assert!((z - w).norm() < 1e-12, "{z} vs {w}");
        }
        // A v = λ v
        let ac = a.to_complex();
        for k in 0..2 {
            let v = e.vectors.col(k).unwrap();
            let av = ac.matvec(&v).unwrap();
            for i in 0..2 {
                assert!((av[i] - e.values[k] * v[i]).norm() < 1e-12);
            }
        }
        assert!(a.is_orthogonal(1e-12));
        assert!(a.is_normal(1e-12));
    }

    #[test]
    fn symmetric_eigenvectors_orthonormal() {
        let a = m(&[&[4.0, 1.0, 2.0], &[1.0, 3.0, 0.5], &[2.0, 0.5, 1.0]]);
        let e = a.hermitian_eigen().unwrap();
        assert!(e.values.windows(2).all(|w| w[0] <= w[1]));
        let vtv = e.vectors.transpose().matmul(&e.vectors).unwrap();
        assert!(max_diff(&vtv, &Matrix::identity(3)) < 1e-12);
        let recon = e
            .vectors
            .matmul(&Matrix::diagonal(&e.values))
            .unwrap()
            .matmul(&e.vectors.transpose())
            .unwrap();
        assert!(max_diff(&recon, &a) < 1e-12);
        assert!(a.properties(1e-10).symmetric);
    }

    #[test]
    fn lu_and_solve() {
        let a = m(&[&[0.0, 2.0, 1.0], &[1.0, 1.0, 0.0], &[3.0, 0.0, 1.0]]);
        let Lu { perm, l, u } = a.lu().unwrap();
        let lu = l.matmul(&u).unwrap();
        for i in 0..3 {
            for j in 0..3 {
                assert!((lu[(i, j)] - a[(perm[i], j)]).abs() < 1e-14);
            }
        }
        let x = a.solve_vec(&[3.0, 2.0, 4.0]).unwrap();
        let ax = a.matvec(&x).unwrap();
        for (p, q) in ax.iter().zip([3.0, 2.0, 4.0]) {
            assert!((p - q).abs() < 1e-12);
        }
        let inv = a.inverse().unwrap();
        assert!(max_diff(&inv.matmul(&a).unwrap(), &Matrix::identity(3)) < 1e-12);
        let sing = m(&[&[1.0, 2.0], &[2.0, 4.0]]);
        assert_eq!(sing.inverse(), Err(LinalgError::Singular));
        assert_eq!(sing.rank(None).unwrap(), 1);
        assert_eq!(sing.cond().unwrap(), f64::INFINITY);
    }

    #[test]
    fn qr_orthogonal_q() {
        let a = m(&[&[1.0, 2.0], &[3.0, 4.0], &[5.0, 7.0]]);
        let Qr { q, r } = a.qr().unwrap();
        assert_eq!(q.shape(), (3, 2));
        assert!(max_diff(&q.transpose().matmul(&q).unwrap(), &Matrix::identity(2)) < 1e-12);
        assert!(r[(1, 0)].abs() < 1e-14 && r[(0, 0)] >= 0.0 && r[(1, 1)] >= 0.0);
        assert!(max_diff(&q.matmul(&r).unwrap(), &a) < 1e-12);
    }

    #[test]
    fn complex_matrix_basics() {
        let i = Complex64::i();
        let one = Complex64::ONE;
        // Hermitian [[2, i], [-i, 2]] has eigenvalues 1, 3.
        let h = CMatrix::from_rows(&[[one * 2.0, i], [-i, one * 2.0]]).unwrap();
        let e = h.hermitian_eigen().unwrap();
        assert!((e.values[0] - 1.0).abs() < 1e-12 && (e.values[1] - 3.0).abs() < 1e-12);
        assert!(h.is_positive_definite());
        assert!((h.det().unwrap() - 3.0).norm() < 1e-12);
        let u = e.vectors;
        assert!(u.is_unitary(1e-12));
        let svd = h.svd().unwrap();
        let rec = svd
            .u
            .matmul(&CMatrix::diagonal(
                &svd.s.iter().map(|&s| one * s).collect::<Vec<_>>(),
            ))
            .unwrap();
        let rec = rec.matmul(&svd.v.adjoint()).unwrap();
        assert!(max_diff(&rec, &h) < 1e-12);
        let p = h.polar().unwrap();
        assert!(max_diff(&p.unitary.matmul(&p.positive).unwrap(), &h) < 1e-12);
    }

    #[test]
    fn polar_and_properties() {
        let a = m(&[&[1.0, 1.0], &[0.0, 1.0]]);
        let Polar { unitary, positive } = a.polar().unwrap();
        assert!(unitary.is_orthogonal(1e-12));
        assert!(positive.is_positive_definite());
        assert!(max_diff(&unitary.matmul(&positive).unwrap(), &a) < 1e-12);
        let p = a.properties(1e-10);
        assert!(
            p.upper_triangular && !p.lower_triangular && !p.normal && p.invertible && !p.symmetric
        );
    }

    #[test]
    fn bad_input_is_an_error() {
        assert!(Matrix::new(2, 2, vec![1.0]).is_err());
        assert!(m(&[&[1.0, 2.0]]).det().is_err());
        assert_eq!(m(&[&[f64::NAN]]).svd(), Err(LinalgError::NonFinite));
        assert!(Matrix::new(1, 2, vec![1.0, 2.0, 3.0]).is_err());
        assert!(Matrix::from_rows(&[vec![1.0, 2.0], vec![3.0]]).is_err());
    }

    proptest! {
        #[test]
        fn svd_reconstructs(rows in 1usize..7, cols in 1usize..7, seed in proptest::collection::vec(-10.0f64..10.0, 36)) {
            let a = Matrix::from_fn(rows, cols, |i, j| seed[i * 6 + j]);
            let Svd { u, s, v } = a.svd().unwrap();
            prop_assert!(s.windows(2).all(|w| w[0] >= w[1]));
            let us = Matrix::from_fn(u.rows(), u.cols(), |i, j| u[(i, j)] * s[j]);
            let rec = us.matmul(&v.transpose()).unwrap();
            prop_assert!(max_diff(&rec, &a) <= 1e-12 * a.norm_fro().max(1.0));
        }

        #[test]
        fn qr_reconstructs(n in 1usize..6, seed in proptest::collection::vec(-5.0f64..5.0, 25)) {
            let a = Matrix::from_fn(n, n, |i, j| seed[i * 5 + j]);
            let Qr { q, r } = a.qr().unwrap();
            prop_assert!(q.is_orthogonal(1e-12));
            prop_assert!(max_diff(&q.matmul(&r).unwrap(), &a) <= 1e-12 * a.norm_fro().max(1.0));
        }
    }
}
