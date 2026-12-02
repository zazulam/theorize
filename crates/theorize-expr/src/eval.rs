//! Numeric evaluation: compile a [`Node`] once into a tree of closures, then
//! evaluate it many times (a 256×256 grid of a typical formula takes a few
//! milliseconds).
//!
//! Names resolve at compile time: variables (by position in `vars`), then the
//! constants `pi`, `e`, `oo` (and `i` in complex mode), and every other name is
//! a *parameter* with a slot. Parameters are listed by [`RealFn::params`] in
//! order of first appearance (v1 `params`); set them with `set_param` or pass
//! a slice to `eval_with`. Unset parameters are NaN. Constant sub-trees are
//! folded at compile time.
//!
//! Comparisons evaluate to `1` (true) or `0` (false); `a ~= b` means
//! `|a - b| <= 1e-9 · max(1, |a|, |b|)`. `d(expr, x)` is differentiated
//! symbolically ([`crate::diff`]) and then compiled.

use num_complex::Complex64;

use crate::ast::{BinaryOp, Expr, Node, UnaryOp};
use crate::builtins;
use crate::error::CompileError;
use crate::functions::{self, cpow, cpowi};

type RClo = Box<dyn Fn(&[f64], &[f64]) -> f64 + Send + Sync>;
type CClo = Box<dyn Fn(Complex64, &[Complex64]) -> Complex64 + Send + Sync>;

/// Relative tolerance of `~=`.
pub const APPROX_TOL: f64 = 1e-9;

/// `a ~= b` with the default tolerance.
pub fn approx_eq(a: f64, b: f64) -> bool {
    a == b || (a - b).abs() <= APPROX_TOL * 1f64.max(a.abs()).max(b.abs())
}

fn real_const(name: &str) -> Option<f64> {
    match name {
        "pi" => Some(std::f64::consts::PI),
        "e" => Some(std::f64::consts::E),
        "oo" => Some(f64::INFINITY),
        _ => None,
    }
}

/// An integer exponent with `|k| <= 64`, if `n` is one (`2`, `-3`, `2.0`).
pub(crate) fn small_int(n: &Node) -> Option<i64> {
    match &n.expr {
        Expr::Int(k) if k.abs() <= 64 => Some(*k),
        Expr::Real(x) if x.fract() == 0.0 && x.abs() <= 64.0 => Some(*x as i64),
        Expr::Unary {
            op: UnaryOp::Neg,
            arg,
        } => small_int(arg).map(|k| -k),
        _ => None,
    }
}

fn unsupported(n: &Node, what: &str) -> CompileError {
    let desc = match &n.expr {
        Expr::Str(_) => "text".to_string(),
        Expr::Tuple(_) => "a tuple".into(),
        Expr::Matrix(_) => "a matrix".into(),
        Expr::Cycles(_) => "a permutation".into(),
        Expr::Index { .. } => "an indexed ring".into(),
        Expr::Over { .. } => "a polynomial over a ring".into(),
        Expr::Call { func, .. } => format!("{func}(…)"),
        _ => "this".into(),
    };
    CompileError::new(
        format!("Can’t evaluate {desc} as a {what} number"),
        n.span.clone(),
    )
}

// ---------------------------------------------------------------- real

enum R {
    C(f64),
    D(RClo),
}

impl R {
    fn run(&self, v: &[f64], p: &[f64]) -> f64 {
        match self {
            R::C(x) => *x,
            R::D(f) => f(v, p),
        }
    }
}

fn r_map1(a: R, f: impl Fn(f64) -> f64 + Send + Sync + 'static) -> R {
    match a {
        R::C(x) => R::C(f(x)),
        R::D(g) => R::D(Box::new(move |v, p| f(g(v, p)))),
    }
}

