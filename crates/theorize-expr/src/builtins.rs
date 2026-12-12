//! Built-in names: the v1 function lists, constants, Greek letters, and the
//! extra function names native `th` cells know about.
//!
//! These tables are shared by the parser (identifier splitting, bare function
//! application), the evaluators, [`crate::free_names`] and the LaTeX printer.

/// Functions available in complex mode (v1 `CFUN`).
pub const CFUN: &[&str] = &[
    "exp", "log", "ln", "sqrt", "sin", "cos", "tan", "sec", "csc", "cot", "sinh", "cosh", "tanh",
    "asin", "acos", "atan", "conj", "re", "im", "abs", "arg", "gamma",
];

/// Functions available in real mode (v1 `RFUN`, plus `gamma`).
pub const RFUN: &[&str] = &[
    "exp", "log", "ln", "sqrt", "sin", "cos", "tan", "sec", "csc", "cot", "sinh", "cosh", "tanh",
    "asin", "acos", "atan", "abs", "sign", "floor", "ceil", "min", "max", "atan2", "mod", "gamma",
];

/// Further function names understood by native cells (spec 04 §3–4). They are
/// evaluated by the engine, not by this crate; they matter here for
/// [`crate::free_names`] (a call to one of these is not a dependency).
pub const CELL_FUNCS: &[&str] = &[
    // values
    "param",
    "mat",
    // linear algebra
    "det",
    "tr",
    "rank",
    "inv",
    "transpose",
    "eig",
    "svd",
    "norm",
    "randn",
    "goe",
    "cov",
    // groups
    "Z",
    "D",
    "S",
    "A",
    "Dic",
    "group",
    "subgroup",
    "center",
    "order",
    "abelian",
    "normal",
    "index",
    "classes",
    "subgroups",
    // families (for claims over many examples)
    "groups",
    "ints",
    // rings
    "Zmod",
    "GF",
    "units",
    "gcd",
    "factor",
    "isprime",
    "legendre",
    "phi",
    // calculus on expression objects
    "d",
    "grad",
    "jacobian",
    "hessian",
];

/// Constants every mode knows: `pi`, `e`, `i` (complex unit), `oo` (infinity).
pub const CONSTANTS: &[&str] = &["pi", "e", "i", "oo"];

/// Further constant-like names in cells: group and ring constants.
pub const CELL_CONSTANTS: &[&str] = &["Q8", "ZZ", "QQ", "RR", "CC", "NN"];

/// Keywords reserved by the maths grammar (never identifiers). Words that end an operand: `over` (a ring), `xx` (a product), and `for`, `in`, `if` in
/// claims over a family (`check … for G in groups(8) if abelian(G)`).
pub const KEYWORDS: &[&str] = &["over", "xx", "for", "in", "if"];

/// Greek letter names with their LaTeX command (lower- and upper-case) and
/// unicode character, used by the tokenizer (unicode input) and LaTeX output.
pub const GREEK: &[(&str, &str, char)] = &[
    ("alpha", "\\alpha", 'α'),
    ("beta", "\\beta", 'β'),
    ("gamma", "\\gamma", 'γ'),
    ("delta", "\\delta", 'δ'),
    ("epsilon", "\\epsilon", 'ε'),
    ("zeta", "\\zeta", 'ζ'),
    ("eta", "\\eta", 'η'),
    ("theta", "\\theta", 'θ'),
    ("iota", "\\iota", 'ι'),
    ("kappa", "\\kappa", 'κ'),
    ("lambda", "\\lambda", 'λ'),
    ("mu", "\\mu", 'μ'),
    ("nu", "\\nu", 'ν'),
    ("xi", "\\xi", 'ξ'),
    ("omicron", "o", 'ο'),
    ("pi", "\\pi", 'π'),
    ("rho", "\\rho", 'ρ'),
    ("sigma", "\\sigma", 'σ'),
    ("tau", "\\tau", 'τ'),
    ("upsilon", "\\upsilon", 'υ'),
    ("phi", "\\phi", 'φ'),
    ("chi", "\\chi", 'χ'),
    ("psi", "\\psi", 'ψ'),
    ("omega", "\\omega", 'ω'),
    ("Gamma", "\\Gamma", 'Γ'),
    ("Delta", "\\Delta", 'Δ'),
    ("Theta", "\\Theta", 'Θ'),
    ("Lambda", "\\Lambda", 'Λ'),
    ("Xi", "\\Xi", 'Ξ'),
    ("Pi", "\\Pi", 'Π'),
    ("Sigma", "\\Sigma", 'Σ'),
    ("Upsilon", "\\Upsilon", 'Υ'),
    ("Phi", "\\Phi", 'Φ'),
    ("Psi", "\\Psi", 'Ψ'),
    ("Omega", "\\Omega", 'Ω'),
];

/// LaTeX command for a Greek letter name.
pub fn greek_tex(name: &str) -> Option<&'static str> {
    GREEK.iter().find(|g| g.0 == name).map(|g| g.1)
}

/// Greek name for a unicode Greek character.
pub fn greek_from_char(c: char) -> Option<&'static str> {
    GREEK.iter().find(|g| g.2 == c).map(|g| g.0)
}

/// Whether `name` is a v1 function (real or complex).
pub fn is_v1_function(name: &str) -> bool {
    CFUN.contains(&name) || RFUN.contains(&name)
}

/// Whether `name` is any built-in function name (v1 or cell).
pub fn is_builtin_function(name: &str) -> bool {
    is_v1_function(name) || CELL_FUNCS.contains(&name)
}

/// Whether `name` is a built-in constant (in value position).
pub fn is_builtin_constant(name: &str) -> bool {
    CONSTANTS.contains(&name) || CELL_CONSTANTS.contains(&name)
}

/// Number of arguments of a v1 function: `Some(2)` for `min max atan2 mod`,
/// `Some(1)` for the other v1 functions, `None` for anything else.
pub fn arity(name: &str) -> Option<usize> {
    match name {
        "min" | "max" | "atan2" | "mod" => Some(2),
        n if is_v1_function(n) => Some(1),
        _ => None,
    }
}
