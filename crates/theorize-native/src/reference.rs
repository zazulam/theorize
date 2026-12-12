//! The reference for native (```th) cells: every built-in function and constant with its
//! signature, what it does and a runnable example. One table feeds the help page
//! (`help/reference/functions.md`), the docs site and the editor's completions; a test
//! runs every example in the engine (each ends in a `check`, so the documented result
//! is verified too) and fails if a built-in name is missing here.

/// One built-in.
#[derive(Debug, Clone, Copy, serde::Serialize)]
pub struct Entry {
    pub name: &'static str,
    /// Other names for the same thing.
    pub aliases: &'static [&'static str],
    /// How to call it, e.g. `det(A)`. Constants: just the name.
    pub signature: &'static str,
    pub category: &'static str,
    /// One sentence.
    pub summary: &'static str,
    /// A runnable cell that ends in a `check` of the documented result.
    pub example: &'static str,
}

pub const CATEGORIES: &[&str] = &[
    "Values and sliders",
    "Families",
    "Calculus",
    "Linear algebra",
    "Random matrices and data",
    "Groups",
    "Rings and number theory",
    "Scalar functions",
    "Constants",
];

const fn e(
    name: &'static str,
    aliases: &'static [&'static str],
    signature: &'static str,
    category: &'static str,
    summary: &'static str,
    example: &'static str,
) -> Entry {
    Entry {
        name,
        aliases,
        signature,
        category,
        summary,
        example,
    }
}

const V: &str = "Values and sliders";
const FAM: &str = "Families";
const CAL: &str = "Calculus";
const LA: &str = "Linear algebra";
const RND: &str = "Random matrices and data";
const GR: &str = "Groups";
const RI: &str = "Rings and number theory";
const SC: &str = "Scalar functions";
const K: &str = "Constants";