fn r_map2(a: R, b: R, f: impl Fn(f64, f64) -> f64 + Send + Sync + Copy + 'static) -> R {
    match (a, b) {
        (R::C(x), R::C(y)) => R::C(f(x, y)),
        (R::D(g), R::C(y)) => R::D(Box::new(move |v, p| f(g(v, p), y))),
        (R::C(x), R::D(h)) => R::D(Box::new(move |v, p| f(x, h(v, p)))),
        (R::D(g), R::D(h)) => R::D(Box::new(move |v, p| f(g(v, p), h(v, p)))),
    }
}

struct RealCompiler {
    vars: Vec<String>,
    params: Vec<String>,
}

impl RealCompiler {
    fn slot(&mut self, name: &str) -> usize {
        match self.params.iter().position(|p| p == name) {
            Some(k) => k,
            None => {
                self.params.push(name.into());
                self.params.len() - 1
            }
        }
    }

    fn is_const_e(&self, n: &Node) -> bool {
        n.as_ident() == Some("e") && !self.vars.iter().any(|v| v == "e")
    }

    fn k(&mut self, n: &Node) -> Result<R, CompileError> {
        Ok(match &n.expr {
            Expr::Int(i) => R::C(*i as f64),
            Expr::Real(x) => R::C(*x),
            Expr::Ident(s) => {
                if let Some(k) = self.vars.iter().position(|v| v == s) {
                    R::D(Box::new(move |v, _| v.get(k).copied().unwrap_or(f64::NAN)))
                } else if let Some(c) = real_const(s) {
                    R::C(c)
                } else if builtins::is_v1_function(s) {
                    return Err(CompileError::new(
                        format!("{s} is a function: write {s}(x)"),
                        n.span.clone(),
                    ));
                } else {
                    let k = self.slot(s);
                    R::D(Box::new(move |_, p| p.get(k).copied().unwrap_or(f64::NAN)))
                }
            }
            Expr::Unary {
                op: UnaryOp::Neg,
                arg,
            } => r_map1(self.k(arg)?, |x| -x),
            Expr::Abs(a) => r_map1(self.k(a)?, f64::abs),
            Expr::Binary {
                op: BinaryOp::Pow,
                lhs,
                rhs,
            } => {
                if self.is_const_e(lhs) {
                    return Ok(r_map1(self.k(rhs)?, f64::exp));
                }
                let a = self.k(lhs)?;
                match small_int(rhs) {
                    Some(2) => r_map1(a, |x| x * x),
                    Some(k) => r_map1(a, move |x| x.powi(k as i32)),
                    None => r_map2(a, self.k(rhs)?, f64::powf),
                }
            }
            Expr::Binary { op, lhs, rhs } => {
                let a = self.k(lhs)?;
                let b = self.k(rhs)?;
                let t = |c: bool| if c { 1.0 } else { 0.0 };
                match op {
                    BinaryOp::Add => r_map2(a, b, |x, y| x + y),
                    BinaryOp::Sub => r_map2(a, b, |x, y| x - y),
                    BinaryOp::Mul | BinaryOp::Cross => r_map2(a, b, |x, y| x * y),
                    BinaryOp::Div => r_map2(a, b, |x, y| x / y),
                    BinaryOp::Eq => r_map2(a, b, move |x, y| t(x == y)),
                    BinaryOp::Approx => r_map2(a, b, move |x, y| t(approx_eq(x, y))),
                    BinaryOp::Ne => r_map2(a, b, move |x, y| t(x != y)),
                    BinaryOp::Lt => r_map2(a, b, move |x, y| t(x < y)),
                    BinaryOp::Le => r_map2(a, b, move |x, y| t(x <= y)),
                    BinaryOp::Gt => r_map2(a, b, move |x, y| t(x > y)),
                    BinaryOp::Ge => r_map2(a, b, move |x, y| t(x >= y)),
                    BinaryOp::Pow => r_map2(a, b, f64::powf),
                }
            }
            Expr::Call { func, args, kwargs } => {
                if !kwargs.is_empty() {
                    return Err(CompileError::new(
                        format!("{func} takes no options here"),
                        n.span.clone(),
                    ));
                }
                if func == "d" {
                    let d = derivative_call(n, args)?;
                    return self.k(&d);
                }
                match args.len() {
                    1 => match functions::real1(func) {
                        Some(f) => r_map1(self.k(&args[0])?, f),
                        None => return Err(unknown_fn(n, func, args.len(), "real")),
                    },
                    2 => match functions::real2(func) {
                        Some(f) => r_map2(self.k(&args[0])?, self.k(&args[1])?, f),
                        None => return Err(unknown_fn(n, func, args.len(), "real")),
                    },
                    _ => return Err(unknown_fn(n, func, args.len(), "real")),
                }
            }
            _ => return Err(unsupported(n, "real")),
        })
    }
}

