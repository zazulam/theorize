//! Character tables of finite groups by Burnside's method (numeric), with the values
//! recognised as exact algebraic numbers where they have a simple form.
//!
//! The class sums `K_i` span the centre of the group algebra; `K_i K_j = Σ_l c_ij^l K_l`
//! with integer structure constants. For an irreducible character χ the central character
//! `ω_χ(K_i) = |C_i| χ(g_i) / χ(1)` satisfies `ω(K_i) ω(K_j) = Σ_l c_ij^l ω(K_l)`, so the
//! vectors `(ω_χ(K_l))_l` are the common eigenvectors of the matrices `(A_i)_{jl} = c_ij^l`.
//! One random combination of the `A_i` separates them; `χ(1)² = |G| / Σ_l |ω_l|² / |C_l|`.
//!
//! Exact tables (cyclotomic field elements) come from GAP through the Sage pack; these
//! numeric ones work without it and are checked against GAP in the differential tests.

use super::FiniteGroup;
use crate::linalg::Matrix;
use num_complex::Complex64 as C;
use serde::{Deserialize, Serialize};

/// One conjugacy class.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ClassInfo {
    /// A representative (the smallest element index).
    pub rep: usize,
    pub size: usize,
    /// Order of its elements.
    pub order: usize,
    /// `|C_G(g)| = |G| / size`.
    pub centralizer: usize,
    /// Class of `g²` (the power map, for Frobenius–Schur indicators).
    pub square: usize,
}

/// A value recognised as an exact algebraic number.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Exact {
    pub text: String,
    pub latex: String,
}

/// One irreducible character.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Character {
    pub degree: usize,
    pub values: Vec<C>,
    /// Exact forms of the values where recognised (`None` if not).
    pub exact: Vec<Option<Exact>>,
    /// Frobenius–Schur indicator: 1 real, 0 complex, −1 quaternionic.
    pub indicator: i32,
    /// Classes in the kernel (where χ(g) = χ(1)).
    pub kernel: Vec<usize>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CharacterTable {
    pub classes: Vec<ClassInfo>,
    pub characters: Vec<Character>,
    /// Largest deviation from the row orthogonality relations (a check of the numerics).
    pub residual: f64,
}

