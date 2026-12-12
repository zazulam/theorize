//! LaTeX output for parsed expressions and statements (KaTeX-compatible).
//!
//! Conventions: `a/b` is `\frac{a}{b}`; products are juxtaposed, with `\cdot`
//! before a number or a negative factor; parentheses are added only where
//! precedence needs them; Greek names become letters, `x1` and `x_i` get
//! subscripts, other multi-letter names are upright; v1 functions use the
//! standard operator names (`\sin`, `\ln`, `\Gamma`, `\operatorname{Re}`).

use crate::ast::{BinaryOp, Expr, Node, UnaryOp};
use crate::builtins::greek_tex;
use crate::cell::Stmt;

/// LaTeX for an expression.
pub fn to_latex(node: &Node) -> String {
    tex(node)
}

/// LaTeX for a cell statement: `F(x, y) = …`, `\mu = …`, `\text{check } …`.
pub fn stmt_to_latex(stmt: &Stmt) -> String {
    match stmt {
        Stmt::Bind { name, value, .. } => format!("{} = {}", ident_tex(name), tex(value)),
        Stmt::Func {
            name,
            params,
            body,
            discrete,
            ..
        } => {
            let ps: Vec<String> = params.iter().map(|p| ident_tex(&p.0)).collect();
            let eq = if *discrete { ":=" } else { "=" };
            format!(
                "{}\\left({}\\right) {eq} {}",
                fn_name_tex(name),
                ps.join(", "),
                tex(body)
            )
        }
        Stmt::Check {
            expr,
            label,
            over,
            assume,
            ..
        } => {
            let mut out = if *assume {
                format!("\\text{{assume }} {}", tex(expr))
            } else {
                tex(expr)
            };
            if let Some(o) = over {
                out += &format!(
                    " \\quad \\text{{for }} {} \\in {}",
                    ident_tex(&o.var),
                    tex(&o.list)
                );
                if let Some(f) = &o.filter {
                    out += &format!(" \\text{{ with }} {}", tex(f));
                }
            }
            if let Some(l) = label {
                out += &format!(" \\quad \\text{{({})}}", escape_text(l));
            }
            out
        }
        Stmt::Import { path, names, .. } => {
            let ns: Vec<String> = names
                .iter()
                .map(|(n, l)| {
                    if n == l {
                        ident_tex(n)
                    } else {
                        format!("{} \\text{{ as }} {}", ident_tex(n), ident_tex(l))
                    }
                })
                .collect();
            format!(
                "\\text{{from {} import }} {}",
                escape_text(path),
                ns.join(", ")
            )
        }
    }
}

/// Escape text for `\text{…}`.
pub fn escape_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\textbackslash{}"),
            '{' | '}' | '$' | '%' | '&' | '#' | '_' => {
                out.push('\\');
                out.push(c);
            }
            '^' => out.push_str("\\^{}"),
            '~' => out.push_str("\\~{}"),
            c => out.push(c),
        }
    }
    out
}

fn blackboard(name: &str) -> Option<&'static str> {
    Some(match name {
        "RR" => "\\mathbb{R}",
        "ZZ" => "\\mathbb{Z}",
        "QQ" => "\\mathbb{Q}",
        "CC" => "\\mathbb{C}",
        "NN" => "\\mathbb{N}",
        "HH" => "\\mathbb{H}",
        "FF" => "\\mathbb{F}",
        "PP" => "\\mathbb{P}",
        _ => return None,
    })
}

/// LaTeX for a name: Greek letters, `oo`, blackboard sets, subscripts for
/// `x1` and `x_i`, upright for other multi-letter names.
pub fn ident_tex(name: &str) -> String {
    if let Some(g) = greek_tex(name) {
        return g.into();
    }
    if name == "oo" {
        return "\\infty".into();
    }
    if let Some(b) = blackboard(name) {
        return b.into();
    }
    if let Some((base, sub)) = name.split_once('_')
        && !base.is_empty()
        && !sub.is_empty()
    {
        return format!("{}_{{{}}}", ident_tex(base), ident_tex(sub));
    }
    let letters = name.trim_end_matches(|c: char| c.is_ascii_digit());
    if !letters.is_empty() && letters.len() < name.len() {
        return format!("{}_{{{}}}", ident_tex(letters), &name[letters.len()..]);
    }
    if name.chars().count() == 1 || name.chars().all(|c| c.is_ascii_digit()) {
        name.into()
    } else {
        format!("\\mathrm{{{name}}}")
    }
}

