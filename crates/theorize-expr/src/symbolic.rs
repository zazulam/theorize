//! Symbolic differentiation and light simplification.
//!
//! [`diff`] applies the usual rules (sum, product, quotient, power, chain rule
//! for every v1 function) and then [`simplify`]s. What it can't differentiate
//! (`gamma`, `conj`, user functions, comparisons) stays as an unevaluated call
//! `d(expr, x)`, which [`crate::compile_real`] reports as an error.
//!
//! [`simplify`] is not a CAS. It folds constants exactly (integers and
//! fractions stay exact; anything involving a real literal is folded in
//! `f64`), applies 0/1 identities, collects like terms in sums
//! (`2x + 3x = 5x`, `x - x = 0`) and like bases in products (`x·x = x^2`,
//! `x^3/x = x^2`), with the numeric coefficient first, and evaluates functions
//! at exact special values (`sin(0) = 0`, `exp(0) = 1`, `log(1) = 0`,
//! `sqrt(9) = 3`). Products are not reordered, so `x·y` and `y·x` are
//! different terms.

use crate::ast::{BinaryOp, Expr, Node, UnaryOp};
use crate::functions;

// ------------------------------------------------------------ builders

fn int(k: i64) -> Node {
    Node::int(k)
}
fn add(a: Node, b: Node) -> Node {
    Node::binary(BinaryOp::Add, a, b)
}
fn sub(a: Node, b: Node) -> Node {
    Node::binary(BinaryOp::Sub, a, b)
}
fn mul(a: Node, b: Node) -> Node {
    Node::binary(BinaryOp::Mul, a, b)
}
fn div(a: Node, b: Node) -> Node {
    Node::binary(BinaryOp::Div, a, b)
}
fn pow(a: Node, b: Node) -> Node {
    Node::binary(BinaryOp::Pow, a, b)
}
fn neg(a: Node) -> Node {
    Node::negate(a)
}
fn call1(f: &str, a: Node) -> Node {
    Node::call(f, vec![a])
}

// ------------------------------------------------------------ derivatives

/// `d node / d var`, simplified.
pub fn diff(node: &Node, var: &str) -> Node {
    simplify(&deriv(node, var))
}

/// Gradient: one partial derivative per variable.
pub fn gradient(node: &Node, vars: &[&str]) -> Vec<Node> {
    vars.iter().map(|v| diff(node, v)).collect()
}

/// Jacobian of a tuple `(f1, …, fm)` (or of a scalar, as one row): `J[i][j] =
/// d fi / d xj`.
pub fn jacobian(node: &Node, vars: &[&str]) -> Vec<Vec<Node>> {
    match &node.expr {
        Expr::Tuple(fs) => fs.iter().map(|f| gradient(f, vars)).collect(),
        _ => vec![gradient(node, vars)],
    }
}

/// Hessian: `H[i][j] = d² f / d xi d xj`.
pub fn hessian(node: &Node, vars: &[&str]) -> Vec<Vec<Node>> {
    gradient(node, vars)
        .iter()
        .map(|g| gradient(g, vars))
        .collect()
}

fn unevaluated(n: &Node, x: &str) -> Node {
    Node::call("d", vec![n.clone(), Node::ident(x)]).with_span(n.span.clone())
}

