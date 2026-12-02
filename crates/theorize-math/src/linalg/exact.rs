//! Small exact rational matrices: RREF, rank, nullspace, determinant, inverse, the
//! characteristic polynomial, eigenvalues (exact when rational) and the Jordan normal form.
//!
//! Entries are `malachite` [`Rational`]s; serde writes them as strings such as `"-3/4"`.
//!
//! **Eigenvalues.** The characteristic polynomial `p` is computed exactly (Faddeev–LeVerrier)
//! and split by Yun's square-free factorisation `p = ∏ aᵢ^i`. Each `aᵢ` has simple roots, so
//! its numeric roots (companion-matrix eigenvalues) are accurate; every real root is tested
//! against its continued-fraction convergents, and a candidate is accepted only if `aᵢ(r) = 0`
//! holds exactly. Rational eigenvalues are therefore never wrong, and multiplicities are exact.
//!
//! **Jordan form.** When every eigenvalue is rational (and `n ≤ 6`), Jordan chains are built
//! from exact nullspaces of `(A − λI)^k`, giving `P` and `J` with `P⁻¹AP = J` exactly. When
//! some eigenvalue is irrational or complex, [`RatMatrix::jordan`] returns
//! [`Jordan::Numeric`]: block sizes from numeric ranks of `(A − λI)^k` at the (accurate)
//! eigenvalues, flagged with the reason.

use core::fmt;
use core::str::FromStr;

use malachite::Rational;
use malachite::base::num::basic::traits::{One, Zero};
use malachite::base::num::conversion::traits::RoundingFrom;
use malachite::base::rounding_modes::RoundingMode;
use num_complex::Complex64;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use super::dense::{CMatrix, Matrix};
use super::{LinalgError, Result};

/// Largest size accepted by [`RatMatrix::jordan`].
pub const MAX_JORDAN_DIM: usize = 6;
/// Largest size accepted by the exact eigenvalue routines.
pub const MAX_EIGEN_DIM: usize = 12;

/// Serde helpers writing a [`Rational`] as a string.
pub mod rational_string {
    use super::*;
    pub fn serialize<S: Serializer>(r: &Rational, s: S) -> core::result::Result<S::Ok, S::Error> {
        s.serialize_str(&r.to_string())
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(
        d: D,
    ) -> core::result::Result<Rational, D::Error> {
        let s = String::deserialize(d)?;
        Rational::from_str(s.trim())
            .map_err(|_| serde::de::Error::custom(format!("not a rational: {s}")))
    }
}

/// Serde helpers writing an `Option<Rational>` as an optional string.
pub mod rational_string_opt {
    use super::*;
    pub fn serialize<S: Serializer>(
        r: &Option<Rational>,
        s: S,
    ) -> core::result::Result<S::Ok, S::Error> {
        r.as_ref().map(|r| r.to_string()).serialize(s)
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(
        d: D,
    ) -> core::result::Result<Option<Rational>, D::Error> {
        Option::<String>::deserialize(d)?
            .map(|s| {
                Rational::from_str(s.trim())
                    .map_err(|_| serde::de::Error::custom(format!("not a rational: {s}")))
            })
            .transpose()
    }
}

fn to_f64(r: &Rational) -> f64 {
    f64::rounding_from(r, RoundingMode::Nearest).0
}

fn is_zero(r: &Rational) -> bool {
    *r == Rational::ZERO
}

/// An exact matrix over ℚ, row-major.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RatMatrix {
    rows: usize,
    cols: usize,
    data: Vec<Rational>,
}

#[derive(Serialize, Deserialize)]
struct RatRepr {
    rows: usize,
    cols: usize,
    data: Vec<String>,
}

impl Serialize for RatMatrix {
    fn serialize<S: Serializer>(&self, s: S) -> core::result::Result<S::Ok, S::Error> {
        RatRepr {
            rows: self.rows,
            cols: self.cols,
            data: self.data.iter().map(|r| r.to_string()).collect(),
        }
        .serialize(s)
    }
}

impl<'de> Deserialize<'de> for RatMatrix {
    fn deserialize<D: Deserializer<'de>>(d: D) -> core::result::Result<Self, D::Error> {
        let r = RatRepr::deserialize(d)?;
        let data = r
            .data
            .iter()
            .map(|s| {
                Rational::from_str(s.trim())
                    .map_err(|_| serde::de::Error::custom(format!("not a rational: {s}")))
            })
            .collect::<core::result::Result<Vec<_>, _>>()?;
        RatMatrix::new(r.rows, r.cols, data).map_err(serde::de::Error::custom)
    }
}

impl fmt::Display for RatMatrix {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for i in 0..self.rows {
            let row: Vec<String> = (0..self.cols).map(|j| self.at(i, j).to_string()).collect();
            writeln!(f, "[{}]", row.join(", "))?;
        }
        Ok(())
    }
}

/// Reduced row echelon form.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rref {
    pub matrix: RatMatrix,
    /// Pivot column of each non-zero row.
    pub pivots: Vec<usize>,
}