/// The character table of `g`: classes by element order then size; rows trivial first,
/// then by degree, real before complex, then by their values.
pub fn character_table(g: &FiniteGroup) -> Result<CharacterTable, String> {
    let n = g.order();
    let mut cc = g.conjugacy_classes();
    let k = cc.classes.len();
    let orders = g.element_orders();
    // Canonical class order: by element order, then size (then smallest element).
    cc.classes.sort_by_key(|c| (orders[c[0]], c.len(), c[0]));
    for (i, c) in cc.classes.iter().enumerate() {
        for &x in c {
            cc.class_of[x] = i;
        }
    }
    let classes: Vec<ClassInfo> = cc
        .classes
        .iter()
        .map(|c| {
            let rep = c[0];
            ClassInfo {
                rep,
                size: c.len(),
                order: orders[rep],
                centralizer: n / c.len(),
                square: cc.class_of[g.mul(rep, rep)],
            }
        })
        .collect();
    // Structure constants: count products x·y (x ∈ C_i, y ∈ C_j) landing in each class.
    let mut c = vec![0.0f64; k * k * k];
    for (i, ci) in cc.classes.iter().enumerate() {
        for (j, cj) in cc.classes.iter().enumerate() {
            for &x in ci {
                for &y in cj {
                    c[(i * k + j) * k + cc.class_of[g.mul(x, y)]] += 1.0;
                }
            }
        }
    }
    for i in 0..k {
        for j in 0..k {
            for l in 0..k {
                c[(i * k + j) * k + l] /= classes[l].size as f64;
            }
        }
    }
    let mut best: Option<(Vec<Vec<C>>, f64)> = None;
    // A few random combinations, keeping the one with the cleanest orthogonality.
    let mut seed: u64 = 0x9e37_79b9_7f4a_7c15;
    let mut rnd = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 11) as f64 / (1u64 << 53) as f64 + 0.5
    };
    for _attempt in 0..6 {
        let r: Vec<f64> = (0..k).map(|_| rnd()).collect();
        let a = Matrix::from_fn(k, k, |j, l| {
            (0..k).map(|i| r[i] * c[(i * k + j) * k + l]).sum()
        });
        let e = a.eigen().map_err(|e| e.to_string())?;
        let mut chars: Vec<Vec<C>> = Vec::with_capacity(k);
        let mut ok = true;
        for col in 0..k {
            let v: Vec<C> = (0..k).map(|row| e.vectors[(row, col)]).collect();
            if v[0].norm() < 1e-12 {
                ok = false;
                break;
            }
            let omega: Vec<C> = v.iter().map(|x| x / v[0]).collect();
            let s: f64 = omega
                .iter()
                .zip(&classes)
                .map(|(w, cl)| w.norm_sqr() / cl.size as f64)
                .sum();
            let d = (n as f64 / s).sqrt();
            let chi: Vec<C> = omega
                .iter()
                .zip(&classes)
                .map(|(w, cl)| w * d / cl.size as f64)
                .collect();
            chars.push(chi);
        }
        if !ok || chars.len() != k {
            continue;
        }
        // Row orthogonality: ⟨χ_a, χ_b⟩ = δ_ab.
        let mut res: f64 = 0.0;
        for a_ in 0..k {
            for b_ in a_..k {
                let ip: C = (0..k)
                    .map(|l| chars[a_][l] * chars[b_][l].conj() * classes[l].size as f64)
                    .sum::<C>()
                    / n as f64;
                let want = if a_ == b_ { 1.0 } else { 0.0 };
                res = res.max((ip - C::new(want, 0.0)).norm());
            }
        }
        if best.as_ref().is_none_or(|b| res < b.1) {
            best = Some((chars, res));
        }
        if res < 1e-8 {
            break;
        }
    }
    let (chars, residual) = best.ok_or("the class algebra didn't separate the characters")?;
    if residual > 1e-5 {
        return Err(format!(
            "character table numerics failed (residual {residual:.1e})"
        ));
    }
    let mut characters: Vec<Character> = chars
        .into_iter()
        .map(|vals| {
            let vals: Vec<C> = vals.into_iter().map(snap).collect();
            let degree = vals[0].re.round() as usize;
            let indicator: f64 = classes
                .iter()
                .map(|cl| cl.size as f64 * vals[cl.square].re)
                .sum::<f64>()
                / n as f64;
            Character {
                degree,
                exact: vals.iter().map(|&z| recognise(z)).collect(),
                indicator: indicator.round() as i32,
                kernel: (0..k)
                    .filter(|&l| (vals[l] - vals[0]).norm() < 1e-8)
                    .collect(),
                values: vals,
            }
        })
        .collect();
    // Trivial first, then by degree, real before complex, then by the values.
    characters.sort_by(|a, b| {
        let trivial = |c: &Character| {
            !c.values
                .iter()
                .all(|v| (v - C::new(1.0, 0.0)).norm() < 1e-8)
        };
        trivial(a)
            .cmp(&trivial(b))
            .then(a.degree.cmp(&b.degree))
            .then(b.indicator.cmp(&a.indicator))
            .then_with(|| {
                for (x, y) in a.values.iter().zip(&b.values) {
                    let o = y.re.total_cmp(&x.re).then(y.im.total_cmp(&x.im));
                    if o != std::cmp::Ordering::Equal && (x - y).norm() > 1e-9 {
                        return o;
                    }
                }
                std::cmp::Ordering::Equal
            })
    });
    Ok(CharacterTable {
        classes,
        characters,
        residual,
    })
}