fn deriv(n: &Node, x: &str) -> Node {
    match &n.expr {
        Expr::Tuple(xs) => {
            return Node::new(
                Expr::Tuple(xs.iter().map(|e| deriv(e, x)).collect()),
                n.span.clone(),
            );
        }
        Expr::Matrix(rows) => {
            let rows = rows
                .iter()
                .map(|r| r.iter().map(|e| deriv(e, x)).collect())
                .collect();
            return Node::new(Expr::Matrix(rows), n.span.clone());
        }
        _ => {}
    }
    if !n.mentions(x) {
        return int(0);
    }
    let span = n.span.clone();
    let out = match &n.expr {
        Expr::Ident(_) => int(1),
        Expr::Unary {
            op: UnaryOp::Neg,
            arg,
        } => neg(deriv(arg, x)),
        Expr::Abs(a) => mul(call1("sign", (**a).clone()), deriv(a, x)),
        Expr::Binary { op, lhs: a, rhs: b } => {
            let (a, b) = (&**a, &**b);
            match op {
                BinaryOp::Add => add(deriv(a, x), deriv(b, x)),
                BinaryOp::Sub => sub(deriv(a, x), deriv(b, x)),
                BinaryOp::Mul | BinaryOp::Cross => {
                    add(mul(deriv(a, x), b.clone()), mul(a.clone(), deriv(b, x)))
                }
                BinaryOp::Div => {
                    if b.mentions(x) {
                        div(
                            sub(mul(deriv(a, x), b.clone()), mul(a.clone(), deriv(b, x))),
                            pow(b.clone(), int(2)),
                        )
                    } else {
                        div(deriv(a, x), b.clone())
                    }
                }
                BinaryOp::Pow => {
                    if !b.mentions(x) {
                        mul(
                            mul(b.clone(), pow(a.clone(), sub(b.clone(), int(1)))),
                            deriv(a, x),
                        )
                    } else if !a.mentions(x) {
                        mul(mul(n.clone(), call1("ln", a.clone())), deriv(b, x))
                    } else {
                        mul(
                            n.clone(),
                            add(
                                mul(deriv(b, x), call1("ln", a.clone())),
                                div(mul(b.clone(), deriv(a, x)), a.clone()),
                            ),
                        )
                    }
                }
                _ => unevaluated(n, x),
            }
        }
        Expr::Call { func, args, kwargs } if kwargs.is_empty() => match args.as_slice() {
            [u] => match chain1(func, u) {
                Some(outer) => mul(outer, deriv(u, x)),
                None if matches!(func.as_str(), "re" | "im") => call1(func, deriv(u, x)),
                None => unevaluated(n, x),
            },
            [a, b] => {
                let (da, db) = (deriv(a, x), deriv(b, x));
                match func.as_str() {
                    // d atan2(y, x) = (x dy - y dx) / (x^2 + y^2)
                    "atan2" => div(
                        sub(mul(b.clone(), da), mul(a.clone(), db)),
                        add(pow(a.clone(), int(2)), pow(b.clone(), int(2))),
                    ),
                    // d mod(a, b) = da - db·floor(a/b)
                    "mod" => sub(da, mul(db, call1("floor", div(a.clone(), b.clone())))),
                    // max(a, b) = (a + b + |a - b|)/2; min with a minus sign
                    "max" | "min" => {
                        let s = if func == "max" {
                            BinaryOp::Add
                        } else {
                            BinaryOp::Sub
                        };
                        let sg = call1("sign", sub(a.clone(), b.clone()));
                        div(
                            Node::binary(s, add(da.clone(), db.clone()), mul(sg, sub(da, db))),
                            int(2),
                        )
                    }
                    _ => unevaluated(n, x),
                }
            }
            _ => unevaluated(n, x),
        },
        _ => unevaluated(n, x),
    };
    out.with_span(span)
}

/// `f'(u)` for one-argument functions.
fn chain1(f: &str, u: &Node) -> Option<Node> {
    let u = || u.clone();
    let sq = |e: Node| pow(e, int(2));
    Some(match f {
        "exp" => call1("exp", u()),
        "log" | "ln" => div(int(1), u()),
        "sqrt" => div(int(1), mul(int(2), call1("sqrt", u()))),
        "sin" => call1("cos", u()),
        "cos" => neg(call1("sin", u())),
        "tan" => sq(call1("sec", u())),
        "sec" => mul(call1("sec", u()), call1("tan", u())),
        "csc" => neg(mul(call1("csc", u()), call1("cot", u()))),
        "cot" => neg(sq(call1("csc", u()))),
        "sinh" => call1("cosh", u()),
        "cosh" => call1("sinh", u()),
        "tanh" => sub(int(1), sq(call1("tanh", u()))),
        "asin" => div(int(1), call1("sqrt", sub(int(1), sq(u())))),
        "acos" => neg(div(int(1), call1("sqrt", sub(int(1), sq(u()))))),
        "atan" => div(int(1), add(int(1), sq(u()))),
        "abs" => call1("sign", u()),
        "sign" | "floor" | "ceil" => int(0),
        _ => return None,
    })
}

// ------------------------------------------------------------ numbers

#[derive(Debug, Clone, Copy, PartialEq)]
enum Num {
    /// p/q in lowest terms, q > 0
    Rat(i64, i64),
    Real(f64),
}