pub const ENTRIES: &[Entry] = &[
    e(
        "groups",
        &[],
        "groups(n)",
        FAM,
        "Every group of order at most n (up to 15), one of each up to isomorphism, smallest first: a family to check a claim over.",
        "check order(center(G)) >= 1 for G in groups(8)\ncheck abelian(G) for G in groups(15) if order(G) == 9",
    ),
    e(
        "ints",
        &[],
        "ints(a, b)",
        FAM,
        "The integers from a to b, both included: a family to check a claim over.",
        "check n^2 - n + 41 > 0 for n in ints(1, 40)\ncheck isprime(n^2 - n + 41) for n in ints(1, 40)",
    ),
    // values and sliders
    e(
        "param",
        &[],
        "param(value, lo, hi)",
        V,
        "A slider: its value now, and the range it moves in. Add `log` for a logarithmic slider or `int` for whole numbers.",
        "mu = param(0.3, -1, 1)\nn = param(3, 1, 10, int)\ncheck mu == 0.3\ncheck n == 3",
    ),
    e(
        "mat",
        &[],
        "mat(a, b; c, d)",
        V,
        "A matrix, written row by row: commas between entries, semicolons between rows.",
        "A = mat(1, 2; 3, 4)\ncheck det(A) == -2",
    ),
    e(
        "I",
        &["eye"],
        "I(n)",
        V,
        "The n × n identity matrix.",
        "check tr(I(3)) == 3",
    ),
    e(
        "lower",
        &[],
        "lower(text)",
        V,
        "Text in lower case, trimmed (for comparing answers).",
        "check lower(\" Abelian \") == \"abelian\"",
    ),
    // calculus
    e(
        "d",
        &[],
        "d(f, x)",
        CAL,
        "The derivative of a function in one of its variables, as a new function (exact, symbolic).",
        "f(x) = x^3\ng = d(f, x)\ncheck g(2) == 12",
    ),
    e(
        "grad",
        &[],
        "grad(f) or grad(f, p)",
        CAL,
        "The gradient of a real function: a vector field, or its value at the point p.",
        "f(x, y) = x^2 * y\ncheck grad(f, (1, 2)) == (4, 1)",
    ),
    e(
        "jacobian",
        &[],
        "jacobian(F, p)",
        CAL,
        "The Jacobian matrix of a vector field at the point p.",
        "F(x, y) = (x*y, x + y)\nJ = jacobian(F, (1, 2))\ncheck det(J) == 1",
    ),
    e(
        "hessian",
        &[],
        "hessian(f, p)",
        CAL,
        "The Hessian matrix of second derivatives of a real function at the point p.",
        "f(x, y) = x^2 + 3*x*y\ncheck det(hessian(f, (0, 0))) == -9",
    ),
    // linear algebra
    e(
        "det",
        &[],
        "det(A)",
        LA,
        "The determinant of a square matrix.",
        "check det(mat(1, 2; 3, 4)) == -2",
    ),
    e(
        "tr",
        &["trace"],
        "tr(A)",
        LA,
        "The trace: the sum of the diagonal.",
        "check tr(mat(1, 2; 3, 4)) == 5",
    ),
    e(
        "rank",
        &[],
        "rank(A)",
        LA,
        "The rank: how many independent rows (or columns).",
        "check rank(mat(1, 2; 2, 4)) == 1",
    ),
    e(
        "inv",
        &[],
        "inv(A)",
        LA,
        "The inverse of a square matrix (or of a group element: inv(x)).",
        "check det(inv(mat(2, 0; 0, 4))) ~= 0.125",
    ),
    e(
        "transpose",
        &["T"],
        "transpose(A)",
        LA,
        "The transpose: rows become columns.",
        "A = mat(1, 2; 3, 4)\ncheck tr(transpose(A) * A) == 30",
    ),
    e(
        "eig",
        &["eigenvalues"],
        "eig(A)",
        LA,
        "The eigenvalues, largest real part first (complex ones as a + bi).",
        "check eig(mat(2, 0; 0, 3)) == (3, 2)",
    ),
    e(
        "svd",
        &["singular_values"],
        "svd(A)",
        LA,
        "The singular values, largest first.",
        "check svd(mat(3, 0; 0, -4)) == (4, 3)",
    ),
    e(
        "norm",
        &[],
        "norm(x)",
        LA,
        "Length of a vector, the spectral norm of a matrix, or the modulus of a number.",
        "check norm((3, 4)) == 5",
    ),
    e(
        "dot",
        &[],
        "dot(v, w)",
        LA,
        "The dot product of two vectors of the same length.",
        "check dot((1, 2), (3, 4)) == 11",
    ),
    e(
        "cross",
        &[],
        "cross(v, w)",
        LA,
        "The cross product of two vectors in 3-D.",
        "check cross((1, 0, 0), (0, 1, 0)) == (0, 0, 1)",
    ),
    // random matrices and data
    e(
        "randn",
        &[],
        "randn(n, m) or randn(n, m, seed)",
        RND,
        "An n × m matrix of standard normal samples (the same for the same seed).",
        "X = randn(200, 3, 7)\ncheck rank(X) == 3",
    ),
    e(
        "goe",
        &[],
        "goe(n) or goe(n, seed)",
        RND,
        "A random symmetric matrix from the Gaussian orthogonal ensemble (n ≤ 2000).",
        "H = goe(50, 1)\ncheck rank(H - transpose(H)) == 0",
    ),
    e(
        "cov",
        &[],
        "cov(X)",
        RND,
        "The sample covariance XᵀX / n of a data matrix with one row per sample.",
        "check cov(mat(1, 0; -1, 0)) == mat(1, 0; 0, 0)",
    ),
    // groups
    e(
        "Z",
        &["C"],
        "Z(n)",
        GR,
        "The cyclic group of order n.",
        "check order(Z(6)) == 6\ncheck cyclic(Z(6))",
    ),
    e(
        "D",
        &[],
        "D(n)",
        GR,
        "The dihedral group of order 2n (symmetries of an n-gon), generated by r and s.",
        "check order(D(4)) == 8",
    ),
    e(
        "S",
        &[],
        "S(n)",
        GR,
        "The symmetric group on n points (n ≤ 6).",
        "check order(S(4)) == 24",
    ),
    e(
        "A",
        &[],
        "A(n)",
        GR,
        "The alternating group: even permutations of n points (n ≤ 6).",
        "check order(A(5)) == 60\ncheck solvable(A(5)) == false",
    ),
    e(
        "Dic",
        &[],
        "Dic(n)",
        GR,
        "The dicyclic group of order 4n.",
        "check order(Dic(3)) == 12",
    ),
    e(
        "group",
        &[],
        "group(p, q, …)",
        GR,
        "The permutation group generated by permutations in cycle notation.",
        "G = group((1 2 3), (1 2))\ncheck G == S(3)",
    ),
    e(
        "subgroup",
        &[],
        "subgroup(G, x, …)",
        GR,
        "The subgroup of G generated by the given elements.",
        "G = D(4)\nH = subgroup(G, r^2)\ncheck order(H) == 2",
    ),
    e(
        "elem",
        &[],
        "elem(G, x)",
        GR,
        "An element of G as a value, to name and compare.",
        "G = D(4)\nx = elem(G, r*s)\ncheck order(x) == 2",
    ),
    e(
        "center",
        &["centre"],
        "center(G)",
        GR,
        "The centre: elements that commute with everything.",
        "check order(center(D(4))) == 2",
    ),
    e(
        "derived",
        &["commutator"],
        "derived(G)",
        GR,
        "The derived (commutator) subgroup.",
        "check order(derived(S(4))) == 12",
    ),
    e(
        "order",
        &[],
        "order(x)",
        GR,
        "The order of a group, subgroup, element or finite ring.",
        "check order(S(3)) == 6",
    ),
    e(
        "index",
        &[],
        "index(G, H)",
        GR,
        "How many cosets of H in G.",
        "G = S(3)\ncheck index(G, subgroup(G, (1 2 3))) == 2",
    ),
    e(
        "abelian",
        &[],
        "abelian(G)",
        GR,
        "Whether everything commutes.",
        "check abelian(Z(4) × Z(2))",
    ),
    e(
        "cyclic",
        &[],
        "cyclic(G)",
        GR,
        "Whether one element generates the group.",
        "check cyclic(V4) == false",
    ),
    e(
        "solvable",
        &[],
        "solvable(G)",
        GR,
        "Whether the group is solvable.",
        "check solvable(S(4))",
    ),
    e(
        "nilpotent",
        &[],
        "nilpotent(G)",
        GR,
        "Whether the group is nilpotent.",
        "check nilpotent(Q8)",
    ),
    e(
        "normal",
        &[],
        "normal(H)",
        GR,
        "Whether a subgroup is normal in its group.",
        "G = D(4)\ncheck normal(subgroup(G, r))",
    ),
    e(
        "classes",
        &[],
        "classes(G)",
        GR,
        "How many conjugacy classes.",
        "check classes(S(4)) == 5",
    ),
    e(
        "subgroups",
        &[],
        "subgroups(G)",
        GR,
        "How many subgroups.",
        "check subgroups(S(3)) == 6",
    ),
    e(
        "normals",
        &["normal_subgroups"],
        "normals(G)",
        GR,
        "How many normal subgroups.",
        "check normals(S(3)) == 3",
    ),
    e(
        "exponent",
        &[],
        "exponent(G)",
        GR,
        "The smallest n with xⁿ = 1 for every element.",
        "check exponent(S(3)) == 6",
    ),
    e(
        "identify",
        &["iso"],
        "identify(G)",
        GR,
        "The group's name up to isomorphism, e.g. \"D₄\".",
        "check identify(group((1 2 3 4), (1 3))) == \"D₄\"",
    ),
    e(
        "Q8",
        &[],
        "Q8",
        GR,
        "The quaternion group (elements ±1, ±i, ±j, ±k).",
        "check order(Q8) == 8",
    ),
    e(
        "V4",
        &[],
        "V4",
        GR,
        "The Klein four-group.",
        "check V4 == Z(2) × Z(2)",
    ),
    // rings and number theory
    e(
        "Zmod",
        &[],
        "Zmod(n)",
        RI,
        "The integers mod n.",
        "check units(Zmod(12)) == 4",
    ),
    e(
        "GF",
        &[],
        "GF(q)",
        RI,
        "The finite field with q elements (q a prime power).",
        "check order(GF(9)) == 9",
    ),
    e(
        "units",
        &[],
        "units(R)",
        RI,
        "How many invertible elements a ring has.",
        "check units(GF(8)) == 7",
    ),
    e(
        "unitgroup",
        &[],
        "unitgroup(Zmod(n))",
        RI,
        "The structure of the group of units, as text.",
        "check unitgroup(Zmod(8)) == \"Z₂ × Z₂\"",
    ),
    e(
        "phi",
        &["totient"],
        "phi(n)",
        RI,
        "Euler's totient: how many k ≤ n are coprime to n.",
        "check phi(12) == 4",
    ),
    e(
        "gcd",
        &[],
        "gcd(a, b)",
        RI,
        "The greatest common divisor.",
        "check gcd(12, 18) == 6",
    ),
    e(
        "lcm",
        &[],
        "lcm(a, b)",
        RI,
        "The least common multiple.",
        "check lcm(4, 6) == 12",
    ),
    e(
        "isprime",
        &["prime"],
        "isprime(n)",
        RI,
        "Whether n is prime.",
        "check isprime(97)",
    ),
    e(
        "factor",
        &[],
        "factor(n)",
        RI,
        "The prime factorisation of n ≥ 2, as text.",
        "check factor(360) == \"2^3 · 3^2 · 5\"",
    ),
    e(
        "legendre",
        &["jacobi"],
        "legendre(a, p)",
        RI,
        "The Legendre (Jacobi) symbol: 1 if a is a square mod p, -1 if not, 0 if p divides a.",
        "check legendre(2, 7) == 1",
    ),
    e(
        "mod",
        &[],
        "mod(a, n)",
        RI,
        "The remainder of a divided by n (never negative).",
        "check mod(-1, 5) == 4",
    ),
    // scalar functions
    e(
        "sqrt",
        &[],
        "sqrt(x)",
        SC,
        "The square root (complex for negative x).",
        "check sqrt(16) == 4",
    ),
    e("exp", &[], "exp(x)", SC, "eˣ.", "check exp(0) == 1"),
    e(
        "log",
        &["ln"],
        "log(x)",
        SC,
        "The natural logarithm.",
        "check log(e) ~= 1",
    ),
    e(
        "sin",
        &[],
        "sin(x)",
        SC,
        "Sine (radians).",
        "check sin(pi/2) ~= 1",
    ),
    e(
        "cos",
        &[],
        "cos(x)",
        SC,
        "Cosine (radians).",
        "check cos(0) == 1",
    ),
    e(
        "tan",
        &[],
        "tan(x)",
        SC,
        "Tangent (radians).",
        "check tan(pi/4) ~= 1",
    ),
    e(
        "sec",
        &[],
        "sec(x)",
        SC,
        "Secant: 1 / cos(x).",
        "check sec(0) == 1",
    ),
    e(
        "csc",
        &[],
        "csc(x)",
        SC,
        "Cosecant: 1 / sin(x).",
        "check csc(pi/2) ~= 1",
    ),
    e(
        "cot",
        &[],
        "cot(x)",
        SC,
        "Cotangent: cos(x) / sin(x).",
        "check cot(pi/4) ~= 1",
    ),
    e(
        "asin",
        &[],
        "asin(x)",
        SC,
        "Inverse sine.",
        "check asin(1) ~= pi/2",
    ),
    e(
        "acos",
        &[],
        "acos(x)",
        SC,
        "Inverse cosine.",
        "check acos(1) == 0",
    ),
    e(
        "atan",
        &[],
        "atan(x)",
        SC,
        "Inverse tangent.",
        "check atan(1) ~= pi/4",
    ),
    e(
        "atan2",
        &[],
        "atan2(y, x)",
        SC,
        "The angle of the point (x, y), from -π to π.",
        "check atan2(1, -1) ~= 3*pi/4",
    ),
    e(
        "sinh",
        &[],
        "sinh(x)",
        SC,
        "Hyperbolic sine.",
        "check sinh(0) == 0",
    ),
    e(
        "cosh",
        &[],
        "cosh(x)",
        SC,
        "Hyperbolic cosine.",
        "check cosh(0) == 1",
    ),
    e(
        "tanh",
        &[],
        "tanh(x)",
        SC,
        "Hyperbolic tangent.",
        "check tanh(0) == 0",
    ),
    e(
        "abs",
        &[],
        "abs(x)",
        SC,
        "Absolute value (the modulus, for complex numbers).",
        "check abs(-3) == 3\ncheck abs(3 + 4i) == 5",
    ),
    e(
        "sign",
        &[],
        "sign(x)",
        SC,
        "-1, 0 or 1.",
        "check sign(-2.5) == -1",
    ),
    e(
        "floor",
        &[],
        "floor(x)",
        SC,
        "Round down.",
        "check floor(2.7) == 2",
    ),
    e(
        "ceil",
        &[],
        "ceil(x)",
        SC,
        "Round up.",
        "check ceil(2.1) == 3",
    ),
    e(
        "min",
        &[],
        "min(a, b)",
        SC,
        "The smaller of two numbers.",
        "check min(3, 5) == 3",
    ),
    e(
        "max",
        &[],
        "max(a, b)",
        SC,
        "The larger of two numbers.",
        "check max(3, 5) == 5",
    ),
    e(
        "gamma",
        &[],
        "gamma(x)",
        SC,
        "The gamma function: gamma(n) = (n - 1)!.",
        "check gamma(5) ~= 24",
    ),
    e(
        "re",
        &[],
        "re(z)",
        SC,
        "The real part of a complex number.",
        "check re(3 + 4i) == 3",
    ),
    e(
        "im",
        &[],
        "im(z)",
        SC,
        "The imaginary part.",
        "check im(3 + 4i) == 4",
    ),
    e(
        "conj",
        &[],
        "conj(z)",
        SC,
        "The complex conjugate.",
        "check conj(3 + 4i) == 3 - 4i",
    ),
    e(
        "arg",
        &[],
        "arg(z)",
        SC,
        "The angle of z, from -π to π.",
        "check arg(i) ~= pi/2",
    ),
    // constants
    e(
        "pi",
        &[],
        "pi",
        K,
        "π (also written π).",
        "check pi ~= 3.14159, tol=1e-5",
    ),
    e(
        "e",
        &[],
        "e",
        K,
        "Euler's number, 2.718…",
        "check e ~= 2.71828, tol=1e-5",
    ),
    e(
        "i",
        &[],
        "i",
        K,
        "The imaginary unit (also as a suffix: 3 + 4i).",
        "check i^2 == -1",
    ),
    e("oo", &[], "oo", K, "Infinity.", "check oo > 10^100"),
    e(
        "true",
        &["false"],
        "true, false",
        K,
        "The two truth values.",
        "check true",
    ),
    e(
        "CC",
        &["RR", "ZZ", "QQ", "NN"],
        "CC",
        K,
        "Number sets, for a function's domain: h(z: CC) is a complex function.",
        "h(z: CC) = z^2\ncheck h(i) == -1",
    ),
];