impl Rref {
    pub fn rank(&self) -> usize {
        self.pivots.len()
    }
}

/// An eigenvalue with its algebraic multiplicity: exact when rational, always with a
/// numeric value.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EigenvalueInfo {
    pub approx: Complex64,
    #[serde(with = "rational_string_opt")]
    pub exact: Option<Rational>,
    pub multiplicity: usize,
}

/// One Jordan block `J_size(eigenvalue)`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct JordanBlock {
    #[serde(with = "rational_string")]
    pub eigenvalue: Rational,
    pub size: usize,
}

/// Exact Jordan form: `P⁻¹·A·P = J`, blocks ordered by eigenvalue (ascending), then size
/// (descending). `J` has ones on the superdiagonal inside each block.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExactJordan {
    pub blocks: Vec<JordanBlock>,
    pub j: RatMatrix,
    pub p: RatMatrix,
}

/// Why the exact Jordan form was not available.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum NotRational {
    /// Some eigenvalue is non-real.
    Complex,
    /// All eigenvalues are real, but some is irrational.
    Irrational,
}

/// A numerically determined Jordan block.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NumericJordanBlock {
    pub eigenvalue: Complex64,
    pub size: usize,
}

/// Numeric fallback: block structure from numeric ranks, flagged with the reason.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NumericJordan {
    pub reason: NotRational,
    pub blocks: Vec<NumericJordanBlock>,
    pub eigenvalues: Vec<EigenvalueInfo>,
}

/// Result of [`RatMatrix::jordan`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Jordan {
    Exact(ExactJordan),
    Numeric(NumericJordan),
}

impl Jordan {
    /// Whether the exact form was computed.
    pub fn is_exact(&self) -> bool {
        matches!(self, Jordan::Exact(_))
    }
    /// Block sizes in order.
    pub fn block_sizes(&self) -> Vec<usize> {
        match self {
            Jordan::Exact(j) => j.blocks.iter().map(|b| b.size).collect(),
            Jordan::Numeric(j) => j.blocks.iter().map(|b| b.size).collect(),
        }
    }
}

impl RatMatrix {
    /// A matrix from row-major data.
    pub fn new(rows: usize, cols: usize, data: Vec<Rational>) -> Result<Self> {
        if rows.checked_mul(cols) != Some(data.len()) {
            return Err(LinalgError::DimensionMismatch(format!(
                "{} entries for a {rows} × {cols} matrix",
                data.len()
            )));
        }
        Ok(Self { rows, cols, data })
    }

    pub fn zeros(rows: usize, cols: usize) -> Self {
        Self {
            rows,
            cols,
            data: vec![Rational::ZERO; rows * cols],
        }
    }

    pub fn identity(n: usize) -> Self {
        Self::from_fn(n, n, |i, j| {
            if i == j {
                Rational::ONE
            } else {
                Rational::ZERO
            }
        })
    }

    pub fn from_fn(rows: usize, cols: usize, mut f: impl FnMut(usize, usize) -> Rational) -> Self {
        let mut data = Vec::with_capacity(rows * cols);
        for i in 0..rows {
            for j in 0..cols {
                data.push(f(i, j));
            }
        }
        Self { rows, cols, data }
    }

    /// From rows of integers.
    pub fn from_i64_rows<R: AsRef<[i64]>>(rows: &[R]) -> Result<Self> {
        let cols = rows.first().map_or(0, |r| r.as_ref().len());
        if rows.iter().any(|r| r.as_ref().len() != cols) {
            return Err(LinalgError::DimensionMismatch("ragged rows".into()));
        }
        Ok(Self::from_fn(rows.len(), cols, |i, j| {
            Rational::from(rows[i].as_ref()[j])
        }))
    }

    /// From rows of rationals.
    pub fn from_rows(rows: Vec<Vec<Rational>>) -> Result<Self> {
        let cols = rows.first().map_or(0, Vec::len);
        if rows.iter().any(|r| r.len() != cols) {
            return Err(LinalgError::DimensionMismatch("ragged rows".into()));
        }
        let n = rows.len();
        Ok(Self {
            rows: n,
            cols,
            data: rows.into_iter().flatten().collect(),
        })
    }

    /// From a float matrix, taking for each entry the simplest rational that rounds to it
    /// (so `0.1` becomes `1/10`).
    pub fn from_matrix(m: &Matrix) -> Result<Self> {
        let data = m
            .data()
            .iter()
            .map(|&x| Rational::try_from_float_simplest(x).map_err(|_| LinalgError::NonFinite))
            .collect::<Result<Vec<_>>>()?;
        Self::new(m.rows(), m.cols(), data)
    }

    /// Nearest-float approximation.
    pub fn to_matrix(&self) -> Matrix {
        Matrix::from_fn(self.rows, self.cols, |i, j| to_f64(self.at(i, j)))
    }