fn gcd(a: i64, b: i64) -> i64 {
    let (mut a, mut b) = (a.unsigned_abs(), b.unsigned_abs());
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a.min(i64::MAX as u64) as i64
}

impl Num {
    fn rat(p: i64, q: i64) -> Num {
        if q == 0 {
            return Num::Real(p as f64 / 0.0);
        }
        let g = gcd(p, q).max(1);
        let (mut p, mut q) = (p / g, q / g);
        if q < 0 {
            match (p.checked_neg(), q.checked_neg()) {
                (Some(a), Some(b)) => (p, q) = (a, b),
                _ => return Num::Real(p as f64 / q as f64),
            }
        }
        Num::Rat(p, q)
    }
    fn one() -> Num {
        Num::Rat(1, 1)
    }
    fn f(self) -> f64 {
        match self {
            Num::Rat(p, q) => p as f64 / q as f64,
            Num::Real(x) => x,
        }
    }
    fn add(self, o: Num) -> Num {
        if let (Num::Rat(a, b), Num::Rat(c, d)) = (self, o) {
            let r = (|| {
                Some(Num::rat(
                    a.checked_mul(d)?.checked_add(c.checked_mul(b)?)?,
                    b.checked_mul(d)?,
                ))
            })();
            if let Some(r) = r {
                return r;
            }
        }
        Num::Real(self.f() + o.f())
    }
    fn mul(self, o: Num) -> Num {
        if let (Num::Rat(a, b), Num::Rat(c, d)) = (self, o) {
            let r = (|| Some(Num::rat(a.checked_mul(c)?, b.checked_mul(d)?)))();
            if let Some(r) = r {
                return r;
            }
        }
        Num::Real(self.f() * o.f())
    }
    fn neg(self) -> Num {
        match self {
            Num::Rat(p, q) => p
                .checked_neg()
                .map_or(Num::Real(-(p as f64) / q as f64), |p| Num::Rat(p, q)),
            Num::Real(x) => Num::Real(-x),
        }
    }
    fn recip(self) -> Option<Num> {
        match self {
            _ if self.is_zero() => None,
            Num::Rat(p, q) => Some(Num::rat(q, p)),
            Num::Real(x) => Some(Num::Real(1.0 / x)),
        }
    }
    fn is_zero(self) -> bool {
        self.f() == 0.0
    }
    fn is_one(self) -> bool {
        self == Num::Rat(1, 1) || self == Num::Real(1.0)
    }
    fn is_neg(self) -> bool {
        self.f() < 0.0
    }
    fn abs(self) -> Num {
        if self.is_neg() { self.neg() } else { self }
    }
    fn as_int(self) -> Option<i64> {
        match self {
            Num::Rat(p, 1) => Some(p),
            _ => None,
        }
    }
    fn powi(self, k: i64) -> Option<Num> {
        if k.abs() > 64 {
            return None;
        }
        let base = if k < 0 { self.recip()? } else { self };
        let mut r = Num::one();
        for _ in 0..k.abs() {
            r = r.mul(base);
        }
        Some(r)
    }
}

fn num_of(n: &Node) -> Option<Num> {
    match &n.expr {
        Expr::Int(k) => Some(Num::Rat(*k, 1)),
        Expr::Real(x) => Some(Num::Real(*x)),
        Expr::Unary {
            op: UnaryOp::Neg,
            arg,
        } => num_of(arg).map(Num::neg),
        Expr::Binary {
            op: BinaryOp::Div,
            lhs,
            rhs,
        } => match (&lhs.expr, &rhs.expr) {
            (Expr::Int(p), Expr::Int(q)) if *q != 0 => Some(Num::rat(*p, *q)),
            _ => None,
        },
        _ => None,
    }
}

fn num_node(c: Num) -> Node {
    if c.is_neg() {
        return neg(num_node(c.neg()));
    }
    match c {
        Num::Rat(p, 1) => int(p),
        Num::Rat(p, q) => div(int(p), int(q)),
        Num::Real(x) => Node::real(x),
    }
}

// ------------------------------------------------------------ simplify