fn unknown_fn(n: &Node, func: &str, nargs: usize, mode: &str) -> CompileError {
    let known = match mode {
        "real" => builtins::RFUN.contains(&func),
        _ => builtins::CFUN.contains(&func),
    };
    if known {
        let want = builtins::arity(func).unwrap_or(1);
        CompileError::new(
            format!(
                "{func} takes {want} argument{}, not {nargs}",
                if want == 1 { "" } else { "s" }
            ),
            n.span.clone(),
        )
    } else {
        CompileError::new(
            format!("{func} isn’t a {mode} function I know"),
            n.span.clone(),
        )
    }
}

/// Expand `d(expr, x)` symbolically.
fn derivative_call(n: &Node, args: &[Node]) -> Result<Node, CompileError> {
    let var = match args {
        [_, v] => v.as_ident(),
        _ => None,
    };
    let Some(var) = var else {
        return Err(CompileError::new(
            "Write a derivative as d(expression, variable)",
            n.span.clone(),
        ));
    };
    let d = crate::symbolic::diff(&args[0], var);
    if matches!(&d.expr, Expr::Call { func, .. } if func == "d") || contains_d(&d) {
        return Err(CompileError::new(
            "I can’t differentiate this symbolically",
            n.span.clone(),
        ));
    }
    Ok(d)
}

fn contains_d(n: &Node) -> bool {
    let mut found = false;
    n.walk(&mut |m| {
        if matches!(&m.expr, Expr::Call { func, .. } if func == "d") {
            found = true;
        }
    });
    found
}

/// A compiled real function of `vars.len()` variables.
pub struct RealFn {
    f: R,
    nvars: usize,
    params: Vec<String>,
    values: Vec<f64>,
}

impl std::fmt::Debug for RealFn {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RealFn")
            .field("nvars", &self.nvars)
            .field("params", &self.params)
            .field("values", &self.values)
            .finish()
    }
}

impl RealFn {
    /// Parameter names, in slot order.
    pub fn params(&self) -> &[String] {
        &self.params
    }
    /// Number of variables.
    pub fn nvars(&self) -> usize {
        self.nvars
    }
    /// Whether the function has no variables or parameters.
    pub fn is_constant(&self) -> bool {
        matches!(self.f, R::C(_))
    }
    /// Set a parameter by name; `false` if the function doesn't use it.
    pub fn set_param(&mut self, name: &str, value: f64) -> bool {
        match self.params.iter().position(|p| p == name) {
            Some(k) => {
                self.values[k] = value;
                true
            }
            None => false,
        }
    }
    /// Current parameter values, in slot order.
    pub fn param_values(&self) -> &[f64] {
        &self.values
    }
    /// Parameter values, in slot order, for bulk updates.
    pub fn param_values_mut(&mut self) -> &mut [f64] {
        &mut self.values
    }
    /// Resolve every parameter through `env` (unknown names become NaN).
    pub fn bind_env(&mut self, env: &dyn Fn(&str) -> Option<f64>) {
        for (v, n) in self.values.iter_mut().zip(&self.params) {
            *v = env(n).unwrap_or(f64::NAN);
        }
    }
    /// Evaluate at `x` (one value per variable) with the stored parameters.
    pub fn eval(&self, x: &[f64]) -> f64 {
        self.f.run(x, &self.values)
    }
    /// Evaluate with explicit parameter values (slot order).
    pub fn eval_with(&self, x: &[f64], params: &[f64]) -> f64 {
        self.f.run(x, params)
    }
}