    pub fn rows(&self) -> usize {
        self.rows
    }
    pub fn cols(&self) -> usize {
        self.cols
    }
    pub fn data(&self) -> &[Rational] {
        &self.data
    }
    pub fn get(&self, i: usize, j: usize) -> Option<&Rational> {
        (i < self.rows && j < self.cols).then(|| &self.data[i * self.cols + j])
    }
    fn at(&self, i: usize, j: usize) -> &Rational {
        &self.data[i * self.cols + j]
    }
    fn require_square(&self) -> Result<()> {
        if self.rows != self.cols {
            return Err(LinalgError::NotSquare {
                rows: self.rows,
                cols: self.cols,
            });
        }
        Ok(())
    }

    /// Column `j`.
    pub fn col(&self, j: usize) -> Option<Vec<Rational>> {
        (j < self.cols).then(|| (0..self.rows).map(|i| self.at(i, j).clone()).collect())
    }

    pub fn transpose(&self) -> Self {
        Self::from_fn(self.cols, self.rows, |i, j| self.at(j, i).clone())
    }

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
                if is_zero(a) {
                    continue;
                }
                for j in 0..b.cols {
                    let idx = i * b.cols + j;
                    out.data[idx] += a * b.at(k, j);
                }
            }
        }
        Ok(out)
    }

    pub fn matvec(&self, x: &[Rational]) -> Result<Vec<Rational>> {
        if x.len() != self.cols {
            return Err(LinalgError::DimensionMismatch("vector length".into()));
        }
        Ok((0..self.rows)
            .map(|i| {
                let mut s = Rational::ZERO;
                for (j, xj) in x.iter().enumerate() {
                    s += self.at(i, j) * xj;
                }
                s
            })
            .collect())
    }

    pub fn add(&self, b: &Self) -> Result<Self> {
        if (self.rows, self.cols) != (b.rows, b.cols) {
            return Err(LinalgError::DimensionMismatch("shapes differ".into()));
        }
        Ok(Self::from_fn(self.rows, self.cols, |i, j| {
            self.at(i, j) + b.at(i, j)
        }))
    }

    pub fn sub(&self, b: &Self) -> Result<Self> {
        if (self.rows, self.cols) != (b.rows, b.cols) {
            return Err(LinalgError::DimensionMismatch("shapes differ".into()));
        }
        Ok(Self::from_fn(self.rows, self.cols, |i, j| {
            self.at(i, j) - b.at(i, j)
        }))
    }

    pub fn scale(&self, c: &Rational) -> Self {
        Self::from_fn(self.rows, self.cols, |i, j| self.at(i, j) * c)
    }

    /// `A − c·I`.
    pub fn shift(&self, c: &Rational) -> Result<Self> {
        self.require_square()?;
        Ok(Self::from_fn(self.rows, self.cols, |i, j| {
            if i == j {
                self.at(i, j) - c
            } else {
                self.at(i, j).clone()
            }
        }))
    }

    /// `Aᵏ` (square).
    pub fn pow(&self, k: u32) -> Result<Self> {
        self.require_square()?;
        let mut out = Self::identity(self.rows);
        for _ in 0..k {
            out = out.matmul(self)?;
        }
        Ok(out)
    }

    pub fn trace(&self) -> Result<Rational> {
        self.require_square()?;
        let mut s = Rational::ZERO;
        for i in 0..self.rows {
            s += self.at(i, i);
        }
        Ok(s)
    }

    /// Reduced row echelon form by Gauss–Jordan elimination.
    pub fn rref(&self) -> Rref {
        let mut m = self.clone();
        let mut pivots = Vec::new();
        let mut r = 0;
        for c in 0..m.cols {
            if r == m.rows {
                break;
            }
            let Some(p) = (r..m.rows).find(|&i| !is_zero(m.at(i, c))) else {
                continue;
            };
            m.swap_rows(r, p);
            let inv = Rational::ONE / m.at(r, c);
            for j in c..m.cols {
                let idx = r * m.cols + j;
                m.data[idx] *= &inv;
            }
            for i in 0..m.rows {
                if i == r || is_zero(m.at(i, c)) {
                    continue;
                }
                let f = m.at(i, c).clone();
                for j in c..m.cols {
                    let v = &f * m.at(r, j);
                    m.data[i * m.cols + j] -= v;
                }
            }
            pivots.push(c);
            r += 1;
        }
        Rref { matrix: m, pivots }
    }

    fn swap_rows(&mut self, a: usize, b: usize) {
        if a != b {
            for j in 0..self.cols {
                self.data.swap(a * self.cols + j, b * self.cols + j);
            }
        }
    }

    /// Exact rank.
    pub fn rank(&self) -> usize {
        self.rref().rank()
    }

    /// A basis of the nullspace `{x : A·x = 0}`, one vector per free column.
    pub fn nullspace(&self) -> Vec<Vec<Rational>> {
        let Rref { matrix: m, pivots } = self.rref();
        let free: Vec<usize> = (0..self.cols).filter(|c| !pivots.contains(c)).collect();
        free.iter()
            .map(|&f| {
                let mut v = vec![Rational::ZERO; self.cols];
                v[f] = Rational::ONE;
                for (r, &p) in pivots.iter().enumerate() {
                    v[p] = -m.at(r, f).clone();
                }
                v
            })
            .collect()
    }

    /// Exact determinant by elimination.
    pub fn det(&self) -> Result<Rational> {
        self.require_square()?;
        let mut m = self.clone();
        let n = m.rows;
        let mut det = Rational::ONE;
        for c in 0..n {
            let Some(p) = (c..n).find(|&i| !is_zero(m.at(i, c))) else {
                return Ok(Rational::ZERO);
            };
            if p != c {
                m.swap_rows(p, c);
                det = -det;
            }
            let piv = m.at(c, c).clone();
            det *= &piv;
            for i in c + 1..n {
                if is_zero(m.at(i, c)) {
                    continue;
                }
                let f = m.at(i, c) / &piv;
                for j in c..n {
                    let v = &f * m.at(c, j);
                    m.data[i * n + j] -= v;
                }
            }
        }
        Ok(det)
    }

    /// Exact inverse.
    pub fn inverse(&self) -> Result<Self> {
        self.require_square()?;
        let n = self.rows;
        let aug = Self::from_fn(n, 2 * n, |i, j| {
            if j < n {
                self.at(i, j).clone()
            } else if j - n == i {
                Rational::ONE
            } else {
                Rational::ZERO
            }
        });
        let r = aug.rref();
        if r.pivots.len() < n || r.pivots[n - 1] >= n {
            return Err(LinalgError::Singular);
        }
        Ok(Self::from_fn(n, n, |i, j| r.matrix.at(i, n + j).clone()))
    }

    /// Characteristic polynomial `det(λI − A)`, coefficients in ascending powers
    /// (`c[k]` multiplies `λᵏ`; monic, so `c[n] = 1`). Faddeev–LeVerrier, exact.
    pub fn char_poly(&self) -> Result<Vec<Rational>> {
        self.require_square()?;
        let n = self.rows;
        let mut c = vec![Rational::ZERO; n + 1];
        c[n] = Rational::ONE;
        let mut mk = Self::zeros(n, n);
        for k in 1..=n {
            // M_k = A·M_{k−1} + c_{n−k+1}·I
            mk = self.matmul(&mk)?;
            for i in 0..n {
                mk.data[i * n + i] += &c[n - k + 1];
            }
            let tr = self.matmul(&mk)?.trace()?;
            c[n - k] = -tr / Rational::from(k as u64);
        }
        Ok(c)
    }

    /// All eigenvalues with algebraic multiplicities, exact where rational. Ordered: exact
    /// rationals ascending first, then the rest by real part and imaginary part.
    pub fn eigenvalues(&self) -> Result<Vec<EigenvalueInfo>> {
        self.require_square()?;
        if self.rows > MAX_EIGEN_DIM {
            return Err(LinalgError::TooLarge(format!(
                "exact eigenvalues need n ≤ {MAX_EIGEN_DIM}"
            )));
        }
        let p = self.char_poly()?;
        let mut out = Vec::new();
        for (mult, f) in poly::squarefree(&p).into_iter().enumerate() {
            let mult = mult + 1;
            if poly::degree(&f) == 0 {
                continue;
            }
            for z in poly::numeric_roots(&f)? {
                let exact = poly::rational_root_near(&f, z);
                out.push(EigenvalueInfo {
                    approx: exact.as_ref().map_or(z, |r| Complex64::new(to_f64(r), 0.0)),
                    exact,
                    multiplicity: mult,
                });
            }
        }
        out.sort_by(|a, b| match (&a.exact, &b.exact) {
            (Some(x), Some(y)) => x.cmp(y),
            (Some(_), None) => core::cmp::Ordering::Less,
            (None, Some(_)) => core::cmp::Ordering::Greater,
            (None, None) => a
                .approx
                .re
                .total_cmp(&b.approx.re)
                .then(a.approx.im.total_cmp(&b.approx.im)),
        });
        Ok(out)
    }

    /// The rational eigenvalues with their algebraic multiplicities, ascending.
    pub fn rational_eigenvalues(&self) -> Result<Vec<(Rational, usize)>> {
        Ok(self
            .eigenvalues()?
            .into_iter()
            .filter_map(|e| e.exact.map(|r| (r, e.multiplicity)))
            .collect())
    }

    /// Jordan normal form (square, `n ≤ 6`). Exact with transformation `P` when all
    /// eigenvalues are rational; otherwise a flagged numeric block structure.
    pub fn jordan(&self) -> Result<Jordan> {
        self.require_square()?;
        let n = self.rows;
        if n > MAX_JORDAN_DIM {
            return Err(LinalgError::TooLarge(format!(
                "Jordan form needs n ≤ {MAX_JORDAN_DIM}"
            )));
        }
        let eigs = self.eigenvalues()?;
        if eigs.iter().all(|e| e.exact.is_some()) {
            return self.exact_jordan(&eigs).map(Jordan::Exact);
        }
        let reason = if eigs.iter().any(|e| e.approx.im.abs() > 0.0) {
            NotRational::Complex
        } else {
            NotRational::Irrational
        };
        let a = self.to_matrix().to_complex();
        let mut blocks = Vec::new();
        for e in &eigs {
            for size in numeric_block_sizes(&a, e.approx, e.multiplicity)? {
                blocks.push(NumericJordanBlock {
                    eigenvalue: e.approx,
                    size,
                });
            }
        }
        Ok(Jordan::Numeric(NumericJordan {
            reason,
            blocks,
            eigenvalues: eigs,
        }))
    }

    fn exact_jordan(&self, eigs: &[EigenvalueInfo]) -> Result<ExactJordan> {
        let n = self.rows;
        let mut blocks = Vec::new();
        let mut columns: Vec<Vec<Rational>> = Vec::with_capacity(n);
        for e in eigs {
            let lambda = e.exact.clone().ok_or(LinalgError::InvalidArgument(
                "non-rational eigenvalue".into(),
            ))?;
            let m = e.multiplicity;
            let nmat = self.shift(&lambda)?;
            // kernels of N^k, k = 0..=p
            let mut kernels: Vec<Vec<Vec<Rational>>> = vec![Vec::new()];
            let mut pw = Self::identity(n);
            while kernels.last().map_or(0, Vec::len) < m {
                pw = pw.matmul(&nmat)?;
                let k = pw.nullspace();
                if k.len() <= kernels.last().map_or(0, Vec::len) && kernels.len() > n {
                    return Err(LinalgError::NoConvergence("Jordan chain construction"));
                }
                kernels.push(k);
            }
            let p = kernels.len() - 1;
            let mut chains: Vec<Vec<Vec<Rational>>> = Vec::new();
            let mut carried: Vec<Vec<Rational>> = Vec::new();
            for k in (1..=p).rev() {
                let mut base: Vec<Vec<Rational>> = kernels[k - 1].clone();
                base.extend(carried.iter().cloned());
                let mut rank = vectors_rank(&base);
                let target = kernels[k].len();
                let mut tops = Vec::new();
                for v in &kernels[k] {
                    if rank == target {
                        break;
                    }
                    base.push(v.clone());
                    let r = vectors_rank(&base);
                    if r > rank {
                        rank = r;
                        tops.push(v.clone());
                    } else {
                        base.pop();
                    }
                }
                for v in &tops {
                    let mut chain = vec![v.clone()];
                    for _ in 1..k {
                        let next = nmat.matvec(chain.last().map(Vec::as_slice).unwrap_or(&[]))?;
                        chain.push(next);
                    }
                    chain.reverse(); // eigenvector first
                    chains.push(chain);
                }
                let mut next = Vec::with_capacity(carried.len() + tops.len());
                for w in carried.iter().chain(&tops) {
                    next.push(nmat.matvec(w)?);
                }
                carried = next;
            }
            chains.sort_by_key(|c| core::cmp::Reverse(c.len()));
            for c in chains {
                blocks.push(JordanBlock {
                    eigenvalue: lambda.clone(),
                    size: c.len(),
                });
                columns.extend(c);
            }
        }
        if columns.len() != n {
            return Err(LinalgError::NoConvergence("Jordan chain construction"));
        }
        let p = Self::from_fn(n, n, |i, j| columns[j][i].clone());
        let mut j = Self::zeros(n, n);
        let mut off = 0;
        for b in &blocks {
            for t in 0..b.size {
                j.data[(off + t) * n + off + t] = b.eigenvalue.clone();
                if t + 1 < b.size {
                    j.data[(off + t) * n + off + t + 1] = Rational::ONE;
                }
            }
            off += b.size;
        }
        // Certify: P invertible and A·P = P·J.
        if p.rank() != n || self.matmul(&p)? != p.matmul(&j)? {
            return Err(LinalgError::NoConvergence("Jordan form certification"));
        }
        Ok(ExactJordan { blocks, j, p })
    }
}