/// Every name the reference covers (names and aliases).
pub fn names() -> impl Iterator<Item = &'static str> {
    ENTRIES
        .iter()
        .flat_map(|e| std::iter::once(e.name).chain(e.aliases.iter().copied()))
}

/// The built-in function nearest to a misspelt name (a typo or two away), for "did you
/// mean …?".
pub fn closest(name: &str) -> Option<&'static Entry> {
    // One- and two-letter names are a typo away from too much (`f` from `d`).
    if name.chars().count() < 3 {
        return None;
    }
    let lower = name.to_lowercase();
    ENTRIES
        .iter()
        .filter(|e| e.category != "Constants")
        .flat_map(|e| {
            std::iter::once(e.name)
                .chain(e.aliases.iter().copied())
                .map(move |n| (n, e))
        })
        .map(|(n, e)| (distance(&lower, &n.to_lowercase()), e))
        .filter(|(d, _)| *d <= if name.chars().count() <= 4 { 1 } else { 2 })
        .min_by_key(|(d, _)| *d)
        .map(|(_, e)| e)
}

/// Edit distance, with swapping two neighbouring letters counted as one edit.
fn distance(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    // Rows i - 2, i - 1 and i of the table.
    let mut before: Vec<usize> = vec![0; b.len() + 1];
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, &x) in a.iter().enumerate() {
        let mut cur = vec![i + 1; b.len() + 1];
        for (j, &y) in b.iter().enumerate() {
            let mut v = (prev[j + 1] + 1)
                .min(cur[j] + 1)
                .min(prev[j] + usize::from(x != y));
            if i > 0 && j > 0 && x == b[j - 1] && a[i - 1] == y {
                v = v.min(before[j - 1] + 1);
            }
            cur[j + 1] = v;
        }
        before = std::mem::replace(&mut prev, cur);
    }
    prev[b.len()]
}