/// LaTeX for a real number: plain decimals, or `m \times 10^{k}` when very
/// small or large.
pub fn real_tex(x: f64) -> String {
    if x.is_nan() {
        return "\\mathrm{NaN}".into();
    }
    if x.is_infinite() {
        return if x > 0.0 {
            "\\infty".into()
        } else {
            "-\\infty".into()
        };
    }
    let a = x.abs();
    if a != 0.0 && !(1e-4..1e15).contains(&a) {
        let s = format!("{x:e}");
        if let Some((m, e)) = s.split_once('e') {
            return format!("{m} \\times 10^{{{e}}}");
        }
    }
    format!("{x}")
}

fn prec(n: &Node) -> u8 {
    match &n.expr {
        Expr::Binary { op, .. } => match op {
            o if o.is_comparison() => 0,
            BinaryOp::Add | BinaryOp::Sub => 2,
            BinaryOp::Mul | BinaryOp::Cross => 4,
            BinaryOp::Div => 6,
            BinaryOp::Pow => 8,
            _ => 10,
        },
        Expr::Over { .. } => 1,
        Expr::Unary { .. } => 3,
        Expr::Int(k) if *k < 0 => 3,
        Expr::Real(x) if *x < 0.0 => 3,
        _ => 10,
    }
}

fn paren(s: &str) -> String {
    format!("\\left({s}\\right)")
}

fn wrap(n: &Node, min: u8) -> String {
    if prec(n) < min {
        paren(&tex(n))
    } else {
        tex(n)
    }
}

/// Whether the printed form starts with a digit or a minus sign.
fn starts_numeric(n: &Node) -> bool {
    match &n.expr {
        Expr::Int(_) | Expr::Real(_) | Expr::Unary { .. } => true,
        Expr::Binary {
            op: BinaryOp::Div, ..
        } => false,
        Expr::Binary { lhs, .. } => prec(n) >= 4 && starts_numeric(lhs),
        _ => false,
    }
}

fn fn_name_tex(name: &str) -> String {
    match name {
        "sin" | "cos" | "tan" | "sec" | "csc" | "cot" | "sinh" | "cosh" | "tanh" | "coth"
        | "exp" | "log" | "ln" | "arg" | "det" | "dim" | "ker" | "deg" | "gcd" | "min" | "max"
        | "sup" | "inf" | "lim" | "hom" => {
            format!("\\{name}")
        }
        "asin" => "\\arcsin".into(),
        "acos" => "\\arccos".into(),
        "atan" => "\\arctan".into(),
        "gamma" => "\\Gamma".into(),
        "re" => "\\operatorname{Re}".into(),
        "im" => "\\operatorname{Im}".into(),
        n if n.chars().count() == 1 => n.into(),
        n if greek_tex(n).is_some() => ident_tex(n),
        n => format!("\\operatorname{{{n}}}"),
    }
}

