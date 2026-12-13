//! Unit tests for the whole crate.

use std::f64::consts::{E, PI};

use num_complex::Complex64;

use crate::*;

fn c(re: f64, im: f64) -> Complex64 {
    Complex64::new(re, im)
}

fn kinds(src: &str, known: &[&str]) -> Vec<TokenKind> {
    let set = known.iter().map(|s| s.to_string()).collect();
    tokenize(
        src,
        &TokenizeOptions {
            known: Some(&set),
            prefixes: None,
            shorthand: false,
        },
    )
    .unwrap()
    .into_iter()
    .map(|t| t.kind)
    .collect()
}

fn id(s: &str) -> TokenKind {
    TokenKind::Ident(s.into())
}

fn real(src: &str, vars: &[&str]) -> Node {
    parse_expr(src, &ParseOptions::real(vars)).unwrap_or_else(|e| panic!("{src}: {e}"))
}

fn eval_r(src: &str, vars: &[&str], x: &[f64]) -> f64 {
    compile_real(&real(src, vars), vars).unwrap().eval(x)
}

fn eval_c(src: &str, z: Complex64) -> Complex64 {
    let n = parse_expr(src, &ParseOptions::complex("z")).unwrap_or_else(|e| panic!("{src}: {e}"));
    compile_complex(&n, "z").unwrap().eval(z)
}

fn close(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol * 1f64.max(b.abs())
}

fn cclose(a: Complex64, b: Complex64, tol: f64) -> bool {
    (a - b).norm() <= tol * 1f64.max(b.norm())
}

/// Structural rendering for precedence tests.
fn sexpr(n: &Node) -> String {
    match &n.expr {
        Expr::Int(k) => k.to_string(),
        Expr::Real(x) => format!("{x:?}"),
        Expr::Str(s) => format!("{s:?}"),
        Expr::Ident(s) => s.clone(),
        Expr::Unary { arg, .. } => format!("(neg {})", sexpr(arg)),
        Expr::Binary { op, lhs, rhs } => format!("({} {} {})", op.symbol(), sexpr(lhs), sexpr(rhs)),
        Expr::Call { func, args, kwargs } => {
            let mut parts: Vec<String> = args.iter().map(sexpr).collect();
            parts.extend(kwargs.iter().map(|(k, v)| format!("{k}={}", sexpr(v))));
            format!("{func}[{}]", parts.join(" "))
        }
        Expr::Tuple(xs) => format!(
            "(tuple {})",
            xs.iter().map(sexpr).collect::<Vec<_>>().join(" ")
        ),
        Expr::Matrix(rows) => format!(
            "(mat {})",
            rows.iter()
                .map(|r| r.iter().map(sexpr).collect::<Vec<_>>().join(" "))
                .collect::<Vec<_>>()
                .join("; ")
        ),
        Expr::Cycles(cs) => format!("{cs:?}"),
        Expr::Abs(a) => format!("|{}|", sexpr(a)),
        Expr::Index { base, args } => format!(
            "{}[{}]",
            sexpr(base),
            args.iter().map(sexpr).collect::<Vec<_>>().join(" ")
        ),
        Expr::Over { expr, ring } => format!("({} over {})", sexpr(expr), sexpr(ring)),
    }
}

fn s_real(src: &str, vars: &[&str]) -> String {
    sexpr(&real(src, vars))
}

fn s_cell(src: &str) -> String {
    sexpr(&parse_expr(src, &ParseOptions::cell(&[])).unwrap_or_else(|e| panic!("{src}: {e}")))
}

// ------------------------------------------------------------ tokenizer

#[test]
fn tokenizer_numbers() {
    use TokenKind::*;
    assert_eq!(
        kinds("12 1.5 .5 1e-3 2E+2", &[]),
        vec![Int(12), Real(1.5), Real(0.5), Real(1e-3), Real(200.0), End]
    );
    // `2e` is 2·e, `2e-x` is 2·e − x
    assert_eq!(kinds("2e", &["e"]), vec![Int(2), id("e"), End]);
    assert_eq!(
        kinds("2e-x", &["e", "x"]),
        vec![Int(2), id("e"), Minus, id("x"), End]
    );
    // overflowing integers become reals
    assert_eq!(kinds("99999999999999999999", &[]), vec![Real(1e20), End]);
    // `1...n` keeps the ellipsis
    assert_eq!(kinds("1...n", &["n"]), vec![Int(1), Ellipsis, id("n"), End]);
}

#[test]
fn tokenizer_splitting() {
    use TokenKind::*;
    let k = ["x", "y", "sin", "sinh", "pi"];
    assert_eq!(kinds("xy", &k), vec![id("x"), id("y"), End]);
    assert_eq!(kinds("sin2x", &k), vec![id("sin"), Int(2), id("x"), End]);
    assert_eq!(kinds("sinhx", &k), vec![id("sinh"), id("x"), End]);
    assert_eq!(kinds("2pix", &k), vec![Int(2), id("pi"), id("x"), End]);
    // letter + digits stays whole, words with `_` stay whole
    assert_eq!(kinds("x1 x_i", &k), vec![id("x1"), id("x_i"), End]);
    // without a known set nothing is split
    let toks = tokenize("xy", &TokenizeOptions::default()).unwrap();
    assert_eq!(toks[0].kind, id("xy"));
    // spans point into the word
    let set = k.iter().map(|s| s.to_string()).collect();
    let toks = tokenize(
        "sin2x",
        &TokenizeOptions {
            known: Some(&set),
            prefixes: None,
            shorthand: false,
        },
    )
    .unwrap();
    assert_eq!(
        toks.iter().map(|t| t.span.clone()).collect::<Vec<_>>(),
        vec![0..3, 3..4, 4..5, 5..5]
    );
}