fn vectors_rank(vs: &[Vec<Rational>]) -> usize {
    if vs.is_empty() {
        return 0;
    }
    RatMatrix::from_rows(vs.to_vec()).map_or(0, |m| m.rank())
}

/// Block sizes (descending) for eigenvalue `lambda` of multiplicity `m`, from numeric ranks
/// of `(A − λI)^k`.
fn numeric_block_sizes(a: &CMatrix, lambda: Complex64, m: usize) -> Result<Vec<usize>> {
    let n = a.rows();
    let b = CMatrix::from_fn(n, n, |i, j| {
        if i == j {
            a[(i, j)] - lambda
        } else {
            a[(i, j)]
        }
    });
    let mut ranks = vec![n];
    let mut pw = CMatrix::identity(n);
    for _ in 0..m {
        pw = pw.matmul(&b)?;
        let tol = 1e-8 * pw.norm_2()?.max(1.0);
        let r = pw.rank(Some(tol))?;
        ranks.push(r);
        if n - r >= m {
            break;
        }
    }
    // at_least[k] = number of blocks of size ≥ k
    let at_least: Vec<usize> = (1..ranks.len())
        .map(|k| ranks[k - 1].saturating_sub(ranks[k]))
        .collect();
    let mut sizes = Vec::new();
    for k in 1..=at_least.len() {
        let here = at_least[k - 1].saturating_sub(at_least.get(k).copied().unwrap_or(0));
        sizes.extend(core::iter::repeat_n(k, here));
    }
    sizes.sort_unstable_by(|x, y| y.cmp(x));
    if sizes.iter().sum::<usize>() != m {
        // Rank decisions were inconsistent (numerically ill-conditioned eigenvalue): report
        // a single block of the full multiplicity rather than a wrong partition.
        return Ok(vec![m]);
    }
    Ok(sizes)
}