/// Simplify an expression (see the module docs for what that covers).
pub fn simplify(node: &Node) -> Node {
    let n = map_children(node, simplify);
    let out = match &n.expr {
        Expr::Binary {
            op: BinaryOp::Add | BinaryOp::Sub,
            ..
        }
        | Expr::Unary {
            op: UnaryOp::Neg, ..
        } => simplify_sum(&n),
        Expr::Binary {
            op: BinaryOp::Mul | BinaryOp::Div,
            ..
        } => simplify_prod(&n),
        Expr::Binary {
            op: BinaryOp::Pow,
            lhs,
            rhs,
        } => simplify_pow(&n, lhs, rhs),
        Expr::Call { func, args, kwargs } if kwargs.is_empty() && args.len() == 1 => {
            simplify_call(func, &args[0]).unwrap_or_else(|| n.clone())
        }
        Expr::Abs(a) => match num_of(a) {
            Some(c) => num_node(c.abs()),
            None => n.clone(),
        },
        _ => n.clone(),
    };
    out.with_span(node.span.clone())
}

fn map_children(n: &Node, f: fn(&Node) -> Node) -> Node {
    let b = |x: &Node| Box::new(f(x));
    let expr = match &n.expr {
        Expr::Unary { op, arg } => Expr::Unary {
            op: *op,
            arg: b(arg),
        },
        Expr::Binary { op, lhs, rhs } => Expr::Binary {
            op: *op,
            lhs: b(lhs),
            rhs: b(rhs),
        },
        Expr::Call { func, args, kwargs } => Expr::Call {
            func: func.clone(),
            args: args.iter().map(f).collect(),
            kwargs: kwargs.iter().map(|(k, v)| (k.clone(), f(v))).collect(),
        },
        Expr::Tuple(xs) => Expr::Tuple(xs.iter().map(f).collect()),
        Expr::Matrix(rows) => {
            Expr::Matrix(rows.iter().map(|r| r.iter().map(f).collect()).collect())
        }
        Expr::Abs(a) => Expr::Abs(b(a)),
        Expr::Index { base, args } => Expr::Index {
            base: b(base),
            args: args.iter().map(f).collect(),
        },
        Expr::Over { expr, ring } => Expr::Over {
            expr: b(expr),
            ring: b(ring),
        },
        e => e.clone(),
    };
    Node::new(expr, n.span.clone())
}

/// Numeric coefficient and the rest of a term.
fn split_coef(n: &Node) -> (Num, Option<Node>) {
    if let Some(c) = num_of(n) {
        return (c, None);
    }
    match &n.expr {
        Expr::Unary {
            op: UnaryOp::Neg,
            arg,
        } => {
            let (c, t) = split_coef(arg);
            (c.neg(), t)
        }
        Expr::Binary {
            op: BinaryOp::Mul,
            lhs,
            rhs,
        } => {
            if let Some(c) = num_of(lhs) {
                let (c2, t) = split_coef(rhs);
                (c.mul(c2), t)
            } else if let Some(c) = num_of(rhs) {
                let (c2, t) = split_coef(lhs);
                (c.mul(c2), t)
            } else {
                (Num::one(), Some(n.clone()))
            }
        }
        Expr::Binary {
            op: BinaryOp::Div,
            lhs,
            rhs,
        } => {
            let (c, t) = split_coef(lhs);
            match num_of(rhs).and_then(Num::recip) {
                Some(r) => (c.mul(r), t),
                None => (c, Some(div(t.unwrap_or_else(|| int(1)), (**rhs).clone()))),
            }
        }
        _ => (Num::one(), Some(n.clone())),
    }
}