fn tex(n: &Node) -> String {
    match &n.expr {
        Expr::Int(k) => k.to_string(),
        Expr::Real(x) => real_tex(*x),
        Expr::Str(s) => format!("\\text{{{}}}", escape_text(s)),
        Expr::Ident(s) => ident_tex(s),
        Expr::Unary {
            op: UnaryOp::Neg,
            arg,
        } => {
            let inner = if prec(arg) == 3 {
                paren(&tex(arg))
            } else {
                wrap(arg, 4)
            };
            format!("-{inner}")
        }
        Expr::Binary { op, lhs, rhs } => match op {
            BinaryOp::Add => {
                let r = if prec(rhs) == 3 {
                    paren(&tex(rhs))
                } else {
                    wrap(rhs, 2)
                };
                format!("{} + {r}", wrap(lhs, 2))
            }
            BinaryOp::Sub => format!("{} - {}", wrap(lhs, 2), wrap(rhs, 4)),
            BinaryOp::Mul => {
                let r = wrap(rhs, 4);
                let r = if prec(rhs) == 3 { paren(&tex(rhs)) } else { r };
                let sep = if starts_numeric(rhs) { " \\cdot " } else { " " };
                format!("{}{sep}{r}", wrap(lhs, 3))
            }
            BinaryOp::Cross => format!("{} \\times {}", wrap(lhs, 3), wrap(rhs, 5)),
            BinaryOp::Div => format!("\\frac{{{}}}{{{}}}", tex(lhs), tex(rhs)),
            BinaryOp::Pow => {
                let base = match &lhs.expr {
                    Expr::Call { .. } | Expr::Abs(_) => tex(lhs),
                    _ => wrap(lhs, 10),
                };
                format!("{base}^{{{}}}", tex(rhs))
            }
            cmp => {
                let sym = match cmp {
                    BinaryOp::Eq => "=",
                    BinaryOp::Approx => "\\approx",
                    BinaryOp::Ne => "\\neq",
                    BinaryOp::Lt => "<",
                    BinaryOp::Le => "\\leq",
                    BinaryOp::Gt => ">",
                    _ => "\\geq",
                };
                format!("{} {sym} {}", wrap(lhs, 1), wrap(rhs, 1))
            }
        },
        Expr::Call { func, args, kwargs } => call_tex(func, args, kwargs),
        Expr::Tuple(xs) => paren(&xs.iter().map(tex).collect::<Vec<_>>().join(", ")),
        Expr::Matrix(rows) => matrix_tex("pmatrix", rows),
        Expr::Cycles(cs) => cs
            .iter()
            .map(|c| {
                format!(
                    "({})",
                    c.iter()
                        .map(|k| k.to_string())
                        .collect::<Vec<_>>()
                        .join("\\ ")
                )
            })
            .collect(),
        Expr::Abs(a) => format!("\\left|{}\\right|", tex(a)),
        Expr::Index { base, args } => {
            format!(
                "{}[{}]",
                wrap(base, 10),
                args.iter().map(tex).collect::<Vec<_>>().join(", ")
            )
        }
        Expr::Over { expr, ring } => {
            format!("{} \\ \\text{{over}}\\ {}", wrap(expr, 2), wrap(ring, 2))
        }
    }
}

fn matrix_tex(env: &str, rows: &[Vec<Node>]) -> String {
    let body: Vec<String> = rows
        .iter()
        .map(|r| r.iter().map(tex).collect::<Vec<_>>().join(" & "))
        .collect();
    format!("\\begin{{{env}}} {} \\end{{{env}}}", body.join(" \\\\ "))
}

fn call_tex(func: &str, args: &[Node], kwargs: &[(String, Node)]) -> String {
    if kwargs.is_empty() {
        match (func, args) {
            ("sqrt", [a]) => return format!("\\sqrt{{{}}}", tex(a)),
            ("abs", [a]) => return format!("\\left|{}\\right|", tex(a)),
            ("conj", [a]) => return format!("\\overline{{{}}}", tex(a)),
            ("floor", [a]) => return format!("\\left\\lfloor {}\\right\\rfloor", tex(a)),
            ("ceil", [a]) => return format!("\\left\\lceil {}\\right\\rceil", tex(a)),
            ("norm", [a]) => return format!("\\left\\lVert {}\\right\\rVert", tex(a)),
            ("mod", [a, b]) => return format!("{} \\bmod {}", wrap(a, 4), wrap(b, 4)),
            ("GF", [a]) => return format!("\\mathbb{{F}}_{{{}}}", tex(a)),
            ("Zmod", [a]) => return format!("\\mathbb{{Z}}/{}\\mathbb{{Z}}", wrap(a, 10)),
            ("det", [m]) if matches!(m.expr, Expr::Matrix(_)) => {
                if let Expr::Matrix(rows) = &m.expr {
                    return matrix_tex("vmatrix", rows);
                }
            }
            ("d", [f, x]) => return format!("\\frac{{d}}{{d{}}}{}", wrap(x, 10), paren(&tex(f))),
            _ => {}
        }
    }
    let mut parts: Vec<String> = args.iter().map(tex).collect();
    parts.extend(
        kwargs
            .iter()
            .map(|(k, v)| format!("\\mathrm{{{k}}}={}", tex(v))),
    );
    format!("{}{}", fn_name_tex(func), paren(&parts.join(", ")))
}
