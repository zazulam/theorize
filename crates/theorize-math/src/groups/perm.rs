//! Permutations of `{0, 1, 2, …}` with 1-based cycle notation for input and output.

use std::fmt;
use std::ops::Mul;

use malachite::Natural;
use serde::Serialize;

use super::GroupError;

/// Largest point accepted when parsing cycle notation (1-based).
pub const MAX_PARSE_POINT: usize = 1 << 16;

/// A permutation of the natural numbers moving finitely many points.
///
/// Stored as the image list of `0..degree`, trimmed so that the last stored point is moved;
/// points at or beyond [`Perm::degree`] are fixed. Equality and hashing are therefore
/// independent of how the permutation was written (`(1 2)` on 2 or on 5 points is the same).
///
/// Products compose right to left, as in v1: `(a * b).apply(x) == a.apply(b.apply(x))`.
#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
pub struct Perm {
    images: Vec<u32>,
}

impl Perm {
    /// The identity permutation.
    pub fn identity() -> Self {
        Perm { images: Vec::new() }
    }

    fn trimmed(mut images: Vec<u32>) -> Self {
        while let Some(&last) = images.last() {
            if last as usize == images.len() - 1 {
                images.pop();
            } else {
                break;
            }
        }
        Perm { images }
    }

    /// From the images of `0..n` (0-based); fails unless they are a bijection of `0..n`.
    pub fn from_images(images: &[usize]) -> Result<Self, GroupError> {
        let n = images.len();
        if n > u32::MAX as usize {
            return Err(GroupError::InvalidArgument("too many points".into()));
        }
        let mut seen = vec![false; n];
        for &x in images {
            if x >= n || seen[x] {
                return Err(GroupError::InvalidArgument(format!(
                    "the images {images:?} are not a permutation of 0..{n}"
                )));
            }
            seen[x] = true;
        }
        Ok(Self::trimmed(images.iter().map(|&x| x as u32).collect()))
    }

    /// Internal: from a full image vector already known to be a bijection.
    pub(crate) fn from_raw(images: Vec<u32>) -> Self {
        Self::trimmed(images)
    }

    /// The cycle `(p₀ p₁ … p_k)` on 0-based points: `p₀ ↦ p₁ ↦ … ↦ p_k ↦ p₀`.
    pub fn cycle(points: &[usize]) -> Result<Self, GroupError> {
        let deg = points.iter().map(|&p| p + 1).max().unwrap_or(0);
        if deg > MAX_PARSE_POINT {
            return Err(GroupError::InvalidArgument(format!(
                "use points below {MAX_PARSE_POINT}"
            )));
        }
        let mut images: Vec<u32> = (0..deg as u32).collect();
        let mut seen = vec![false; deg];
        for (k, &p) in points.iter().enumerate() {
            if seen[p] {
                return Err(GroupError::InvalidArgument(format!(
                    "the cycle repeats the point {}",
                    p + 1
                )));
            }
            seen[p] = true;
            images[p] = points[(k + 1) % points.len()] as u32;
        }
        Ok(Self::trimmed(images))
    }

    /// One more than the largest moved point (0 for the identity).
    pub fn degree(&self) -> usize {
        self.images.len()
    }

    /// The image of the 0-based point `x`.
    #[inline]
    pub fn apply(&self, x: usize) -> usize {
        self.images.get(x).map_or(x, |&y| y as usize)
    }

    /// The images of `0..n` (0-based), for `n ≥` [`Perm::degree`] (smaller `n` is raised).
    pub fn images(&self, n: usize) -> Vec<usize> {
        (0..n.max(self.degree())).map(|x| self.apply(x)).collect()
    }

    /// Image vector padded to `n ≥ degree()` points, as `u32`.
    pub(crate) fn padded(&self, n: usize) -> Vec<u32> {
        (0..n.max(self.degree()))
            .map(|x| self.apply(x) as u32)
            .collect()
    }

    /// Whether this is the identity.
    pub fn is_identity(&self) -> bool {
        self.images.is_empty()
    }

    /// The inverse permutation.
    pub fn inverse(&self) -> Self {
        let mut inv = vec![0u32; self.images.len()];
        for (i, &y) in self.images.iter().enumerate() {
            inv[y as usize] = i as u32;
        }
        Perm { images: inv }
    }

    /// `self^k` for any integer `k` (negative powers use the inverse).
    pub fn pow(&self, k: i64) -> Self {
        let base = if k < 0 { self.inverse() } else { self.clone() };
        let mut e = k.unsigned_abs();
        let mut acc = Perm::identity();
        let mut b = base;
        while e > 0 {
            if e & 1 == 1 {
                acc = &acc * &b;
            }
            b = &b * &b;
            e >>= 1;
        }
        acc
    }

    /// Non-trivial cycles, 0-based, each starting at its smallest point, in order of that point.
    pub fn cycles(&self) -> Vec<Vec<usize>> {
        let n = self.degree();
        let mut seen = vec![false; n];
        let mut out = Vec::new();
        for i in 0..n {
            if seen[i] || self.apply(i) == i {
                continue;
            }
            let mut c = Vec::new();
            let mut j = i;
            while !seen[j] {
                seen[j] = true;
                c.push(j);
                j = self.apply(j);
            }
            out.push(c);
        }
        out
    }

    /// Lengths of the non-trivial cycles, in decreasing order.
    pub fn cycle_type(&self) -> Vec<usize> {
        let mut t: Vec<usize> = self.cycles().iter().map(Vec::len).collect();
        t.sort_unstable_by(|a, b| b.cmp(a));
        t
    }