/// Dense polynomials over ℚ with ascending coefficients.
pub mod poly {
    use super::*;

    /// Drop trailing zeros.
    pub fn trim(mut p: Vec<Rational>) -> Vec<Rational> {
        while p.len() > 1 && p.last().is_some_and(is_zero) {
            p.pop();
        }
        if p.is_empty() {
            p.push(Rational::ZERO);
        }
        p
    }

    /// Degree (0 for constants, including zero).
    pub fn degree(p: &[Rational]) -> usize {
        p.iter().rposition(|c| !is_zero(c)).unwrap_or(0)
    }

    fn is_zero_poly(p: &[Rational]) -> bool {
        p.iter().all(is_zero)
    }

    /// Value at `x`.
    pub fn eval(p: &[Rational], x: &Rational) -> Rational {
        let mut s = Rational::ZERO;
        for c in p.iter().rev() {
            s = s * x + c;
        }
        s
    }

    pub fn derivative(p: &[Rational]) -> Vec<Rational> {
        trim(
            p.iter()
                .enumerate()
                .skip(1)
                .map(|(k, c)| c * Rational::from(k as u64))
                .collect(),
        )
    }

    /// Divide by the leading coefficient.
    pub fn monic(p: &[Rational]) -> Vec<Rational> {
        let p = trim(p.to_vec());
        let lead = p[p.len() - 1].clone();
        if is_zero(&lead) {
            return p;
        }
        p.into_iter().map(|c| c / &lead).collect()
    }