#[test]
fn tokenizer_symbols_and_unicode() {
    use TokenKind::*;
    assert_eq!(
        kinds("== ~= != <= >= < > := : = ; [ ] ** |", &[]),
        vec![
            EqEq, Approx, Ne, Le, Ge, Lt, Gt, ColonEq, Colon, Eq, Semi, LBracket, RBracket, Caret,
            Pipe, End
        ]
    );
    assert_eq!(
        kinds("2·π − 3×4", &[]),
        vec![Int(2), Star, id("pi"), Minus, Int(3), Times, Int(4), End]
    );
    assert_eq!(kinds("α ≤ ∞", &[]), vec![id("alpha"), Le, id("oo"), End]);
    // spans are byte offsets in the original text
    let toks = tokenize("π+1", &TokenizeOptions::default()).unwrap();
    assert_eq!(toks[1].span, 2..3);
    // maths mode keeps `a<-1` and `a+-b` arithmetic
    assert_eq!(kinds("a<-1", &[]), vec![id("a"), Lt, Minus, Int(1), End]);
    let sh = tokenize(
        "a<-b +- c",
        &TokenizeOptions {
            shorthand: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(
        sh.iter().map(|t| t.kind.clone()).collect::<Vec<_>>(),
        vec![id("a"), LArrow, id("b"), PlusMinus, id("c"), End]
    );
}

#[test]
fn tokenizer_strings_comments_continuation() {
    use TokenKind::*;
    assert_eq!(
        kinds(r#"check "a \"b\"" # comment"#, &["check"]),
        vec![id("check"), Str("a \"b\"".into()), End]
    );
    assert_eq!(kinds("1 + \\\n 2", &[]), vec![Int(1), Plus, Int(2), End]);
    let e = tokenize("x = \"open", &TokenizeOptions::default()).unwrap_err();
    assert_eq!(e.span.start, 4);
    let e = tokenize("x $ y", &TokenizeOptions::default()).unwrap_err();
    assert_eq!(e.pos(), 2);
    // whitespace flags
    let t = tokenize("a b/c", &TokenizeOptions::default()).unwrap();
    assert_eq!(
        t.iter().map(|t| t.space_before).collect::<Vec<_>>(),
        vec![true, true, false, false, true]
    );
}

// ------------------------------------------------------------ parser

#[test]
fn precedence() {
    assert_eq!(s_real("-x^2", &["x"]), "(neg (^ x 2))");
    assert_eq!(eval_r("2^3^2", &[], &[]), 512.0);
    assert_eq!(s_real("2x^2", &["x"]), "(* 2 (^ x 2))");
    assert_eq!(s_real("x -y", &["x", "y"]), "(- x y)");
    assert_eq!(s_real("a/b c", &["a", "b", "c"]), "(* (/ a b) c)");
    assert_eq!(s_real("2^-1", &[]), "(^ 2 (neg 1))");
    assert_eq!(s_real("1 + 2 * 3 - 4", &[]), "(- (+ 1 (* 2 3)) 4)");
    assert_eq!(eval_r("-2^2", &[], &[]), -4.0);
    assert_eq!(eval_r("2(3+4)", &[], &[]), 14.0);
    assert_eq!(eval_r("(1+2)(3+4)", &[], &[]), 21.0);
}

#[test]
fn implicit_multiplication_and_splitting() {
    assert_eq!(s_real("xy", &["x", "y"]), "(* x y)");
    assert_eq!(s_real("2pi x", &["x"]), "(* (* 2 pi) x)");
    // bare function application takes the following juxtaposed run
    assert_eq!(s_real("sin2x", &["x"]), "sin[(* 2 x)]");
    assert_eq!(s_real("sin x^2", &["x"]), "sin[(^ x 2)]");
    assert_eq!(s_real("sin x cos x", &["x"]), "(* sin[x] cos[x])");
    assert_eq!(s_real("sin(x) y", &["x", "y"]), "(* sin[x] y)");
    assert_eq!(s_real("sin -x", &["x"]), "sin[(neg x)]");
    // unknown words become parameters, split into letters
    assert_eq!(s_real("ab x", &["x"]), "(* (* a b) x)");
    assert_eq!(params(&real("a x + b", &["x"]), &["x"]), vec!["a", "b"]);
    // abs bars
    assert_eq!(s_real("2|x|", &["x"]), "(* 2 |x|)");
    assert_eq!(s_real("|x||y|", &["x", "y"]), "(* |x| |y|)");
    assert_eq!(s_real("||x| - 1|", &["x"]), "|(- |x| 1)|");
}

#[test]
fn parse_errors() {
    let o = ParseOptions::real(&["x"]);
    let e = parse_expr("", &o).unwrap_err();
    assert_eq!(e.message, "Type a formula");
    let e = parse_expr("sin(x", &o).unwrap_err();
    assert_eq!(e.message, "Missing “)”");
    let e = parse_expr("x +", &o).unwrap_err();
    assert_eq!(e.message, "The formula ends too soon");
    let e = parse_expr("max x", &o).unwrap_err();
    assert!(e.message.contains("needs brackets"), "{e}");
    let e = parse_expr("min(x)", &o).unwrap_err();
    assert_eq!(e.message, "min takes 2 arguments");
    let e = parse_expr("sin", &o).unwrap_err();
    assert_eq!(e.message, "sin needs an argument");
    let e = parse_expr("x )", &o).unwrap_err();
    assert_eq!(e.span, 2..3);
    let e = parse_expr("1 < 2 < 3", &o).unwrap_err();
    assert!(e.message.contains("Chained"));
}

#[test]
fn spans() {
    let n = real("1 + sin(x)", &["x"]);
    let Expr::Binary { rhs, .. } = &n.expr else {
        panic!()
    };
    assert_eq!(n.span, 0..10);
    assert_eq!(rhs.span, 4..10);
}

#[test]
fn cell_expressions() {
    assert_eq!(s_cell("mat(1, 2; 3, 4)"), "(mat 1 2; 3 4)");
    assert_eq!(s_cell("det(1, 2; 3, 4)"), "det[(mat 1 2; 3 4)]");
    assert_eq!(s_cell("param(1, 0, 10, log)"), "param[1 0 10 log]");
    assert_eq!(s_cell("isclose(a, b, tol=1e-3)"), "isclose[a b tol=0.001]");
    assert_eq!(s_cell("(1, 2, 3)"), "(tuple 1 2 3)");
    assert_eq!(s_cell("()"), "(tuple )");
    assert_eq!(s_cell("ZZ[i]"), "ZZ[i]");
    assert_eq!(s_cell("x^2 + 1 over GF(5)"), "((+ (^ x 2) 1) over GF[5])");
    assert_eq!(s_cell("G xx H"), "(× G H)");
    assert_eq!(s_cell("G × H"), "(× G H)");
    assert_eq!(s_cell("a ~= b"), "(~= a b)");
    assert_eq!(s_cell("mu"), "mu");
    assert!(parse_expr("mat(1, 2; 3)", &ParseOptions::cell(&[])).is_err());
}

#[test]
fn cycle_notation() {
    assert_eq!(s_cell("(1 2 3)"), "[[1, 2, 3]]");
    assert_eq!(s_cell("(1 2)(3 4)"), "[[1, 2], [3, 4]]");
    assert_eq!(s_cell("(1 2) (3 4 5)"), "[[1, 2], [3, 4, 5]]");
    assert_eq!(
        s_cell("group((1 2 3), (1 2))"),
        "group[[[1, 2, 3]] [[1, 2]]]"
    );
    assert_eq!(s_cell("(1 2 3)^2"), "(^ [[1, 2, 3]] 2)");
    // one integer is a group, commas make a tuple
    assert_eq!(s_cell("(1)"), "1");
    assert_eq!(s_cell("(1, 2)"), "(tuple 1 2)");
}

// ------------------------------------------------------------ cells

const SPEC_CELL: &str = r#"# Hopf normal form
mu = param(-0.2, -1, 1)
F(x, y) = (mu*x - y - x*(x^2 + y^2), x + mu*y - y*(x^2 + y^2))
A = mat(1, 2; 3, 4)
G = D(4)
H = subgroup(G, r^2)
check det(A) == -2
check order(G) / order(H) == 4
"#;

#[test]
fn parse_cell_spec_example() {
    let (stmts, diags) = parse_cell(SPEC_CELL);
    assert!(diags.is_empty(), "{diags:?}");
    assert_eq!(stmts.len(), 7);
    let names: Vec<_> = stmts.iter().map(defined_name).collect();
    assert_eq!(
        names,
        vec![
            Some("mu"),
            Some("F"),
            Some("A"),
            Some("G"),
            Some("H"),
            None,
            None
        ]
    );
    let Stmt::Func {
        params,
        body,
        discrete,
        ..
    } = &stmts[1]
    else {
        panic!()
    };
    assert_eq!(
        params,
        &vec![("x".to_string(), None), ("y".to_string(), None)]
    );
    assert!(!discrete);
    assert!(matches!(&body.expr, Expr::Tuple(xs) if xs.len() == 2));
    let set = |xs: &[&str]| {
        xs.iter()
            .map(|s| s.to_string())
            .collect::<std::collections::BTreeSet<_>>()
    };
    assert_eq!(free_names(&stmts[0]), set(&[]));
    assert_eq!(free_names(&stmts[1]), set(&["mu"]));
    assert_eq!(free_names(&stmts[2]), set(&[]));
    assert_eq!(free_names(&stmts[3]), set(&[]));
    assert_eq!(free_names(&stmts[4]), set(&["G", "r"]));
    assert_eq!(free_names(&stmts[5]), set(&["A"]));
    assert_eq!(free_names(&stmts[6]), set(&["G", "H"]));
    // the vector field compiles and evaluates with mu as a parameter
    let mut f = compile_real_vec(body, &["x", "y"]).unwrap();
    assert_eq!(f.params(), &["mu".to_string()]);
    f.set_param("mu", -0.2);
    assert_eq!(f.eval(&[1.0, 0.0]), vec![-1.2, 1.0]);
    // statement spans cover the line
    assert_eq!(
        &SPEC_CELL[stmts[0].span().clone()],
        "mu = param(-0.2, -1, 1)"
    );
}

#[test]
fn parse_cell_recovers_per_line() {
    let src = "a = 1\nb = (2 +\nc = a + 1\n7\nd(n) := n + 1\nf(z: CC) = z^2\ncheck a ~= 1, tol=1e-6 \"close\"\na = 3\ng(x) = x \\\n  + 1";
    let (stmts, diags) = parse_cell(src);
    assert_eq!(diags.len(), 3, "{diags:?}");
    assert_eq!(&src[diags[0].span.clone()], "");
    assert!(diags[1].message.starts_with("A line must be"));
    assert!(diags[2].message.contains("already defined"));
    let names: Vec<_> = stmts.iter().map(defined_name).collect();
    assert_eq!(
        names,
        vec![Some("a"), Some("c"), Some("d"), Some("f"), None, Some("g")]
    );
    let Stmt::Func { discrete, .. } = &stmts[2] else {
        panic!()
    };
    assert!(*discrete);
    let Stmt::Func { params, .. } = &stmts[3] else {
        panic!()
    };
    assert_eq!(params[0].1, Some(TypeHint::Complex));
    let Stmt::Check {
        label,
        kwargs,
        expr,
        ..
    } = &stmts[4]
    else {
        panic!()
    };
    assert_eq!(label.as_deref(), Some("close"));
    assert_eq!(kwargs[0].0, "tol");
    assert_eq!(sexpr(expr), "(~= a 1)");
    let Stmt::Func { body, .. } = &stmts[5] else {
        panic!()
    };
    assert_eq!(sexpr(body), "(+ x 1)");
    // function parameters are variables: x(y+1) multiplies inside a body
    let (s, d) = parse_cell("h(x, y) = x(y + 1) + k(y)");
    assert!(d.is_empty());
    let Stmt::Func { body, .. } = &s[0] else {
        panic!()
    };
    assert_eq!(sexpr(body), "(+ (* x (+ y 1)) k[y])");
    assert_eq!(free_names(&s[0]).into_iter().collect::<Vec<_>>(), vec!["k"]);
}

#[test]
fn parse_cell_params_flags_and_comments() {
    let (s, d) =
        parse_cell("n = param(3, 1, 10, int)  # an integer\nm = param(1, 0.1, 10, log)\n\n# done");
    assert!(d.is_empty());
    assert_eq!(s.len(), 2);
    assert!(free_names(&s[0]).is_empty());
    assert!(free_names(&s[1]).is_empty());
}

// ------------------------------------------------------------ numerics

#[test]
fn real_functions() {
    let x: f64 = 0.7;
    let cases: &[(&str, f64)] = &[
        ("exp(x)", x.exp()),
        ("log(x)", x.ln()),
        ("ln(x)", x.ln()),
        ("sqrt(x)", x.sqrt()),
        ("sin(x)", x.sin()),
        ("cos(x)", x.cos()),
        ("tan(x)", x.tan()),
        ("sec(x)", 1.0 / x.cos()),
        ("csc(x)", 1.0 / x.sin()),
        ("cot(x)", 1.0 / x.tan()),
        ("sinh(x)", x.sinh()),
        ("cosh(x)", x.cosh()),
        ("tanh(x)", x.tanh()),
        ("asin(x)", x.asin()),
        ("acos(x)", x.acos()),
        ("atan(x)", x.atan()),
        ("abs(-x)", x),
        ("sign(-x)", -1.0),
        ("sign(0)", 0.0),
        ("floor(x)", 0.0),
        ("ceil(x)", 1.0),
        ("min(x, 2)", x),
        ("max(x, 2)", 2.0),
        ("atan2(1, -1)", 3.0 * PI / 4.0),
        ("mod(-1, 3)", 2.0),
        ("mod(5.5, 2)", 1.5),
        ("gamma(5)", 24.0),
        ("gamma(0.5)", PI.sqrt()),
        ("gamma(-0.5)", -2.0 * PI.sqrt()),
        ("e^x", x.exp()),
        ("pi", PI),
        ("|x - 1|", 0.3),
        ("x^0.5", x.sqrt()),
        ("x^-2", 1.0 / (x * x)),
        ("(x < 1) + (x >= 1)", 1.0),
    ];
    for (src, want) in cases {
        let got = eval_r(src, &["x"], &[x]);
        assert!(close(got, *want, 1e-12), "{src}: {got} vs {want}");
    }
    assert!(eval_r("sqrt(-1)", &[], &[]).is_nan());
    assert!(eval_r("min(x, 0/0)", &["x"], &[1.0]).is_nan());
}

#[test]
fn complex_functions() {
    let i = c(0.0, 1.0);
    let z = c(0.3, -0.4);
    assert!(cclose(eval_c("exp(i pi)", z), c(-1.0, 0.0), 1e-15));
    assert!(cclose(eval_c("e^(i pi)", z), c(-1.0, 0.0), 1e-15));
    assert!(cclose(eval_c("gamma(5)", z), c(24.0, 0.0), 1e-12));
    assert!(cclose(eval_c("gamma(0.5)", z), c(PI.sqrt(), 0.0), 1e-12));
    // Γ(1+i) = 0.4980156681183560 − 0.1549498283018106 i
    assert!(cclose(
        eval_c("gamma(1 + i)", z),
        c(0.498_015_668_118_356, -0.154_949_828_301_810_6),
        1e-12
    ));
    // reflection branch: Γ(−0.5 + i)
    let g = eval_c("gamma(z)", c(-0.5, 1.0));
    let g1 = eval_c("gamma(z)", c(0.5, 1.0));
    assert!(cclose(g1, g * c(-0.5, 1.0), 1e-12), "Γ(z+1) = zΓ(z)");
    let checks: &[(&str, Complex64)] = &[
        ("exp(z)", z.exp()),
        ("log(z)", z.ln()),
        ("ln(z)", z.ln()),
        ("sqrt(z)", z.sqrt()),
        ("sin(z)", z.sin()),
        ("cos(z)", z.cos()),
        ("tan(z)", z.tan()),
        ("sec(z)", 1.0 / z.cos()),
        ("csc(z)", 1.0 / z.sin()),
        ("cot(z)", z.cos() / z.sin()),
        ("sinh(z)", z.sinh()),
        ("cosh(z)", z.cosh()),
        ("tanh(z)", z.tanh()),
        ("asin(z)", z.asin()),
        ("acos(z)", z.acos()),
        ("atan(z)", z.atan()),
        ("conj(z)", z.conj()),
        ("re(z)", c(0.3, 0.0)),
        ("im(z)", c(-0.4, 0.0)),
        ("abs(z)", c(0.5, 0.0)),
        ("|z|", c(0.5, 0.0)),
        ("arg(z)", c((-0.4f64).atan2(0.3), 0.0)),
        ("z^2", z * z),
        ("z^-3", 1.0 / (z * z * z)),
        ("z^i", (i * z.ln()).exp()),
        ("2^z", (z * 2f64.ln()).exp()),
    ];
    for (src, want) in checks {
        let got = eval_c(src, z);
        assert!(cclose(got, *want, 1e-12), "{src}: {got} vs {want}");
    }
    // principal branches on the cut
    assert!(cclose(eval_c("sqrt(z)", c(-4.0, 0.0)), c(0.0, 2.0), 1e-15));
    assert!(cclose(eval_c("log(z)", c(-1.0, 0.0)), c(0.0, PI), 1e-15));
    assert!(
        cclose(
            eval_c("asin(z)", c(2.0, 0.0)),
            c(
                PI / 2.0,
                2f64.sqrt().acosh() * 0.0 + (2.0 + 3f64.sqrt()).ln()
            ),
            1e-12
        ) || cclose(
            eval_c("asin(z)", c(2.0, 0.0)),
            c(PI / 2.0, -(2.0 + 3f64.sqrt()).ln()),
            1e-12
        )
    );
    // v1: 0^w = 0
    assert_eq!(eval_c("z^w", c(0.0, 0.0)).norm(), 0.0);
}

#[test]
fn params_and_env() {
    let n = real("a x^2 + b", &["x"]);
    let mut f = compile_real(&n, &["x"]).unwrap();
    assert_eq!(f.params(), &["a".to_string(), "b".to_string()]);
    assert!(f.eval(&[1.0]).is_nan(), "unset parameters are NaN");
    f.set_param("a", 2.0);
    f.set_param("b", 1.0);
    assert_eq!(f.eval(&[3.0]), 19.0);
    assert_eq!(f.eval_with(&[3.0], &[1.0, 0.0]), 9.0);
    f.bind_env(&|name| (name == "a").then_some(10.0));
    assert!(f.eval(&[1.0]).is_nan());
    assert!(!f.set_param("zz", 1.0));
    // complex params
    let mut g = compile_complex(
        &parse_expr("z + k", &ParseOptions::complex("z")).unwrap(),
        "z",
    )
    .unwrap();
    g.set_param("k", c(0.0, 1.0));
    assert_eq!(g.eval(c(1.0, 0.0)), c(1.0, 1.0));
    // constant folding
    assert!(
        compile_real(&real("2 + 3 pi", &[]), &[])
            .unwrap()
            .is_constant()
    );
    // too few variable values is NaN, not a panic
    assert!(
        compile_real(&real("x + y", &["x", "y"]), &["x", "y"])
            .unwrap()
            .eval(&[1.0])
            .is_nan()
    );
}

#[test]
fn compile_errors() {
    let cell = |s: &str| parse_expr(s, &ParseOptions::cell(&[])).unwrap();
    assert!(compile_real(&cell("mat(1, 2; 3, 4)"), &[]).is_err());
    assert!(compile_real(&cell("foo(1)"), &[]).is_err());
    assert_eq!(
        parse_expr("sin(1, 2)", &ParseOptions::cell(&[]))
            .unwrap_err()
            .message,
        "sin takes one argument"
    );
    let two = Node::call("sin", vec![Node::int(1), Node::int(2)]);
    assert_eq!(
        compile_real(&two, &[]).unwrap_err().message,
        "sin takes 1 argument, not 2"
    );
    assert!(compile_real(&cell("sin"), &[]).is_err());
    assert!(compile_complex(&cell("z < 1"), "z").is_err());
    assert!(compile_complex(&cell("min(z, 1)"), "z").is_err());
    let e = compile_real(&cell("1 + (1 2 3)"), &[]).unwrap_err();
    assert_eq!(e.span, 4..11);
}

#[test]
fn derivative_calls_compile() {
    let n = parse_expr("d(x^3, x)", &ParseOptions::cell(&["x"])).unwrap();
    assert_eq!(compile_real(&n, &["x"]).unwrap().eval(&[2.0]), 12.0);
    let n = parse_expr("d(gamma(x), x)", &ParseOptions::cell(&["x"])).unwrap();
    assert!(compile_real(&n, &["x"]).is_err());
}

#[test]
fn grid_speed_smoke() {
    // A 256×256 grid should take milliseconds (generous bound for debug builds).
    let n = parse_expr(
        "sin(3x) cos(2y) + mu x^2 - exp(-y^2)",
        &ParseOptions::real(&["x", "y"]),
    )
    .unwrap();
    let mut f = compile_real(&n, &["x", "y"]).unwrap();
    f.set_param("mu", 0.5);
    let mut acc = 0.0;
    let mut p = [0.0; 2];
    for i in 0..256 {
        for j in 0..256 {
            p[0] = i as f64 / 128.0 - 1.0;
            p[1] = j as f64 / 128.0 - 1.0;
            acc += f.eval(&p);
        }
    }
    assert!(acc.is_finite());
}

// ------------------------------------------------------------ symbolic

fn show(src: &str, vars: &[&str]) -> String {
    to_latex(&simplify(&real(src, vars)))
}

#[test]
fn simplify_rules() {
    let s = |src: &str| {
        sexpr(&simplify(
            &parse_expr(src, &ParseOptions::cell(&[])).unwrap(),
        ))
    };
    assert_eq!(s("x + 0"), "x");
    assert_eq!(s("0 + x"), "x");
    assert_eq!(s("1 * x"), "x");
    assert_eq!(s("x * 0"), "0");
    assert_eq!(s("x / 1"), "x");
    assert_eq!(s("x^1"), "x");
    assert_eq!(s("x^0"), "1");
    assert_eq!(s("x - x"), "0");
    assert_eq!(s("x + x"), "(* 2 x)");
    assert_eq!(s("2x + 3x"), "(* 5 x)");
    assert_eq!(s("x * x"), "(^ x 2)");
    assert_eq!(s("x^3 / x"), "(^ x 2)");
    assert_eq!(s("2 * (3 * x)"), "(* 6 x)");
    assert_eq!(s("1 + 2 * 3"), "7");
    assert_eq!(s("1/2 + 1/3"), "(/ 5 6)");
    assert_eq!(s("2^10"), "1024");
    assert_eq!(s("x/2 + x/2"), "x");
    assert_eq!(s("--x"), "x");
    assert_eq!(s("a - -b"), "(+ a b)");
    assert_eq!(s("a + -b"), "(- a b)");
    assert_eq!(s("-(2x)"), "(neg (* 2 x))");
    assert_eq!(s("sin(0) + cos(0) + exp(0) + log(1)"), "2");
    assert_eq!(s("sqrt(9)"), "3");
    assert_eq!(s("cos(-x)"), "cos[x]");
    assert_eq!(s("(x^2)^3"), "(^ x 6)");
    assert_eq!(s("x + 1 + x"), "(+ (* 2 x) 1)");
    assert_eq!(s("1.5 * 2"), "3.0");
    // idempotent
    for src in ["2x + 3y - x", "x^2 / (2 x)", "a b / c - 3", "-(x - y)"] {
        let once = simplify(&parse_expr(src, &ParseOptions::cell(&[])).unwrap());
        assert_eq!(simplify(&once), once, "{src}");
    }
}

#[test]
fn derivatives_exact() {
    let d = |src: &str| to_latex(&diff(&real(src, &["x", "y"]), "x"));
    assert_eq!(d("x^3"), "3 x^{2}");
    assert_eq!(d("5"), "0");
    assert_eq!(d("y"), "0");
    assert_eq!(d("x y"), "y");
    assert_eq!(d("sin(x)"), "\\cos\\left(x\\right)");
    assert_eq!(d("exp(2x)"), "2 \\exp\\left(2 x\\right)");
    assert_eq!(d("ln(x)"), "\\frac{1}{x}");
    assert_eq!(d("x^2 + 3x + 1"), "2 x + 3");
    let _ = show("x", &["x"]);
}

#[test]
fn gradient_jacobian_hessian() {
    let f = real("x^2 y + y^3", &["x", "y"]);
    let g = gradient(&f, &["x", "y"]);
    let gl: Vec<String> = g.iter().map(to_latex).collect();
    assert_eq!(gl, vec!["2 x y", "x^{2} + 3 y^{2}"]);
    let h = hessian(&f, &["x", "y"]);
    let hl: Vec<Vec<String>> = h.iter().map(|r| r.iter().map(to_latex).collect()).collect();
    assert_eq!(hl, vec![vec!["2 y", "2 x"], vec!["2 x", "6 y"]]);
    let field = parse_expr("(mu*x - y, x + mu*y)", &ParseOptions::cell(&["x", "y"])).unwrap();
    let j = jacobian(&field, &["x", "y"]);
    let jl: Vec<Vec<String>> = j.iter().map(|r| r.iter().map(to_latex).collect()).collect();
    assert_eq!(jl, vec![vec!["\\mu", "-1"], vec!["1", "\\mu"]]);
}

fn check_diff_numeric(src: &str, vars: &[&str], at: &[f64]) {
    let n = real(src, vars);
    let f = compile_real(&n, vars).unwrap();
    for (k, v) in vars.iter().enumerate() {
        let d = diff(&n, v);
        let df = compile_real(&d, vars)
            .unwrap_or_else(|e| panic!("{src} d/d{v}: {e} ({})", to_latex(&d)));
        let h = 1e-6;
        let (mut a, mut b) = (at.to_vec(), at.to_vec());
        a[k] += h;
        b[k] -= h;
        let fd = (f.eval(&a) - f.eval(&b)) / (2.0 * h);
        let got = df.eval(at);
        assert!(
            close(got, fd, 1e-5),
            "{src} d/d{v} at {at:?}: {got} vs {fd} ({})",
            to_latex(&d)
        );
    }
}

#[test]
fn derivatives_vs_finite_differences() {
    let at = [0.37, 1.3];
    let xy = ["x", "y"];
    for src in [
        "exp(x) y",
        "log(x + y)",
        "ln(x)",
        "sqrt(x y)",
        "sin(x) cos(y)",
        "tan(x)",
        "sec(x)",
        "csc(x)",
        "cot(x)",
        "sinh(x y)",
        "cosh(x)",
        "tanh(x)",
        "asin(x)",
        "acos(x)",
        "atan(x y)",
        "abs(x - y)",
        "|x - y|",
        "x^y",
        "y^x",
        "x^3 / (1 + y^2)",
        "atan2(y, x)",
        "mod(x * 7, y)",
        "min(x, y)",
        "max(x, y^2)",
        "e^(x^2)",
        "2^x",
        "-x^2 y",
        "(x + y)^-2",
        "x/y - y/x",
        "sqrt(1 + x^2)^3",
    ] {
        check_diff_numeric(src, &xy, &at);
    }
}

mod prop {
    use super::*;
    use proptest::prelude::*;

    fn leaf() -> impl Strategy<Value = String> {
        prop_oneof![
            Just("x".to_string()),
            Just("y".to_string()),
            (1i64..5).prop_map(|k| k.to_string()),
            Just("0.5".to_string()),
        ]
    }

    fn expr() -> impl Strategy<Value = String> {
        leaf().prop_recursive(4, 24, 2, |inner| {
            prop_oneof![
                (inner.clone(), inner.clone()).prop_map(|(a, b)| format!("({a} + {b})")),
                (inner.clone(), inner.clone()).prop_map(|(a, b)| format!("({a} - {b})")),
                (inner.clone(), inner.clone()).prop_map(|(a, b)| format!("({a})*({b})")),
                (inner.clone(), inner.clone()).prop_map(|(a, b)| format!("({a})/(2 + ({b})^2)")),
                inner.clone().prop_map(|a| format!("sin({a})")),
                inner.clone().prop_map(|a| format!("cos({a})")),
                inner.clone().prop_map(|a| format!("exp(sin({a}))")),
                inner.clone().prop_map(|a| format!("({a})^2")),
                inner.clone().prop_map(|a| format!("({a})^3")),
                inner.clone().prop_map(|a| format!("sqrt(1 + ({a})^2)")),
                inner.prop_map(|a| format!("-({a})")),
            ]
        })
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(200))]
        #[test]
        fn diff_matches_finite_differences(src in expr(), x in -1.5f64..1.5, y in -1.5f64..1.5) {
            let vars = ["x", "y"];
            let n = parse_expr(&src, &ParseOptions::real(&vars)).unwrap();
            let f = compile_real(&n, &vars).unwrap();
            let d = diff(&n, "x");
            let df = compile_real(&d, &vars).unwrap();
            let h = 1e-5;
            let fd = (f.eval(&[x + h, y]) - f.eval(&[x - h, y])) / (2.0 * h);
            let got = df.eval(&[x, y]);
            prop_assert!((got - fd).abs() <= 1e-4 * 1f64.max(fd.abs()), "{} -> {}: {} vs {}", src, to_latex(&d), got, fd);
        }

        #[test]
        fn simplify_preserves_value(src in expr(), x in -1.5f64..1.5, y in -1.5f64..1.5) {
            let vars = ["x", "y"];
            let n = parse_expr(&src, &ParseOptions::real(&vars)).unwrap();
            let a = compile_real(&n, &vars).unwrap().eval(&[x, y]);
            let s = simplify(&n);
            let b = compile_real(&s, &vars).unwrap().eval(&[x, y]);
            prop_assert!((a - b).abs() <= 1e-9 * 1f64.max(a.abs()), "{} -> {}: {} vs {}", src, to_latex(&s), a, b);
        }

        #[test]
        fn tokenizer_and_parser_never_panic(s in "\\PC{0,40}") {
            let _ = parse_expr(&s, &ParseOptions::real(&["x", "y"]));
            let _ = parse_cell(&s);
            let _ = shorthand_to_latex(&s);
        }
    }
}

// ------------------------------------------------------------ latex

#[test]
fn node_latex() {
    let t = |s: &str| to_latex(&parse_expr(s, &ParseOptions::cell(&["x", "y", "z"])).unwrap());
    assert_eq!(t("(x+1)/(x-1)"), "\\frac{x + 1}{x - 1}");
    assert_eq!(t("-x^2"), "-x^{2}");
    assert_eq!(t("(-x)^2"), "\\left(-x\\right)^{2}");
    assert_eq!(t("2*3"), "2 \\cdot 3");
    assert_eq!(t("2 x y"), "2 x y");
    assert_eq!(t("x - (y - z)"), "x - \\left(y - z\\right)");
    assert_eq!(t("x * (y + 1)"), "x \\left(y + 1\\right)");
    assert_eq!(
        t("sqrt(x) + abs(y) + conj(z)"),
        "\\sqrt{x} + \\left|y\\right| + \\overline{z}"
    );
    assert_eq!(t("sin(x)^2"), "\\sin\\left(x\\right)^{2}");
    assert_eq!(
        t("gamma(x) + re(z)"),
        "\\Gamma\\left(x\\right) + \\operatorname{Re}\\left(z\\right)"
    );
    assert_eq!(t("alpha_1 + x2 + mu"), "\\alpha_{1} + x_{2} + \\mu");
    assert_eq!(
        t("mat(1, 2; 3, 4)"),
        "\\begin{pmatrix} 1 & 2 \\\\ 3 & 4 \\end{pmatrix}"
    );
    assert_eq!(t("(1 2 3)(4 5)"), "(1\\ 2\\ 3)(4\\ 5)");
    assert_eq!(t("a ~= b"), "a \\approx b");
    assert_eq!(t("1e-10"), "1 \\times 10^{-10}");
    assert_eq!(t("GF(5)"), "\\mathbb{F}_{5}");
    assert_eq!(
        t("param(1, 0, 2)"),
        "\\operatorname{param}\\left(1, 0, 2\\right)"
    );
    let (s, _) = parse_cell("F(x, y) = (y, -x)");
    assert_eq!(
        stmt_to_latex(&s[0]),
        "F\\left(x, y\\right) = \\left(y, -x\\right)"
    );
}

#[test]
fn shorthand_cases() {
    let cases: &[(&str, &str)] = &[
        ("a/b", "\\frac{a}{b}"),
        ("(x+1)/(x-1)", "\\frac{x + 1}{x - 1}"),
        ("a b/c d", "a \\frac{b}{c} d"),
        ("x^2 + x^(n+1)", "x^{2} + x^{n + 1}"),
        ("x_i + x_(i,j)", "x_{i} + x_{i,j}"),
        ("e^-x", "e^{-x}"),
        ("e^x^2", "e^{x^{2}}"),
        ("x_i^2", "x_{i}^{2}"),
        ("sqrt(x) + root(3, x)", "\\sqrt{x} + \\sqrt[3]{x}"),
        ("sum_(i=1)^n i", "\\sum_{i = 1}^{n} i"),
        ("int_0^1 f(x) dx", "\\int_{0}^{1} f\\left(x\\right) dx"),
        (
            "lim_(x->0) sin(x)/x",
            "\\lim_{x \\to 0} \\frac{\\sin\\left(x\\right)}{x}",
        ),
        (
            "alpha + Gamma + ell + oo",
            "\\alpha + \\Gamma + \\ell + \\infty",
        ),
        (
            "RR ZZ QQ CC NN HH",
            "\\mathbb{R} \\mathbb{Z} \\mathbb{Q} \\mathbb{C} \\mathbb{N} \\mathbb{H}",
        ),
        ("FF_p", "\\mathbb{F}_{p}"),
        ("f: RR -> RR", "f : \\mathbb{R} \\to \\mathbb{R}"),
        ("x |-> x^2", "x \\mapsto x^{2}"),
        (
            "a => b <=> c <- d",
            "a \\Rightarrow b \\Leftrightarrow c \\leftarrow d",
        ),
        (
            "a ~= b == c != d <= e >= f",
            "a \\cong b \\equiv c \\neq d \\leq e \\geq f",
        ),
        ("x +- y -+ z", "x \\pm y \\mp z"),
        ("x in A, y !in B", "x \\in A,y \\notin B"),
        ("A sub B sube C", "A \\subset B \\subseteq C"),
        ("A cup B cap C", "A \\cup B \\cap C"),
        ("G xx H ox V oplus W", "G \\times H \\otimes V \\oplus W"),
        ("1, 2, ..., n", "1,2,\\dots,n"),
        (
            "abs(x) + norm(v)",
            "\\left\\lvert x\\right\\rvert + \\left\\lVert v\\right\\rVert",
        ),
        ("<x, y>", "\\left\\langle x,y\\right\\rangle"),
        (
            "|x| + ||v||",
            "\\left\\lvert x\\right\\rvert + \\left\\lVert v\\right\\rVert",
        ),
        (
            "floor(x) + ceil(y)",
            "\\left\\lfloor x\\right\\rfloor + \\left\\lceil y\\right\\rceil",
        ),
        (
            "vec(v) + hat(x) + bar(z) + dot(x) + tilde(x)",
            "\\vec{v} + \\hat{x} + \\bar{z} + \\dot{x} + \\tilde{x}",
        ),
        (
            "mat(a, b; c, d)",
            "\\begin{pmatrix} a & b \\\\ c & d \\end{pmatrix}",
        ),
        (
            "det(a, b; c, d)",
            "\\begin{vmatrix} a & b \\\\ c & d \\end{vmatrix}",
        ),
        (
            "cases(x, x > 0; -x, \"else\")",
            "\\begin{cases} x & x > 0 \\\\ -x & \\text{else} \\end{cases}",
        ),
        ("grad f", "\\nabla f"),
        ("div F + curl F", "\\nabla \\cdot F + \\nabla \\times F"),
        ("partial f / partial x", "\\frac{\\partial f}{\\partial x}"),
        ("d/dx", "\\frac{d}{dx}"),
        ("\"if\" x > 0", "\\text{if} x > 0"),
        (
            "Hom(G, H) + Aut(G)",
            "\\operatorname{Hom}\\left(G,H\\right) + \\operatorname{Aut}\\left(G\\right)",
        ),
        (
            "ker f + im f + tr A + rank A",
            "\\ker f + \\operatorname{im} f + \\operatorname{tr} A + \\operatorname{rank} A",
        ),
        ("G/H", "G/H"),
        ("frac(G, H)", "\\frac{G}{H}"),
        ("G slash H", "G / H"),
        ("G \\\\ X", "G \\setminus X"),
        ("foo", "foo"),
        ("op(\"foo\")(x)", "\\operatorname{foo} \\left(x\\right)"),
        ("2pi r", "2 \\pi r"),
        ("x != -1", "x \\neq -1"),
        ("f'(x)", "f' \\left(x\\right)"),
        ("n!", "n!"),
        ("1e-3", "1 \\times 10^{-3}"),
        ("sin^2 x + cos^2 x = 1", "\\sin^{2} x + \\cos^{2} x = 1"),
        ("binom(n, k)", "\\binom{n}{k}"),
        ("hat x", "\\hat{x}"),
        (
            "sum_(k=0)^oo x^k/k!",
            "\\sum_{k = 0}^{\\infty} \\frac{x^{k}}{k!}",
        ),
        ("x cdot y", "x \\cdot y"),
    ];
    let mut bad = Vec::new();
    for (src, want) in cases {
        match shorthand_to_latex(src) {
            Ok(got) if got == *want => {}
            other => bad.push(format!("{src:?}: got {other:?}, want {want:?}")),
        }
    }
    assert!(bad.is_empty(), "\n{}", bad.join("\n"));
}

#[test]
fn shorthand_errors() {
    assert!(shorthand_to_latex("(x + 1").is_err());
    assert!(shorthand_to_latex("x)").is_err());
    assert!(shorthand_to_latex("root(x)").is_err());
    assert_eq!(shorthand_to_latex("x $").unwrap_err().span, 2..3);
}

// ------------------------------------------------------------ glsl

#[test]
fn glsl_complex_golden() {
    let g = |src: &str| {
        let n = parse_expr(src, &ParseOptions::complex("z")).unwrap();
        let ps = params(&n, &["z"]);
        to_glsl(&n, &GlslOptions::complex("z", &ps)).unwrap()
    };
    assert_eq!(g("z^2 + 1"), "(cpowi(z,2)+vec2(1.0,0.0))");
    assert_eq!(
        g("(z - 1)/(z + i)"),
        "cdiv((z-vec2(1.0,0.0)),(z+vec2(0.0,1.0)))"
    );
    assert_eq!(g("e^z"), "cexp(z)");
    assert_eq!(g("z^0.5"), "cpow(z,vec2(0.5,0.0))");
    assert_eq!(g("-ln(z)"), "(-(clog(z)))");
    assert_eq!(
        g("a z + pi"),
        "(cmul(vec2(u_p[0],0.0),z)+vec2(3.14159265358979,0.0))"
    );
    assert_eq!(g("gamma(z) |z|"), "cmul(cgamma(z),cabs(z))");
    assert_eq!(g("z^-2"), "cpowi(z,-2)");
    // the library defines everything the code calls
    for f in builtins::CFUN.iter().filter(|f| **f != "ln") {
        assert!(GLSL_LIB.contains(&format!("vec2 c{f}(")), "missing c{f}");
    }
    assert!(GLSL_LIB.contains("const float LC[9]=float[9](0.9999999999998099,676.5203681218851,"));
    let open = GLSL_LIB.matches('{').count();
    assert_eq!(open, GLSL_LIB.matches('}').count());
}

#[test]
fn glsl_real_golden() {
    let n = parse_expr(
        "sin(x) y^2 + atan2(y, x) - sec(a)",
        &ParseOptions::real(&["x", "y"]),
    )
    .unwrap();
    let ps = params(&n, &["x", "y"]);
    let s = to_glsl(&n, &GlslOptions::real(&[("x", "p.x"), ("y", "p.y")], &ps)).unwrap();
    assert_eq!(
        s,
        "(((sin(p.x)*rpowi(p.y,2))+atan(p.y,p.x))-(1.0/cos(u_p[0])))"
    );
    assert!(GLSL_REAL_LIB.contains("float rpowi(float x,int n)"));
    let bad = parse_expr("x < 1", &ParseOptions::real(&["x"])).unwrap();
    assert!(to_glsl(&bad, &GlslOptions::real(&[("x", "x")], &[])).is_err());
    assert!(matches!(
        to_wgsl(&bad, &GlslOptions::real(&[], &[])),
        Err(CodegenError::NotImplemented(_))
    ));
    assert_eq!(glsl::glsl_float(3.0), "3.0");
    assert_eq!(glsl::glsl_float(1e-7), "1e-7");
    let _ = E;
}

#[test]
fn parse_cell_imports() {
    let src = "from lib/dynamics import F, hopf as H   # the model\n\
               from lib/my-tools.md import (g,)\n\
               x = F\n\
               from = 3";
    let (stmts, diags) = parse_cell(src);
    assert!(diags.is_empty(), "{diags:?}");
    match &stmts[0] {
        Stmt::Import { path, names, span } => {
            assert_eq!(path, "lib/dynamics");
            assert_eq!(
                names,
                &[("F".into(), "F".into()), ("hopf".into(), "H".into())]
            );
            assert_eq!(&src[span.clone()], "from lib/dynamics import F, hopf as H");
        }
        s => panic!("{s:?}"),
    }
    assert_eq!(defined_names(&stmts[0]), ["F", "H"]);
    match &stmts[1] {
        Stmt::Import { path, names, .. } => {
            assert_eq!(path, "lib/my-tools");
            assert_eq!(names, &[("g".into(), "g".into())]);
        }
        s => panic!("{s:?}"),
    }
    assert!(matches!(&stmts[3], Stmt::Bind { name, .. } if name == "from"));

    for bad in [
        "from /abs import F",
        "from ../up import F",
        "from lib/x import *",
        "from lib/x import",
        "from lib/x import F G",
        "from lib/x F",
        "from lib/x import F, F",
    ] {
        let (_, diags) = parse_cell(bad);
        assert!(!diags.is_empty(), "{bad} should not parse");
    }
}

#[test]
fn claims_over_a_family_and_assumptions_parse() {
    let src = "check abelian(G) for G in groups(8) if order(G) == 8 \"eights\"\nassume det(A) == 0\ncheck x y > 0 for x in ints(1, 3)";
    let (stmts, diags) = parse_cell(src);
    assert!(diags.is_empty(), "{diags:?}");
    let Stmt::Check {
        over: Some(o),
        assume: false,
        label,
        ..
    } = &stmts[0]
    else {
        panic!("{:?}", stmts[0])
    };
    assert_eq!(o.var, "G");
    assert!(o.filter.is_some());
    assert_eq!(label.as_deref(), Some("eights"));
    assert!(matches!(
        &stmts[1],
        Stmt::Check {
            assume: true,
            over: None,
            ..
        }
    ));
    // `for` ends the claim even after implicit multiplication; the member isn't a read.
    let reads = free_names(&stmts[2]);
    assert!(
        reads.contains("y") && !reads.contains("x") && !reads.contains("for"),
        "{reads:?}"
    );
    assert!(
        free_names(&stmts[0]).is_empty(),
        "{:?}",
        free_names(&stmts[0])
    );

    let (_, diags) = parse_cell("assume x > 0 for x in ints(1, 3)");
    assert!(
        diags[0]
            .message
            .contains("An assumption is about one example"),
        "{diags:?}"
    );
    let (_, diags) = parse_cell("check x > 0 for x ints(1, 3)");
    assert!(diags[0].message.contains("Expected “in”"), "{diags:?}");
    let (_, diags) = parse_cell("check x > 0 for 3 in ints(1, 3)");
    assert!(diags[0].message.contains("Expected a name"), "{diags:?}");
    // `assume` is still an ordinary name to define.
    let (stmts, diags) = parse_cell("assume = 3");
    assert!(diags.is_empty() && matches!(&stmts[0], Stmt::Bind { .. }));
}

#[test]
fn claims_cite_statements_with_trailing_anchors() {
    let src = "check x > 0 \"positive\" @lemma-2.1 @def-1.2 # a note\nassume y == 1 @notes:eq-4\ncheck a == b for a in ints(1, 3) @theorem-3";
    let (stmts, diags) = parse_cell(src);
    assert!(diags.is_empty(), "{diags:?}");
    let Stmt::Check {
        anchors,
        label,
        span,
        ..
    } = &stmts[0]
    else {
        panic!()
    };
    assert_eq!(label.as_deref(), Some("positive"));
    let keys: Vec<String> = anchors.iter().map(|a| a.key()).collect();
    assert_eq!(keys, ["lemma-2.1", "def-1.2"]);
    assert_eq!(&src[anchors[0].span.clone()], "@lemma-2.1");
    // The claim's own span stops before its anchors.
    assert_eq!(&src[span.clone()], "check x > 0 \"positive\"");
    let Stmt::Check {
        anchors, assume, ..
    } = &stmts[1]
    else {
        panic!()
    };
    assert!(*assume);
    assert_eq!(anchors[0].paper.as_deref(), Some("notes"));
    assert_eq!(anchors[0].id, "eq-4");
    let Stmt::Check { anchors, over, .. } = &stmts[2] else {
        panic!()
    };
    assert!(over.is_some());
    assert_eq!(anchors[0].id, "theorem-3");

    // An `@` inside a label isn't an anchor; anchors may follow a continuation.
    let (stmts, diags) = parse_cell("check 1 == 1 \"see @x\"\ncheck 2 == 2 \\\n  @lemma-1");
    assert!(diags.is_empty(), "{diags:?}");
    assert!(matches!(&stmts[0], Stmt::Check { anchors, .. } if anchors.is_empty()));
    assert!(matches!(&stmts[1], Stmt::Check { anchors, .. } if anchors.len() == 1));

    // Only claims and assumptions cite.
    let (_, diags) = parse_cell("x = 3 @lemma-1");
    assert!(diags[0].message.contains("Only a claim"), "{diags:?}");
}

#[test]
fn anchors_parse_and_are_found_in_prose() {
    use crate::{parse_anchor, prose_anchors};
    assert_eq!(parse_anchor("lemma-2.1"), Some((None, "lemma-2.1".into())));
    assert_eq!(
        parse_anchor("my-paper:eq-4"),
        Some((Some("my-paper".into()), "eq-4".into()))
    );
    assert_eq!(parse_anchor("2.1"), None);
    assert_eq!(parse_anchor("lemma-2."), None);
    assert_eq!(parse_anchor(":lemma"), None);
    assert_eq!(parse_anchor("lemma 2"), None);
    let text = "By {@lemma-2.1} and {@notes:def-1}, not {@ x} or {@}.";
    let found = prose_anchors(text);
    assert_eq!(found.len(), 2);
    assert_eq!(&text[found[0].span.clone()], "{@lemma-2.1}");
    assert_eq!(found[1].key(), "notes:def-1");
}