    /// Whether the permutation is even (a product of an even number of transpositions).
    pub fn is_even(&self) -> bool {
        self.cycles().iter().map(|c| c.len() - 1).sum::<usize>() % 2 == 0
    }

    /// The order: the lcm of the cycle lengths (exact, as it can exceed `u128` for huge degrees).
    pub fn order(&self) -> Natural {
        use malachite::base::num::arithmetic::traits::Lcm;
        self.cycles().iter().fold(Natural::from(1u32), |acc, c| {
            acc.lcm(Natural::from(c.len()))
        })
    }

    /// Parses one permutation in 1-based cycle notation, such as `(1 2 3)(4 5)` or `(1,2)`.
    ///
    /// `e`, `1`, `id` and `()` mean the identity. Cycles compose right to left, so
    /// `(1 2)(2 3)` applies `(2 3)` first.
    pub fn parse(src: &str) -> Result<Self, GroupError> {
        let s = src.trim();
        if s.is_empty() {
            return Err(GroupError::Parse(
                "type a permutation in cycle notation, such as (1 2 3)".into(),
            ));
        }
        if matches!(s, "e" | "1" | "id") {
            return Ok(Perm::identity());
        }
        let mut acc = Perm::identity();
        let mut rest = s;
        let mut any = false;
        while !rest.is_empty() {
            let r = rest.trim_start();
            if r.is_empty() {
                break;
            }
            let Some(body_start) = r.strip_prefix('(') else {
                return Err(GroupError::Parse(format!(
                    "“{s}” is not in cycle notation. Write permutations like (1 2 3) or (1 2)(3 4)."
                )));
            };
            let Some(close) = body_start.find(')') else {
                return Err(GroupError::Parse("a “(” is not closed".into()));
            };
            let body = &body_start[..close];
            if body.contains('(') {
                return Err(GroupError::Parse(
                    "brackets cannot be nested: write each cycle as (a b c)".into(),
                ));
            }
            let mut pts = Vec::new();
            for t in body
                .split(|c: char| c.is_whitespace() || c == ',')
                .filter(|t| !t.is_empty())
            {
                let v: usize = t.parse().map_err(|_| {
                    GroupError::Parse(format!("“{t}” is not a point: use positive whole numbers"))
                })?;
                if v == 0 || v > MAX_PARSE_POINT {
                    return Err(GroupError::Parse(format!(
                        "use points from 1 to {MAX_PARSE_POINT}"
                    )));
                }
                if pts.contains(&(v - 1)) {
                    return Err(GroupError::Parse(format!(
                        "the cycle ({body}) repeats the point {v}"
                    )));
                }
                pts.push(v - 1);
            }
            if pts.len() > 1 {
                acc = &acc * &Perm::cycle(&pts)?;
            }
            any = true;
            rest = &body_start[close + 1..];
        }
        if !any {
            return Err(GroupError::Parse(
                "type a permutation such as (1 2 3)".into(),
            ));
        }
        Ok(acc)
    }

    /// Parses permutations separated by commas or semicolons outside brackets, as in v1:
    /// `(1 2 3), (1 2)`.
    pub fn parse_list(src: &str) -> Result<Vec<Self>, GroupError> {
        let s = src.trim();
        let mut parts = Vec::new();
        let mut depth = 0;
        let mut cur = String::new();
        for ch in s.chars() {
            match ch {
                '(' => {
                    if depth > 0 {
                        return Err(GroupError::Parse(
                            "brackets cannot be nested: write each cycle as (a b c)".into(),
                        ));
                    }
                    depth = 1;
                }
                ')' => {
                    if depth == 0 {
                        return Err(GroupError::Parse(
                            "there is a “)” without a matching “(”".into(),
                        ));
                    }
                    depth = 0;
                }
                _ => {}
            }
            if (ch == ',' || ch == ';') && depth == 0 {
                parts.push(std::mem::take(&mut cur));
            } else {
                cur.push(ch);
            }
        }
        if depth > 0 {
            return Err(GroupError::Parse("a “(” is not closed".into()));
        }
        parts.push(cur);
        let out: Vec<Perm> = parts
            .iter()
            .map(|p| p.trim())
            .filter(|p| !p.is_empty())
            .map(Perm::parse)
            .collect::<Result<_, _>>()?;
        if out.is_empty() {
            return Err(GroupError::Parse(
                "type at least one permutation, such as (1 2 3), (1 2)".into(),
            ));
        }
        Ok(out)
    }
}

impl Mul<&Perm> for &Perm {
    type Output = Perm;
    /// `self ∘ rhs`: apply `rhs` first.
    fn mul(self, rhs: &Perm) -> Perm {
        let n = self.degree().max(rhs.degree());
        Perm::trimmed((0..n).map(|x| self.apply(rhs.apply(x)) as u32).collect())
    }
}

impl Mul for Perm {
    type Output = Perm;
    fn mul(self, rhs: Perm) -> Perm {
        &self * &rhs
    }
}

impl fmt::Display for Perm {
    /// 1-based cycle notation, `e` for the identity (v1's `cycStr`).
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let cs = self.cycles();
        if cs.is_empty() {
            return f.write_str("e");
        }
        for c in cs {
            f.write_str("(")?;
            for (k, p) in c.iter().enumerate() {
                if k > 0 {
                    f.write_str(" ")?;
                }
                write!(f, "{}", p + 1)?;
            }
            f.write_str(")")?;
        }
        Ok(())
    }
}

impl fmt::Debug for Perm {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Perm{self}")
    }
}

impl std::str::FromStr for Perm {
    type Err = GroupError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Perm::parse(s)
    }
}