    /// Quotient and remainder (`b` non-zero).
    pub fn divrem(a: &[Rational], b: &[Rational]) -> (Vec<Rational>, Vec<Rational>) {
        let b = trim(b.to_vec());
        let mut r = trim(a.to_vec());
        let db = degree(&b);
        let lead = b[db].clone();
        if degree(&r) < db || is_zero_poly(&r) {
            return (vec![Rational::ZERO], r);
        }
        let mut q = vec![Rational::ZERO; degree(&r) - db + 1];
        while !is_zero_poly(&r) && degree(&r) >= db {
            let dr = degree(&r);
            let c = &r[dr] / &lead;
            for (k, bk) in b.iter().enumerate() {
                let v = &c * bk;
                r[dr - db + k] -= v;
            }
            q[dr - db] = c;
            r = trim(r);
        }
        (trim(q), r)
    }

    /// Monic greatest common divisor.
    pub fn gcd(a: &[Rational], b: &[Rational]) -> Vec<Rational> {
        let (mut a, mut b) = (trim(a.to_vec()), trim(b.to_vec()));
        while !is_zero_poly(&b) {
            let (_, r) = divrem(&a, &b);
            a = b;
            b = r;
        }
        monic(&a)
    }

    /// Yun's square-free factorisation of a monic `p`: returns `[a₁, a₂, …]`, monic,
    /// pairwise coprime and square-free, with `p = ∏ aᵢ^i`.
    pub fn squarefree(p: &[Rational]) -> Vec<Vec<Rational>> {
        let p = monic(p);
        if degree(&p) == 0 {
            return Vec::new();
        }
        let dp = derivative(&p);
        let a0 = gcd(&p, &dp);
        let mut b = divrem(&p, &a0).0;
        let c = divrem(&dp, &a0).0;
        let mut d = trim(sub(&c, &derivative(&b)));
        let mut out = Vec::new();
        while degree(&b) > 0 {
            let a = gcd(&b, &d);
            let b_next = divrem(&b, &a).0;
            let c_next = divrem(&d, &a).0;
            d = trim(sub(&c_next, &derivative(&b_next)));
            out.push(a);
            b = b_next;
        }
        out
    }

    fn sub(a: &[Rational], b: &[Rational]) -> Vec<Rational> {
        let n = a.len().max(b.len());
        (0..n)
            .map(|k| {
                let x = a.get(k).cloned().unwrap_or(Rational::ZERO);
                let y = b.get(k).cloned().unwrap_or(Rational::ZERO);
                x - y
            })
            .collect()
    }

    /// Numeric roots (companion-matrix eigenvalues); exact for degree 1.
    pub fn numeric_roots(p: &[Rational]) -> Result<Vec<Complex64>> {
        let p = monic(p);
        let d = degree(&p);
        if d == 0 {
            return Ok(Vec::new());
        }
        if d == 1 {
            return Ok(vec![Complex64::new(-to_f64(&p[0]), 0.0)]);
        }
        let comp = Matrix::from_fn(d, d, |i, j| {
            if i == 0 {
                -to_f64(&p[d - 1 - j])
            } else if i == j + 1 {
                1.0
            } else {
                0.0
            }
        });
        let mut roots = comp.eigenvalues()?;
        // Conjugate pairs come out with tiny asymmetry; tidy real roots.
        for z in &mut roots {
            if z.im.abs() <= 1e-12 * z.norm().max(1.0) {
                z.im = 0.0;
            }
        }
        Ok(roots)
    }