impl RealFn {
    /// A real function computed by Rust code instead of an expression (e.g. a function
    /// that lives in a Python host). It has no parameters.
    pub fn external(nvars: usize, f: impl Fn(&[f64]) -> f64 + Send + Sync + 'static) -> RealFn {
        RealFn {
            f: R::D(Box::new(move |v, _| f(v))),
            nvars,
            params: vec![],
            values: vec![],
        }
    }
}

/// Compile a real expression in the given variables.
pub fn compile_real(node: &Node, vars: &[&str]) -> Result<RealFn, CompileError> {
    let mut c = RealCompiler {
        vars: vars.iter().map(|s| s.to_string()).collect(),
        params: vec![],
    };
    let f = c.k(node)?;
    let values = vec![f64::NAN; c.params.len()];
    Ok(RealFn {
        f,
        nvars: vars.len(),
        params: c.params,
        values,
    })
}

/// A compiled vector-valued real function (e.g. a vector field `(e1, e2)`),
/// with parameters shared across components.
pub struct RealVecFn {
    comps: Vec<R>,
    nvars: usize,
    params: Vec<String>,
    values: Vec<f64>,
}

impl std::fmt::Debug for RealVecFn {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RealVecFn")
            .field("dim", &self.comps.len())
            .field("params", &self.params)
            .finish()
    }
}

impl RealVecFn {
    pub fn dim(&self) -> usize {
        self.comps.len()
    }
    pub fn nvars(&self) -> usize {
        self.nvars
    }
    pub fn params(&self) -> &[String] {
        &self.params
    }
    pub fn set_param(&mut self, name: &str, value: f64) -> bool {
        match self.params.iter().position(|p| p == name) {
            Some(k) => {
                self.values[k] = value;
                true
            }
            None => false,
        }
    }
    pub fn param_values_mut(&mut self) -> &mut [f64] {
        &mut self.values
    }
    /// Evaluate into `out` (extra entries of `out` are left alone).
    pub fn eval_into(&self, x: &[f64], out: &mut [f64]) {
        for (o, c) in out.iter_mut().zip(&self.comps) {
            *o = c.run(x, &self.values);
        }
    }
    /// Evaluate into a new vector.
    pub fn eval(&self, x: &[f64]) -> Vec<f64> {
        self.comps.iter().map(|c| c.run(x, &self.values)).collect()
    }
}

impl RealVecFn {
    /// A vector-valued function computed by Rust code: `f(x, out)` fills `out` (length
    /// `dim`). Components evaluated at the same point share one call.
    pub fn external(
        nvars: usize,
        dim: usize,
        f: impl Fn(&[f64], &mut [f64]) + Send + Sync + 'static,
    ) -> RealVecFn {
        use std::sync::{Arc, Mutex};
        let f = Arc::new(f);
        // Last point and value: evaluating component k at the same x reuses the call.
        let memo: Arc<Mutex<(Vec<f64>, Vec<f64>)>> = Arc::new(Mutex::new((vec![], vec![])));
        let comps = (0..dim)
            .map(|k| {
                let f = f.clone();
                let memo = memo.clone();
                R::D(Box::new(move |x: &[f64], _: &[f64]| {
                    let mut m = memo.lock().unwrap_or_else(|e| e.into_inner());
                    if m.0.as_slice() != x || m.1.len() != dim {
                        let mut out = vec![f64::NAN; dim];
                        f(x, &mut out);
                        *m = (x.to_vec(), out);
                    }
                    m.1[k]
                }))
            })
            .collect();
        RealVecFn {
            comps,
            nvars,
            params: vec![],
            values: vec![],
        }
    }
}