/// Round away floating-point dust.
fn snap(z: C) -> C {
    let f = |x: f64| {
        let r = x.round();
        if (x - r).abs() < 1e-9 { r + 0.0 } else { x }
    };
    C::new(f(z.re), f(z.im))
}

/// Recognise `x` as `(a + b√d)/c` with small integers (real parts of cyclotomic values).
fn real_form(x: f64) -> Option<(i64, i64, i64, i64)> {
    for c in [1i64, 2, 3, 4] {
        if ((x * c as f64) - (x * c as f64).round()).abs() < 1e-9 {
            return Some(((x * c as f64).round() as i64, 0, 1, c));
        }
    }
    for d in [2i64, 3, 5, 6, 7, 10, 11, 13, 15, 17, 21] {
        let s = (d as f64).sqrt();
        for c in [1i64, 2, 4] {
            for b in -6i64..=6 {
                if b == 0 {
                    continue;
                }
                let a = x * c as f64 - b as f64 * s;
                if (a - a.round()).abs() < 1e-9 {
                    return Some((a.round() as i64, b, d, c));
                }
            }
        }
    }
    None
}

fn gcd(a: i64, b: i64) -> i64 {
    if b == 0 { a.abs() } else { gcd(b, a % b) }
}

fn fmt_real(f: (i64, i64, i64, i64)) -> (String, String) {
    let (mut a, mut b, d, mut c) = f;
    let g = gcd(gcd(a, b), c).max(1);
    a /= g;
    b /= g;
    c /= g;
    if c < 0 {
        a = -a;
        b = -b;
        c = -c;
    }
    let surd = |b: i64, tex: bool| -> String {
        let root = if tex {
            format!("\\sqrt{{{d}}}")
        } else {
            format!("√{d}")
        };
        match b {
            1 => root,
            -1 => format!("-{root}"),
            _ => format!("{b}{root}"),
        }
    };
    let num = |tex: bool| -> String {
        match (a, b) {
            (a, 0) => a.to_string(),
            (0, b) => surd(b, tex),
            (a, b) if b > 0 => format!("{a} + {}", surd(b, tex)),
            (a, b) => format!("{a} - {}", surd(-b, tex)),
        }
    };
    if c == 1 {
        (num(false), num(true))
    } else if b == 0 || a == 0 {
        // The sign goes before the fraction: -\frac{1}{2}, not \frac{-1}{2}.
        let sign = if a < 0 || b < 0 { "-" } else { "" };
        let mag = |tex: bool| {
            if b == 0 {
                a.abs().to_string()
            } else {
                surd(b.abs(), tex)
            }
        };
        (
            format!("{sign}{}/{c}", mag(false)),
            format!("{sign}\\frac{{{}}}{{{c}}}", mag(true)),
        )
    } else {
        (
            format!("({})/{c}", num(false)),
            format!("\\frac{{{}}}{{{c}}}", num(true)),
        )
    }
}