fn simplify_sum(n: &Node) -> Node {
    fn collect(n: &Node, positive: bool, konst: &mut Num, terms: &mut Vec<(Num, Node)>) {
        match &n.expr {
            Expr::Binary {
                op: BinaryOp::Add,
                lhs,
                rhs,
            } => {
                collect(lhs, positive, konst, terms);
                collect(rhs, positive, konst, terms);
            }
            Expr::Binary {
                op: BinaryOp::Sub,
                lhs,
                rhs,
            } => {
                collect(lhs, positive, konst, terms);
                collect(rhs, !positive, konst, terms);
            }
            Expr::Unary {
                op: UnaryOp::Neg,
                arg,
            } if num_of(n).is_none() => collect(arg, !positive, konst, terms),
            _ => {
                let (c, t) = split_coef(n);
                let c = if positive { c } else { c.neg() };
                match t {
                    None => *konst = konst.add(c),
                    Some(t) => match terms.iter_mut().find(|(_, u)| *u == t) {
                        Some(entry) => entry.0 = entry.0.add(c),
                        None => terms.push((c, t)),
                    },
                }
            }
        }
    }
    let mut konst = Num::Rat(0, 1);
    let mut terms = Vec::new();
    collect(n, true, &mut konst, &mut terms);
    let mut pieces: Vec<(bool, Node)> = terms
        .into_iter()
        .filter(|(c, _)| !c.is_zero())
        .map(|(c, t)| {
            let node = if c.abs().is_one() {
                t
            } else {
                simplify_prod(&mul(num_node(c.abs()), t))
            };
            (c.is_neg(), node)
        })
        .collect();
    if !konst.is_zero() || pieces.is_empty() {
        pieces.push((konst.is_neg(), num_node(konst.abs())));
    }
    let mut it = pieces.into_iter();
    let Some((neg0, first)) = it.next() else {
        return int(0);
    };
    let mut acc = if neg0 { neg(first) } else { first };
    for (negative, t) in it {
        acc = if negative { sub(acc, t) } else { add(acc, t) };
    }
    acc
}

fn simplify_prod(n: &Node) -> Node {
    fn push(base: Node, e: Num, factors: &mut Vec<(Node, Num)>) {
        match factors.iter_mut().find(|(b, _)| *b == base) {
            Some(f) => f.1 = f.1.add(e),
            None => factors.push((base, e)),
        }
    }
    fn collect(n: &Node, up: bool, coef: &mut Num, factors: &mut Vec<(Node, Num)>) {
        let sign = |e: Num| if up { e } else { e.neg() };
        if let Some(c) = num_of(n) {
            match if up { Some(c) } else { c.recip() } {
                Some(c) => *coef = coef.mul(c),
                None => push(n.clone(), Num::Rat(-1, 1), factors),
            }
            return;
        }
        match &n.expr {
            Expr::Binary {
                op: BinaryOp::Mul,
                lhs,
                rhs,
            } => {
                collect(lhs, up, coef, factors);
                collect(rhs, up, coef, factors);
            }
            Expr::Binary {
                op: BinaryOp::Div,
                lhs,
                rhs,
            } => {
                collect(lhs, up, coef, factors);
                collect(rhs, !up, coef, factors);
            }
            Expr::Unary {
                op: UnaryOp::Neg,
                arg,
            } => {
                *coef = coef.neg();
                collect(arg, up, coef, factors);
            }
            Expr::Binary {
                op: BinaryOp::Pow,
                lhs,
                rhs,
            } if num_of(rhs).is_some() => {
                let e = num_of(rhs).unwrap_or(Num::one());
                push((**lhs).clone(), sign(e), factors);
            }
            _ => push(n.clone(), sign(Num::one()), factors),
        }
    }
    let mut coef = Num::one();
    let mut factors = Vec::new();
    collect(n, true, &mut coef, &mut factors);
    if coef.is_zero() {
        return int(0);
    }
    let factor = |b: Node, e: Num| {
        if e.is_one() {
            b
        } else {
            simplify_pow_parts(b, num_node(e))
        }
    };
    let mut up: Vec<Node> = Vec::new();
    let mut down: Vec<Node> = Vec::new();
    for (b, e) in factors {
        if e.is_zero() {
            continue;
        }
        if e.is_neg() {
            down.push(factor(b, e.neg()))
        } else {
            up.push(factor(b, e))
        }
    }
    let negative = coef.is_neg();
    let (cu, cd) = match coef.abs() {
        Num::Rat(p, q) => (Num::Rat(p, 1), Num::Rat(q, 1)),
        r => (r, Num::one()),
    };
    let product = |c: Num, fs: Vec<Node>| -> Option<Node> {
        let rest = fs.into_iter().reduce(mul);
        match (c.is_one(), rest) {
            (true, r) => r,
            (false, Some(r)) => Some(mul(num_node(c), r)),
            (false, None) => Some(num_node(c)),
        }
    };
    let top = product(cu, up).unwrap_or_else(|| int(1));
    let out = match product(cd, down) {
        Some(d) => div(top, d),
        None => top,
    };
    if negative { neg(out) } else { out }
}