/// Compile a tuple expression (or a single expression, as dimension 1).
pub fn compile_real_vec(node: &Node, vars: &[&str]) -> Result<RealVecFn, CompileError> {
    let mut c = RealCompiler {
        vars: vars.iter().map(|s| s.to_string()).collect(),
        params: vec![],
    };
    let comps = match &node.expr {
        Expr::Tuple(xs) => xs.iter().map(|x| c.k(x)).collect::<Result<Vec<_>, _>>()?,
        _ => vec![c.k(node)?],
    };
    let values = vec![f64::NAN; c.params.len()];
    Ok(RealVecFn {
        comps,
        nvars: vars.len(),
        params: c.params,
        values,
    })
}

// ---------------------------------------------------------------- complex

enum Cx {
    C(Complex64),
    D(CClo),
}

impl Cx {
    fn run(&self, z: Complex64, p: &[Complex64]) -> Complex64 {
        match self {
            Cx::C(x) => *x,
            Cx::D(f) => f(z, p),
        }
    }
}

fn c_map1(a: Cx, f: impl Fn(Complex64) -> Complex64 + Send + Sync + 'static) -> Cx {
    match a {
        Cx::C(x) => Cx::C(f(x)),
        Cx::D(g) => Cx::D(Box::new(move |z, p| f(g(z, p)))),
    }
}

fn c_map2(
    a: Cx,
    b: Cx,
    f: impl Fn(Complex64, Complex64) -> Complex64 + Send + Sync + Copy + 'static,
) -> Cx {
    match (a, b) {
        (Cx::C(x), Cx::C(y)) => Cx::C(f(x, y)),
        (Cx::D(g), Cx::C(y)) => Cx::D(Box::new(move |z, p| f(g(z, p), y))),
        (Cx::C(x), Cx::D(h)) => Cx::D(Box::new(move |z, p| f(x, h(z, p)))),
        (Cx::D(g), Cx::D(h)) => Cx::D(Box::new(move |z, p| f(g(z, p), h(z, p)))),
    }
}

fn complex_const(name: &str) -> Option<Complex64> {
    match name {
        "i" => Some(Complex64::new(0.0, 1.0)),
        n => real_const(n).map(|x| Complex64::new(x, 0.0)),
    }
}

struct ComplexCompiler {
    var: String,
    params: Vec<String>,
}

impl ComplexCompiler {
    fn k(&mut self, n: &Node) -> Result<Cx, CompileError> {
        let b = |c: bool| Complex64::new(if c { 1.0 } else { 0.0 }, 0.0);
        Ok(match &n.expr {
            Expr::Int(i) => Cx::C(Complex64::new(*i as f64, 0.0)),
            Expr::Real(x) => Cx::C(Complex64::new(*x, 0.0)),
            Expr::Ident(s) if *s == self.var => Cx::D(Box::new(|z, _| z)),
            Expr::Ident(s) => {
                if let Some(c) = complex_const(s) {
                    Cx::C(c)
                } else if builtins::is_v1_function(s) {
                    return Err(CompileError::new(
                        format!("{s} is a function: write {s}(z)"),
                        n.span.clone(),
                    ));
                } else {
                    let k = match self.params.iter().position(|p| p == s) {
                        Some(k) => k,
                        None => {
                            self.params.push(s.clone());
                            self.params.len() - 1
                        }
                    };
                    Cx::D(Box::new(move |_, p| {
                        p.get(k)
                            .copied()
                            .unwrap_or(Complex64::new(f64::NAN, f64::NAN))
                    }))
                }
            }
            Expr::Unary {
                op: UnaryOp::Neg,
                arg,
            } => c_map1(self.k(arg)?, |z| -z),
            Expr::Abs(a) => c_map1(self.k(a)?, |z| Complex64::new(z.norm(), 0.0)),
            Expr::Binary {
                op: BinaryOp::Pow,
                lhs,
                rhs,
            } => {
                if lhs.as_ident() == Some("e") && self.var != "e" {
                    return Ok(c_map1(self.k(rhs)?, |z| z.exp()));
                }
                let a = self.k(lhs)?;
                match small_int(rhs) {
                    Some(k) => c_map1(a, move |z| cpowi(z, k)),
                    None => c_map2(a, self.k(rhs)?, cpow),
                }
            }
            Expr::Binary { op, lhs, rhs } => {
                let x = self.k(lhs)?;
                let y = self.k(rhs)?;
                match op {
                    BinaryOp::Add => c_map2(x, y, |a, b| a + b),
                    BinaryOp::Sub => c_map2(x, y, |a, b| a - b),
                    BinaryOp::Mul | BinaryOp::Cross => c_map2(x, y, |a, b| a * b),
                    BinaryOp::Div => c_map2(x, y, |a, b| a / b),
                    BinaryOp::Eq => c_map2(x, y, move |a, c| b(a == c)),
                    BinaryOp::Ne => c_map2(x, y, move |a, c| b(a != c)),
                    BinaryOp::Approx => c_map2(x, y, move |a, c| {
                        b((a - c).norm() <= APPROX_TOL * 1f64.max(a.norm()).max(c.norm()))
                    }),
                    _ => {
                        return Err(CompileError::new(
                            format!("Complex numbers can’t be compared with {}", op.symbol()),
                            n.span.clone(),
                        ));
                    }
                }
            }
            Expr::Call { func, args, kwargs } => {
                if !kwargs.is_empty() {
                    return Err(CompileError::new(
                        format!("{func} takes no options here"),
                        n.span.clone(),
                    ));
                }
                if func == "d" {
                    let d = derivative_call(n, args)?;
                    return self.k(&d);
                }
                match (args.len(), functions::complex1(func)) {
                    (1, Some(f)) => c_map1(self.k(&args[0])?, f),
                    _ => return Err(unknown_fn(n, func, args.len(), "complex")),
                }
            }
            _ => return Err(unsupported(n, "complex")),
        })
    }
}