/// An exact form for a character value, if it has a simple one.
pub fn recognise(z: C) -> Option<Exact> {
    let re = real_form(z.re)?;
    if z.im.abs() < 1e-12 {
        let (text, latex) = fmt_real(re);
        return Some(Exact { text, latex });
    }
    let im = real_form(z.im)?;
    let (rt, rl) = fmt_real(re);
    let (it, il) = fmt_real((im.0.abs(), im.1.abs(), im.2, im.3));
    let neg = z.im < 0.0;
    let imag_t = if it == "1" {
        "i".to_string()
    } else {
        format!("{it}·i")
    };
    let imag_l = if il == "1" {
        "i".to_string()
    } else {
        format!("{il}\\,i")
    };
    let sign = if neg { "-" } else { "+" };
    if z.re.abs() < 1e-12 {
        return Some(Exact {
            text: format!("{}{imag_t}", if neg { "-" } else { "" }),
            latex: format!("{}{imag_l}", if neg { "-" } else { "" }),
        });
    }
    Some(Exact {
        text: format!("{rt} {sign} {imag_t}"),
        latex: format!("{rl} {sign} {imag_l}"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn degrees(t: &CharacterTable) -> Vec<usize> {
        t.characters.iter().map(|c| c.degree).collect()
    }

    #[test]
    fn symmetric_group_s4() {
        let g = FiniteGroup::symmetric(4).unwrap();
        let t = character_table(&g).unwrap();
        assert_eq!(degrees(&t), vec![1, 1, 2, 3, 3]);
        assert!(t.residual < 1e-9);
        // All characters of Sₙ are integer-valued and real (indicator 1).
        for c in &t.characters {
            assert_eq!(c.indicator, 1);
            for (v, e) in c.values.iter().zip(&c.exact) {
                assert_eq!(v.im, 0.0);
                assert_eq!(v.re, v.re.round());
                assert!(e.is_some());
            }
        }
        // Σ χ(1)² = |G|.
        assert_eq!(degrees(&t).iter().map(|d| d * d).sum::<usize>(), 24);
    }

    #[test]
    fn quaternions_and_cyclic() {
        let q8 = FiniteGroup::quaternion();
        let t = character_table(&q8).unwrap();
        assert_eq!(degrees(&t), vec![1, 1, 1, 1, 2]);
        // The 2-dimensional character of Q₈ is quaternionic.
        assert_eq!(t.characters[4].indicator, -1);
        let z3 = FiniteGroup::cyclic(3).unwrap();
        let t = character_table(&z3).unwrap();
        assert_eq!(degrees(&t), vec![1, 1, 1]);
        // Complex characters: indicator 0, values -1/2 ± √3/2 i recognised.
        assert_eq!(t.characters[1].indicator, 0);
        let texts: Vec<String> = t.characters[1]
            .exact
            .iter()
            .map(|e| e.as_ref().unwrap().text.clone())
            .collect();
        assert!(texts.iter().any(|s| s.contains("√3")), "{texts:?}");
    }

    #[test]
    fn a5_has_golden_values() {
        let a5 = FiniteGroup::alternating(5).unwrap();
        let t = character_table(&a5).unwrap();
        assert_eq!(degrees(&t), vec![1, 3, 3, 4, 5]);
        let all: Vec<String> = t
            .characters
            .iter()
            .flat_map(|c| c.exact.iter().flatten().map(|e| e.text.clone()))
            .collect();
        assert!(all.iter().any(|s| s == "(1 + √5)/2"), "{all:?}");
    }

    #[test]
    fn orthogonality_across_families() {
        let mut groups = vec![
            FiniteGroup::symmetric(5).unwrap(),
            FiniteGroup::alternating(4).unwrap(),
        ];
        for n in 2..=14 {
            groups.push(FiniteGroup::dihedral(n).unwrap());
            groups.push(FiniteGroup::cyclic(n).unwrap());
        }
        for g in groups {
            let t = character_table(&g).unwrap_or_else(|e| panic!("{}: {e}", g.name()));
            let n = g.order();
            assert_eq!(t.characters.len(), t.classes.len(), "{}", g.name());
            assert_eq!(
                t.characters
                    .iter()
                    .map(|c| c.degree * c.degree)
                    .sum::<usize>(),
                n,
                "{}",
                g.name()
            );
            // Column orthogonality: Σ_χ χ(g)·conj(χ(h)) = |C_G(g)| δ.
            for a in 0..t.classes.len() {
                for b in 0..t.classes.len() {
                    let s: C = t
                        .characters
                        .iter()
                        .map(|c| c.values[a] * c.values[b].conj())
                        .sum();
                    let want = if a == b {
                        t.classes[a].centralizer as f64
                    } else {
                        0.0
                    };
                    assert!(
                        (s - C::new(want, 0.0)).norm() < 1e-6,
                        "{} classes {a},{b}: {s}",
                        g.name()
                    );
                }
            }
        }
    }
}