    /// A rational `r` with `p(r) = 0` exactly, found among the continued-fraction
    /// convergents of `Re z` when `z` is (numerically) real.
    pub fn rational_root_near(p: &[Rational], z: Complex64) -> Option<Rational> {
        if z.im.abs() > 1e-6 * z.norm().max(1.0) || !z.re.is_finite() {
            return None;
        }
        if degree(p) == 1 {
            let p = monic(p);
            return Some(-p[0].clone());
        }
        convergents(z.re, 40)
            .into_iter()
            .find(|r| is_zero(&eval(p, r)))
    }

    /// Continued-fraction convergents of `x` (at most `max` terms, denominators ≤ 10¹²).
    pub fn convergents(x: f64, max: usize) -> Vec<Rational> {
        let mut out = Vec::new();
        let (mut h0, mut h1): (i128, i128) = (1, x.floor() as i128);
        let (mut k0, mut k1): (i128, i128) = (0, 1);
        let mut frac = x - x.floor();
        if h1.unsigned_abs() > 1 << 62 {
            return out;
        }
        out.push(Rational::from(h1 as i64));
        for _ in 0..max {
            if frac.abs() < 1e-15 {
                break;
            }
            let y = 1.0 / frac;
            let a = y.floor();
            frac = y - a;
            let a = a as i128;
            let h2 = a.checked_mul(h1).and_then(|v| v.checked_add(h0));
            let k2 = a.checked_mul(k1).and_then(|v| v.checked_add(k0));
            let (Some(h2), Some(k2)) = (h2, k2) else {
                break;
            };
            if k2 > 1_000_000_000_000 || h2.unsigned_abs() > 1 << 62 {
                break;
            }
            out.push(Rational::from_signeds(h2 as i64, k2 as i64));
            (h0, h1, k0, k1) = (h1, h2, k1, k2);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn q(n: i64, d: i64) -> Rational {
        Rational::from_signeds(n, d)
    }

    fn assert_jordan(a: &RatMatrix, want_sizes: &[usize]) -> ExactJordan {
        let Jordan::Exact(j) = a.jordan().unwrap() else {
            panic!("expected exact Jordan form")
        };
        assert_eq!(
            j.blocks.iter().map(|b| b.size).collect::<Vec<_>>(),
            want_sizes
        );
        // P⁻¹AP = J exactly
        let pinv = j.p.inverse().unwrap();
        assert_eq!(pinv.matmul(a).unwrap().matmul(&j.p).unwrap(), j.j);
        j
    }

    #[test]
    fn rref_rank_nullspace() {
        let a = RatMatrix::from_i64_rows(&[[1, 2, 3], [2, 4, 6], [1, 0, 1]]).unwrap();
        assert_eq!(a.rank(), 2);
        let ns = a.nullspace();
        assert_eq!(ns.len(), 1);
        assert!(a.matvec(&ns[0]).unwrap().iter().all(is_zero));
        assert_eq!(a.det().unwrap(), Rational::ZERO);
        assert_eq!(a.inverse(), Err(LinalgError::Singular));
        let b = RatMatrix::from_i64_rows(&[[2, 1], [7, 4]]).unwrap();
        assert_eq!(b.det().unwrap(), Rational::ONE);
        assert_eq!(
            b.inverse().unwrap(),
            RatMatrix::from_i64_rows(&[[4, -1], [-7, 2]]).unwrap()
        );
    }

    #[test]
    fn char_poly_exact() {
        let a = RatMatrix::from_i64_rows(&[[1, 2], [3, 4]]).unwrap();
        // λ² − 5λ − 2
        assert_eq!(
            a.char_poly().unwrap(),
            vec![Rational::from(-2), Rational::from(-5), Rational::ONE]
        );
        let h = RatMatrix::new(2, 2, vec![q(1, 2), q(1, 3), q(1, 3), q(1, 4)]).unwrap();
        let c = h.char_poly().unwrap();
        assert_eq!(c[0], h.det().unwrap());
        assert_eq!(c[1], -h.trace().unwrap());
    }

    #[test]
    fn rational_and_irrational_eigenvalues() {
        let a = RatMatrix::from_i64_rows(&[[2, 0, 0], [0, 3, 4], [0, 4, -3]]).unwrap();
        // eigenvalues 2, 5, −5
        let ev = a.rational_eigenvalues().unwrap();
        assert_eq!(
            ev,
            vec![
                (Rational::from(-5), 1),
                (Rational::from(2), 1),
                (Rational::from(5), 1)
            ]
        );
        let b = RatMatrix::from_i64_rows(&[[1, 1], [1, 0]]).unwrap(); // golden ratio
        assert!(b.rational_eigenvalues().unwrap().is_empty());
        let Jordan::Numeric(nj) = b.jordan().unwrap() else {
            panic!()
        };
        assert_eq!(nj.reason, NotRational::Irrational);
        assert_eq!(nj.blocks.len(), 2);
        let r = RatMatrix::from_i64_rows(&[[0, -1], [1, 0]]).unwrap();
        let Jordan::Numeric(nj) = r.jordan().unwrap() else {
            panic!()
        };
        assert_eq!(nj.reason, NotRational::Complex);
        // non-integer rational eigenvalues
        let h = RatMatrix::new(2, 2, vec![q(1, 2), Rational::ZERO, q(7, 3), q(-2, 5)]).unwrap();
        assert_eq!(
            h.rational_eigenvalues().unwrap(),
            vec![(q(-2, 5), 1), (q(1, 2), 1)]
        );
    }

    #[test]
    fn jordan_2x2_block() {
        let a = RatMatrix::from_i64_rows(&[[2, 1], [0, 2]]).unwrap();
        let j = assert_jordan(&a, &[2]);
        assert_eq!(j.blocks[0].eigenvalue, Rational::from(2));
        // a non-trivially conjugated defective matrix
        let b = RatMatrix::from_i64_rows(&[[3, 1], [-1, 1]]).unwrap(); // (λ−2)², not diagonal
        assert_jordan(&b, &[2]);
    }

    #[test]
    fn jordan_nilpotent_211() {
        let n = RatMatrix::from_i64_rows(&[[0, 1, 0, 0], [0, 0, 0, 0], [0, 0, 0, 0], [0, 0, 0, 0]])
            .unwrap();
        let s = RatMatrix::from_i64_rows(&[[1, 2, 0, 1], [0, 1, 3, 0], [1, 0, 1, 2], [0, 1, 1, 1]])
            .unwrap();
        let a = s.matmul(&n).unwrap().matmul(&s.inverse().unwrap()).unwrap();
        let j = assert_jordan(&a, &[2, 1, 1]);
        assert!(j.blocks.iter().all(|b| b.eigenvalue == Rational::ZERO));
    }

    #[test]
    fn jordan_mixed_6x6() {
        // J = J₃(1) ⊕ J₁(1) ⊕ J₂(−1/2), conjugated by a unimodular matrix.
        let mut jm = RatMatrix::zeros(6, 6);
        let diag = [q(1, 1), q(1, 1), q(1, 1), q(1, 1), q(-1, 2), q(-1, 2)];
        for (i, d) in diag.iter().enumerate() {
            jm.data[i * 6 + i] = d.clone();
        }
        for (i, jx) in [(0, 1), (1, 2), (4, 5)] {
            jm.data[i * 6 + jx] = Rational::ONE;
        }
        let upper = RatMatrix::from_fn(6, 6, |i, j| {
            if i == j {
                Rational::ONE
            } else if j > i {
                Rational::from((i as i64 + 2 * j as i64) % 3 - 1)
            } else {
                Rational::ZERO
            }
        });
        let lower = upper.transpose();
        let s = upper.matmul(&lower).unwrap();
        let a = s
            .matmul(&jm)
            .unwrap()
            .matmul(&s.inverse().unwrap())
            .unwrap();
        let j = assert_jordan(&a, &[2, 3, 1]);
        assert_eq!(j.blocks[0].eigenvalue, q(-1, 2));
    }

    #[test]
    fn jordan_too_large_is_error() {
        assert!(matches!(
            RatMatrix::identity(7).jordan(),
            Err(LinalgError::TooLarge(_))
        ));
        assert!(RatMatrix::zeros(2, 3).jordan().is_err());
    }

    #[test]
    fn numeric_jordan_of_complex_defective() {
        // companion of (λ² + 1)²: two 2-blocks at ±i
        let a =
            RatMatrix::from_i64_rows(&[[0, 0, 0, -1], [1, 0, 0, 0], [0, 1, 0, -2], [0, 0, 1, 0]])
                .unwrap();
        let Jordan::Numeric(nj) = a.jordan().unwrap() else {
            panic!()
        };
        assert_eq!(nj.reason, NotRational::Complex);
        assert_eq!(
            nj.blocks.iter().map(|b| b.size).collect::<Vec<_>>(),
            vec![2, 2]
        );
    }

    #[test]
    fn from_float_and_squarefree() {
        let m = Matrix::from_rows(&[[0.1, 0.5], [0.25, 2.0]]).unwrap();
        let r = RatMatrix::from_matrix(&m).unwrap();
        assert_eq!(r.get(0, 0), Some(&q(1, 10)));
        // (x − 1)²(x + 2) = x³ − 3x + 2
        let p = vec![
            Rational::from(2),
            Rational::from(-3),
            Rational::ZERO,
            Rational::ONE,
        ];
        let f = poly::squarefree(&p);
        assert_eq!(f.len(), 2);
        assert_eq!(f[0], vec![Rational::from(2), Rational::ONE]);
        assert_eq!(f[1], vec![Rational::from(-1), Rational::ONE]);
    }
}