fn simplify_pow(n: &Node, b: &Node, e: &Node) -> Node {
    let out = simplify_pow_parts(b.clone(), e.clone());
    if out == *n { n.clone() } else { out }
}

fn simplify_pow_parts(b: Node, e: Node) -> Node {
    let (nb, ne) = (num_of(&b), num_of(&e));
    if let Some(k) = ne {
        if k.is_zero() {
            return int(1);
        }
        if k.is_one() {
            return b;
        }
    }
    if let Some(c) = nb {
        if c.is_one() {
            return int(1);
        }
        if c.is_zero() && ne.is_some_and(|k| !k.is_neg() && !k.is_zero()) {
            return int(0);
        }
    }
    if let (Some(c), Some(k)) = (nb, ne) {
        if let (Some(ki), Num::Rat(..)) = (k.as_int(), c)
            && let Some(r) = c.powi(ki)
        {
            return num_node(r);
        }
        if matches!(c, Num::Real(_)) || matches!(k, Num::Real(_)) {
            let r = c.f().powf(k.f());
            if r.is_finite() {
                return num_node(Num::Real(r));
            }
        }
    }
    if let Some(ki) = ne.and_then(Num::as_int) {
        match &b.expr {
            // (x^a)^k = x^(a k) for integer k
            Expr::Binary {
                op: BinaryOp::Pow,
                lhs,
                rhs,
            } if num_of(rhs).is_some() => {
                let a = num_of(rhs).unwrap_or(Num::one());
                return simplify_pow_parts((**lhs).clone(), num_node(a.mul(Num::Rat(ki, 1))));
            }
            // (-x)^k
            Expr::Unary {
                op: UnaryOp::Neg,
                arg,
            } => {
                let p = simplify_pow_parts((**arg).clone(), e);
                return if ki % 2 == 0 { p } else { neg(p) };
            }
            _ => {}
        }
    }
    pow(b, e)
}

fn simplify_call(f: &str, a: &Node) -> Option<Node> {
    if let Some(c) = num_of(a) {
        let x = c.f();
        let exact = |v: f64| -> Option<Node> { Some(num_node(Num::Rat(v as i64, 1))) };
        match (f, x) {
            ("sin" | "tan" | "sinh" | "tanh" | "asin" | "atan" | "sqrt", 0.0) => return exact(0.0),
            ("cos" | "cosh" | "exp", 0.0) => return exact(1.0),
            ("log" | "ln", 1.0) | ("acos", 1.0) => return exact(0.0),
            ("sqrt", 1.0) => return exact(1.0),
            ("abs", _) => return Some(num_node(c.abs())),
            ("sign", _) => return exact(functions::sign(x)),
            ("re", _) => return Some(num_node(c)),
            ("im", _) => return exact(0.0),
            ("floor" | "ceil", _) if c.as_int().is_some() => return Some(num_node(c)),
            _ => {}
        }
        if let (Some(k), "sqrt") = (c.as_int(), f)
            && k > 0
        {
            let r = (k as f64).sqrt().round() as i64;
            if r.checked_mul(r) == Some(k) {
                return Some(int(r));
            }
        }
        if let (Num::Real(_), Some(g)) = (c, functions::real1(f)) {
            let y = g(x);
            if y.is_finite() {
                return Some(num_node(Num::Real(y)));
            }
        }
        return None;
    }
    if matches!(f, "log" | "ln") && a.as_ident() == Some("e") {
        return Some(int(1));
    }
    match (&a.expr, f) {
        // exp(log x) = x
        (Expr::Call { func, args, .. }, "exp")
            if matches!(func.as_str(), "log" | "ln") && args.len() == 1 =>
        {
            Some(args[0].clone())
        }
        // odd and even functions of -x
        (
            Expr::Unary {
                op: UnaryOp::Neg,
                arg,
            },
            "sin" | "tan" | "sinh" | "tanh" | "asin" | "atan",
        ) => Some(neg(call1(f, (**arg).clone()))),
        (
            Expr::Unary {
                op: UnaryOp::Neg,
                arg,
            },
            "cos" | "cosh" | "abs",
        ) => Some(call1(f, (**arg).clone())),
        _ => None,
    }
}