/// A compiled complex function of one variable.
pub struct ComplexFn {
    f: Cx,
    params: Vec<String>,
    values: Vec<Complex64>,
}

impl std::fmt::Debug for ComplexFn {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ComplexFn")
            .field("params", &self.params)
            .field("values", &self.values)
            .finish()
    }
}

impl ComplexFn {
    /// Parameter names, in slot order.
    pub fn params(&self) -> &[String] {
        &self.params
    }
    /// Set a parameter (real or complex); `false` if unused.
    pub fn set_param(&mut self, name: &str, value: impl Into<Complex64>) -> bool {
        match self.params.iter().position(|p| p == name) {
            Some(k) => {
                self.values[k] = value.into();
                true
            }
            None => false,
        }
    }
    pub fn param_values_mut(&mut self) -> &mut [Complex64] {
        &mut self.values
    }
    /// Resolve every parameter through `env` (unknown names become NaN).
    pub fn bind_env(&mut self, env: &dyn Fn(&str) -> Option<f64>) {
        for (v, n) in self.values.iter_mut().zip(&self.params) {
            *v = Complex64::new(env(n).unwrap_or(f64::NAN), 0.0);
        }
    }
    /// Evaluate at `z` with the stored parameters.
    pub fn eval(&self, z: Complex64) -> Complex64 {
        self.f.run(z, &self.values)
    }
    /// Evaluate with explicit parameter values (slot order).
    pub fn eval_with(&self, z: Complex64, params: &[Complex64]) -> Complex64 {
        self.f.run(z, params)
    }
}

impl ComplexFn {
    /// A complex function computed by Rust code instead of an expression.
    pub fn external(f: impl Fn(Complex64) -> Complex64 + Send + Sync + 'static) -> ComplexFn {
        ComplexFn {
            f: Cx::D(Box::new(move |z, _| f(z))),
            params: vec![],
            values: vec![],
        }
    }
}

/// Compile a complex expression in one variable (usually `z`).
pub fn compile_complex(node: &Node, var: &str) -> Result<ComplexFn, CompileError> {
    let mut c = ComplexCompiler {
        var: var.into(),
        params: vec![],
    };
    let f = c.k(node)?;
    let values = vec![Complex64::new(f64::NAN, f64::NAN); c.params.len()];
    Ok(ComplexFn {
        f,
        params: c.params,
        values,
    })
}