/// The help page (`help/reference/functions.md`).
pub fn markdown() -> String {
    let mut out = String::from(
        "---\ntitle: Functions in native cells\nsummary: Every built-in function and constant of native (th) cells, with what it does and an example you can run.\nkeywords: [reference, functions, built-in, builtins, list, det, eig, group, param, constants]\n---\n# Functions in native cells\n\nEverything a native (`th`) cell knows without importing anything. Each example is a cell you can\npaste and run; its `check` shows the result. (Generated from the engine's own table and\ntested against it, so it is always current.)\n",
    );
    for cat in CATEGORIES {
        out.push_str(&format!("\n## {cat}\n"));
        for e in ENTRIES.iter().filter(|e| e.category == *cat) {
            let also = if e.aliases.is_empty() {
                String::new()
            } else {
                format!(
                    " (also {})",
                    e.aliases
                        .iter()
                        .map(|a| format!("`{a}`"))
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            };
            out.push_str(&format!(
                "\n### `{}`{also}\n\n{}\n\n```th\n{}\n```\n",
                e.signature, e.summary, e.example
            ));
        }
    }
    out
}

/// The editor's completions (`web/src/editor/reference.json`).
pub fn json() -> String {
    serde_json::to_string_pretty(
        &serde_json::json!({ "categories": CATEGORIES, "entries": ENTRIES }),
    )
    .expect("serialises")
        + "\n"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suggests_the_nearest_builtin() {
        assert_eq!(closest("jacobain").map(|e| e.name), Some("jacobian"));
        assert_eq!(closest("sni").map(|e| e.name), Some("sin"));
        assert_eq!(closest("Det").map(|e| e.name), Some("det"));
        assert_eq!(closest("eigenvalus").map(|e| e.name), Some("eig"));
        assert!(closest("velocity").is_none());
        assert!(closest("f").is_none());
    }
}
