//! Theorize native runtime: evaluates `th` cells (`docs/04-native-language.md`) into values
//! the engine holds itself, describes them (type, summary, facts), and answers queries
//! on them with `theorize-math`.
//!
//! Values are immutable and cheap to clone (`Arc` inside). Functions keep their
//! expression and are compiled with the current param values when evaluated, so a
//! moved param needs no re-parse.

pub mod reference;
use num_complex::Complex64 as C;
use serde_json::{Value as Json, json};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::ops::Range;
use std::sync::Arc;
use theorize_expr::{BinaryOp, Expr, Node, Stmt, TypeHint, UnaryOp};
use theorize_math::groups::{FiniteGroup, LayoutKind, Perm, Subgroup};
use theorize_math::linalg::Matrix;
use theorize_math::rings::{FiniteField, Zmod};
use theorize_schema::records::{CellOutput, CheckStatus, ErrorInfo};
use theorize_schema::session::{
    ArrayDType, ArrayRef, Fact, ParamDomain, ParamKind, ParamValue, Region, Scale, TypeRef,
};

// ── values ───────────────────────────────────────────────────────────────────

/// What kind of function a definition `f(…) = …` makes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FuncKind {
    /// ℝⁿ → ℝ
    Real,
    /// ℂ → ℂ
    Complex,
    /// ℝⁿ → ℝⁿ, a vector field
    Field,
    /// ℝⁿ → ℝⁿ iterated (`:=`)
    Map,
    /// ℝ → ℝᵏ, a parametrised curve
    Curve,
}

#[derive(Debug, Clone)]
pub struct FuncDef {
    pub name: String,
    pub vars: Vec<String>,
    /// Body with user functions inlined; params remain as free names. For a host
    /// function this is just the function's name.
    pub body: Node,
    pub kind: FuncKind,
    /// Param and numeric-object values captured at definition time, by name.
    pub env: BTreeMap<String, f64>,
    /// Set when the function's values come from a host (Python code with no native form).
    pub host: Option<HostFn>,
}

/// Evaluates a function that lives in a host, many points per call.
pub trait HostEval: Send + Sync {
    /// `points` is row-major `n × nvars` (complex functions: `n × 2`, re and im). Returns
    /// `n × dim` values (complex: `n × 2`), NaN where the function failed.
    fn eval_batch(&self, points: &[f64], n: usize) -> Result<Vec<f64>, String>;
}

/// A host function: how to evaluate it, and its output dimension.
#[derive(Clone)]
pub struct HostFn {
    pub eval: Arc<dyn HostEval>,
    pub dim: usize,
}

impl fmt::Debug for HostFn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "HostFn(dim={})", self.dim)
    }
}

impl FuncDef {
    /// A function whose values come from a host.
    pub fn hosted(name: &str, vars: Vec<String>, kind: FuncKind, host: HostFn) -> FuncDef {
        FuncDef {
            name: name.to_owned(),
            body: Node::new(Expr::Ident(name.to_owned()), 0..0),
            vars,
            kind,
            env: BTreeMap::new(),
            host: Some(host),
        }
    }

    /// Values at many points at once (one host call for host functions): `points` is
    /// row-major `n × nvars`, the result `n × dim` (complex: re, im pairs).
    pub fn sample(&self, points: &[f64], n: usize) -> Result<Vec<f64>, String> {
        if let Some(h) = &self.host {
            return h.eval.eval_batch(points, n);
        }
        let k = if self.kind == FuncKind::Complex {
            2
        } else {
            self.vars.len()
        };
        match self.kind {
            FuncKind::Complex => {
                let g = self.complex()?;
                Ok(points
                    .chunks(2)
                    .flat_map(|p| {
                        let z = g.eval(C::new(p[0], p[1]));
                        [z.re, z.im]
                    })
                    .collect())
            }
            FuncKind::Real => {
                let g = self.real()?;
                Ok(points.chunks(k).map(|p| g.eval(p)).collect())
            }
            _ => {
                let g = self.vector()?;
                Ok(points.chunks(k).flat_map(|p| g.eval(p)).collect())
            }
        }
    }
    fn lookup(&self) -> impl Fn(&str) -> Option<f64> + '_ {
        |n| self.env.get(n).copied()
    }

    pub fn real(&self) -> Result<theorize_expr::RealFn, String> {
        if let Some(h) = &self.host {
            let e = h.eval.clone();
            return Ok(theorize_expr::RealFn::external(self.vars.len(), move |x| {
                e.eval_batch(x, 1)
                    .ok()
                    .and_then(|v| v.first().copied())
                    .unwrap_or(f64::NAN)
            }));
        }
        let vars: Vec<&str> = self.vars.iter().map(String::as_str).collect();
        let mut f = theorize_expr::compile_real(&self.body, &vars).map_err(|e| e.to_string())?;
        f.bind_env(&self.lookup());
        Ok(f)
    }

    pub fn vector(&self) -> Result<theorize_expr::RealVecFn, String> {
        if let Some(h) = &self.host {
            let e = h.eval.clone();
            return Ok(theorize_expr::RealVecFn::external(
                self.vars.len(),
                h.dim,
                move |x, out| match e.eval_batch(x, 1) {
                    Ok(v) => {
                        for (o, y) in out.iter_mut().zip(v) {
                            *o = y;
                        }
                    }
                    Err(_) => out.fill(f64::NAN),
                },
            ));
        }
        let vars: Vec<&str> = self.vars.iter().map(String::as_str).collect();
        let mut f =
            theorize_expr::compile_real_vec(&self.body, &vars).map_err(|e| e.to_string())?;
        let names: Vec<String> = f.params().to_vec();
        for n in names {
            if let Some(v) = self.env.get(&n) {
                f.set_param(&n, *v);
            }
        }
        Ok(f)
    }

    pub fn complex(&self) -> Result<theorize_expr::ComplexFn, String> {
        if let Some(h) = &self.host {
            let e = h.eval.clone();
            return Ok(theorize_expr::ComplexFn::external(move |z| {
                match e.eval_batch(&[z.re, z.im], 1) {
                    Ok(v) if v.len() >= 2 => C::new(v[0], v[1]),
                    _ => C::new(f64::NAN, f64::NAN),
                }
            }));
        }
        let mut f =
            theorize_expr::compile_complex(&self.body, &self.vars[0]).map_err(|e| e.to_string())?;
        f.bind_env(&self.lookup());
        Ok(f)
    }

    /// The 2-D field as a closure (for the ODE routines).
    pub fn field2(&self) -> Result<impl Fn(f64, f64) -> (f64, f64) + use<>, String> {
        if self.vars.len() != 2 {
            return Err(format!("`{}` is not a 2-D field", self.name));
        }
        let f = self.vector()?;
        Ok(move |x: f64, y: f64| {
            let v = f.eval(&[x, y]);
            (v[0], v[1])
        })
    }
}

/// A native value.
#[derive(Clone)]
pub enum Value {
    Bool(bool),
    Int(i64),
    Real(f64),
    Complex(C),
    Str(Arc<str>),
    Tuple(Arc<Vec<Value>>),
    Matrix(Arc<Matrix>),
    Func(Arc<FuncDef>),
    Perm(Arc<Perm>),
    Group(Arc<FiniteGroup>),
    Elem(Arc<FiniteGroup>, usize),
    Subgroup(Arc<FiniteGroup>, Arc<Subgroup>),
    Zmod(Arc<Zmod>),
    Field(Arc<FiniteField>),
}

impl fmt::Debug for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.repr())
    }
}

fn fmt_real(x: f64) -> String {
    if x.is_finite() && x == x.round() && x.abs() < 1e15 {
        format!("{}", x as i64)
    } else if x.is_finite() {
        let s = format!("{:.6}", x);
        let s = s.trim_end_matches('0').trim_end_matches('.');
        if s == "-0" { "0".into() } else { s.into() }
    } else {
        format!("{x}")
    }
}

fn fmt_complex(z: C) -> String {
    if z.im.abs() < 1e-12 {
        return fmt_real(z.re);
    }
    let im = if (z.im.abs() - 1.0).abs() < 1e-12 {
        String::new()
    } else {
        fmt_real(z.im.abs())
    };
    if z.re.abs() < 1e-12 {
        return format!("{}{}i", if z.im < 0.0 { "-" } else { "" }, im);
    }
    format!(
        "{} {} {}i",
        fmt_real(z.re),
        if z.im < 0.0 { "-" } else { "+" },
        im
    )
}

impl Value {
    pub fn repr(&self) -> String {
        match self {
            Value::Bool(b) => b.to_string(),
            Value::Int(n) => n.to_string(),
            Value::Real(x) => fmt_real(*x),
            Value::Complex(z) => fmt_complex(*z),
            Value::Str(s) => format!("{s:?}"),
            Value::Tuple(xs) => format!(
                "({})",
                xs.iter().map(Value::repr).collect::<Vec<_>>().join(", ")
            ),
            Value::Matrix(m) => {
                let rows: Vec<String> = (0..m.rows())
                    .map(|i| {
                        (0..m.cols())
                            .map(|j| fmt_real(m.get(i, j).unwrap_or(f64::NAN)))
                            .collect::<Vec<_>>()
                            .join(", ")
                    })
                    .collect();
                format!("mat({})", rows.join("; "))
            }
            Value::Func(f) => format!("{}({})", f.name, f.vars.join(", ")),
            Value::Perm(p) => p.to_string(),
            Value::Group(g) => g.name().to_owned(),
            Value::Elem(g, i) => g.label(*i).to_owned(),
            Value::Subgroup(g, h) => g.subgroup_name(h),
            Value::Zmod(z) => format!("Z/{}", z.modulus()),
            Value::Field(f) => format!("GF({})", f.order()),
        }
    }

    pub fn type_name(&self) -> &'static str {
        match self {
            Value::Bool(_) => "Bool",
            Value::Int(_) => "Integer",
            Value::Real(_) => "Real",
            Value::Complex(_) => "Complex",
            Value::Str(_) => "Text",
            Value::Tuple(_) => "Vector",
            Value::Matrix(_) => "LinearMap",
            Value::Func(f) => match f.kind {
                FuncKind::Real => "RealFunction",
                FuncKind::Complex => "ComplexFunction",
                FuncKind::Field => "VectorField",
                FuncKind::Map => "Map",
                FuncKind::Curve => "Curve",
            },
            Value::Perm(_) => "Permutation",
            Value::Group(_) => "Group",
            Value::Elem(..) => "GroupElement",
            Value::Subgroup(..) => "Subgroup",
            Value::Zmod(_) => "Ring",
            Value::Field(_) => "Field",
        }
    }

    fn as_f64(&self) -> Option<f64> {
        match self {
            Value::Int(n) => Some(*n as f64),
            Value::Real(x) => Some(*x),
            Value::Complex(z) if z.im == 0.0 => Some(z.re),
            Value::Bool(b) => Some(*b as i64 as f64),
            _ => None,
        }
    }

    fn as_complex(&self) -> Option<C> {
        match self {
            Value::Complex(z) => Some(*z),
            other => other.as_f64().map(|x| C::new(x, 0.0)),
        }
    }

    fn as_int(&self) -> Option<i64> {
        match self {
            Value::Int(n) => Some(*n),
            Value::Real(x) if x.fract() == 0.0 && x.abs() < 9e15 => Some(*x as i64),
            _ => None,
        }
    }

    fn is_numeric(&self) -> bool {
        matches!(
            self,
            Value::Int(_) | Value::Real(_) | Value::Complex(_) | Value::Bool(_)
        )
    }
}

/// Real when the imaginary part vanishes.
fn num(z: C) -> Value {
    if z.im == 0.0 {
        Value::Real(z.re)
    } else {
        Value::Complex(z)
    }
}

// ── the environment the engine provides ──────────────────────────────────────

/// Names visible to a cell: params and objects defined by other cells.
pub trait Env {
    fn param(&self, name: &str) -> Option<ParamValue>;
    fn object(&self, name: &str) -> Option<Value>;
    /// The values of `names` from the scratchpad at `path` (`from path import …`),
    /// with the sliders they depend on. Environments without a workspace refuse.
    fn import(&self, path: &str, names: &[String]) -> Result<Imported, String> {
        let _ = names;
        Err(format!(
            "`from {path} import …` needs a workspace: imports aren't available here"
        ))
    }
}

/// What `from path import …` brings in: the named values, and the sliders they
/// depend on, which become this scratchpad's own copies (same name and range,
/// starting at the library's value).
#[derive(Debug, Clone, Default)]
pub struct Imported {
    pub values: BTreeMap<String, Value>,
    pub params: Vec<ParamDecl>,
    /// The value each slider had when the library was evaluated.
    pub param_values: BTreeMap<String, ParamValue>,
}

// ── static analysis ──────────────────────────────────────────────────────────

#[derive(Debug, Clone, Default)]
pub struct CellStatic {
    pub defines: Vec<String>,
    pub reads: BTreeSet<String>,
    /// Message and byte range within the cell source.
    pub diagnostics: Vec<(String, Option<Range<usize>>)>,
    /// The paper statements its claims cite, with byte ranges within the cell source.
    pub anchors: Vec<theorize_expr::Anchor>,
}

/// Anchors as written, without `@`.
fn anchor_keys(anchors: &[theorize_expr::Anchor]) -> Vec<String> {
    anchors.iter().map(|a| a.key()).collect()
}

pub fn analyse_cell(src: &str) -> CellStatic {
    let (stmts, diags) = theorize_expr::parse_cell(src);
    let mut out = CellStatic::default();
    let mut local: BTreeSet<String> = BTreeSet::new();
    for s in &stmts {
        if let Stmt::Check { anchors, .. } = s {
            out.anchors.extend(anchors.iter().cloned());
        }
        for n in theorize_expr::free_names(s) {
            if !local.contains(&n) {
                out.reads.insert(n);
            }
        }
        for n in theorize_expr::defined_names(s) {
            if local.contains(n) {
                out.diagnostics.push((
                    format!("`{n}` is defined twice in this cell"),
                    Some(s.span().clone()),
                ));
            }
            local.insert(n.to_owned());
            out.defines.push(n.to_owned());
        }
    }
    out.diagnostics
        .extend(diags.into_iter().map(|d| (d.message, Some(d.span))));
    out
}

// ── evaluation ───────────────────────────────────────────────────────────────

/// What an object needs beyond its value: type, summary, facts and capabilities.
#[derive(Debug, Clone)]
pub struct ObjectInfo {
    pub ty: TypeRef,
    pub summary: String,
    pub latex: Option<String>,
    pub facts: Vec<Fact>,
    pub views: Vec<String>,
    pub queries: Vec<String>,
    pub reads: BTreeSet<String>,
}

pub struct NativeObject {
    pub name: String,
    pub line: u32,
    pub value: Value,
    pub info: ObjectInfo,
}

#[derive(Debug, Clone)]
pub struct ParamDecl {
    pub name: String,
    pub kind: ParamKind,
    pub domain: ParamDomain,
    pub default: ParamValue,
    /// The scratchpad an imported slider comes from (`from lib/x import …`).
    pub from: Option<String>,
}

pub struct CheckEval {
    pub label: String,
    pub expr: String,
    pub status: CheckStatus,
    pub lhs: Option<String>,
    pub rhs: Option<String>,
    pub err: Option<f64>,
    pub tol: Option<f64>,
    pub message: Option<String>,
    /// The paper statements it cites (`lemma-2.1`, `paper:lemma-2.1`).
    pub anchors: Vec<String>,
    pub assume: bool,
}

pub struct CellEval {
    pub objects: Vec<NativeObject>,
    pub params: Vec<ParamDecl>,
    pub checks: Vec<CheckEval>,
    pub outputs: Vec<CellOutput>,
    pub error: Option<ErrorInfo>,
}

/// An evaluation error at a span of the cell source.
#[derive(Debug, Clone)]
pub struct EvalError {
    pub message: String,
    pub span: Range<usize>,
    pub hint: Option<String>,
}

type R<T> = Result<T, EvalError>;

fn err<T>(span: &Range<usize>, message: impl Into<String>) -> R<T> {
    Err(EvalError {
        message: message.into(),
        span: span.clone(),
        hint: None,
    })
}

fn line_of(src: &str, at: usize) -> u32 {
    src[..at.min(src.len())]
        .bytes()
        .filter(|b| *b == b'\n')
        .count() as u32
        + 1
}

/// Evaluate a `th` cell against `env`. Evaluation stops at the first error; what was
/// defined before it is kept.
pub fn run_cell(src: &str, env: &dyn Env) -> CellEval {
    let (stmts, diags) = theorize_expr::parse_cell(src);
    let mut out = CellEval {
        objects: vec![],
        params: vec![],
        checks: vec![],
        outputs: vec![],
        error: None,
    };
    if let Some(d) = diags
        .into_iter()
        .find(|d| d.severity == theorize_expr::Severity::Error)
    {
        out.error = Some(ErrorInfo {
            name: "SyntaxError".into(),
            message: d.message,
            traceback: vec![],
            cell: None,
            line: Some(line_of(src, d.span.start)),
            hint: None,
        });
        return out;
    }
    let mut cx = Cx {
        env,
        locals: BTreeMap::new(),
        local_params: BTreeMap::new(),
        group: None,
        unmet: None,
    };
    for stmt in &stmts {
        let line = line_of(src, stmt.span().start);
        let res = exec_stmt(&mut cx, stmt, src, line, &mut out);
        if let Err(e) = res {
            out.error = Some(ErrorInfo {
                name: "EvalError".into(),
                message: e.message,
                traceback: vec![],
                cell: None,
                line: Some(line_of(src, e.span.start)),
                hint: e.hint,
            });
            break;
        }
    }
    out
}

struct Cx<'a> {
    env: &'a dyn Env,
    locals: BTreeMap<String, Value>,
    /// Params declared in this cell, with their current values.
    local_params: BTreeMap<String, ParamValue>,
    /// Group whose generator names resolve as elements (inside `subgroup(G, …)` etc.).
    group: Option<Arc<FiniteGroup>>,
    /// The label of the first `assume` in this cell that didn't hold: later claims
    /// are about something that isn't an example.
    unmet: Option<String>,
}

impl Cx<'_> {
    fn lookup(&self, name: &str) -> Option<Value> {
        if let Some(v) = self.locals.get(name) {
            return Some(v.clone());
        }
        if let Some(p) = self
            .local_params
            .get(name)
            .cloned()
            .or_else(|| self.env.param(name))
        {
            return param_to_value(&p);
        }
        self.env.object(name)
    }

    /// Numeric values of every name a function body might read (params and numeric objects).
    fn capture(&self, body: &Node, bound: &[String]) -> BTreeMap<String, f64> {
        let bound: Vec<&str> = bound.iter().map(String::as_str).collect();
        let mut out = BTreeMap::new();
        for n in theorize_expr::params(body, &bound) {
            if let Some(x) = self.lookup(&n).and_then(|v| v.as_f64()) {
                out.insert(n, x);
            }
        }
        out
    }
}

fn param_to_value(p: &ParamValue) -> Option<Value> {
    Some(match p {
        ParamValue::Bool(b) => Value::Bool(*b),
        ParamValue::Number(x) => Value::Real(*x),
        ParamValue::Vector(v) if v.len() == 2 => Value::Complex(C::new(v[0], v[1])),
        ParamValue::Vector(v) => {
            Value::Tuple(Arc::new(v.iter().map(|x| Value::Real(*x)).collect()))
        }
        ParamValue::Text(s) => Value::Str(s.as_str().into()),
    })
}

fn exec_stmt(cx: &mut Cx<'_>, stmt: &Stmt, src: &str, line: u32, out: &mut CellEval) -> R<()> {
    match stmt {
        Stmt::Bind { name, value, span } => {
            if let Expr::Call { func, args, .. } = &value.expr
                && func == "param"
            {
                let decl = param_decl(cx, name, args, &value.span)?;
                let current = cx
                    .env
                    .param(name)
                    .filter(|v| param_in_domain(v, &decl.domain))
                    .unwrap_or_else(|| decl.default.clone());
                cx.local_params.insert(name.clone(), current);
                out.params.push(decl);
                return Ok(());
            }
            let v = eval(cx, value)?;
            let reads = theorize_expr::free_names(stmt);
            let info = describe(name, &v, reads);
            cx.locals.insert(name.clone(), v.clone());
            out.objects.push(NativeObject {
                name: name.clone(),
                line,
                value: v,
                info,
            });
            let _ = span;
            Ok(())
        }
        Stmt::Func {
            name,
            params,
            body,
            discrete,
            span,
        } => {
            let vars: Vec<String> = params.iter().map(|(n, _)| n.clone()).collect();
            let complex_hint = params
                .iter()
                .any(|(_, h)| matches!(h, Some(TypeHint::Complex)));
            let body = inline(cx, body, &vars)?;
            let tuple_len = match &body.expr {
                Expr::Tuple(xs) => Some(xs.len()),
                _ => None,
            };
            let kind = match tuple_len {
                Some(k) if k == vars.len() => {
                    if *discrete {
                        FuncKind::Map
                    } else {
                        FuncKind::Field
                    }
                }
                Some(_) if vars.len() == 1 => FuncKind::Curve,
                Some(k) => {
                    return err(
                        span,
                        format!(
                            "`{name}` takes {} variables but returns {k} components",
                            vars.len()
                        ),
                    );
                }
                None if complex_hint || (vars.len() == 1 && vars[0] == "z") => FuncKind::Complex,
                None if *discrete => FuncKind::Map,
                None => FuncKind::Real,
            };
            let def = FuncDef {
                name: name.clone(),
                vars: vars.clone(),
                env: cx.capture(&body, &vars),
                body,
                kind,
                host: None,
            };
            // Compile once now so errors show at definition.
            let compiled = match kind {
                FuncKind::Complex => def.complex().map(|_| ()),
                FuncKind::Field | FuncKind::Curve => def.vector().map(|_| ()),
                FuncKind::Map if tuple_len.is_some() => def.vector().map(|_| ()),
                _ => def.real().map(|_| ()),
            };
            if let Err(e) = compiled {
                return err(span, e);
            }
            let v = Value::Func(Arc::new(def));
            let reads = theorize_expr::free_names(stmt);
            let info = describe(name, &v, reads);
            cx.locals.insert(name.clone(), v.clone());
            out.objects.push(NativeObject {
                name: name.clone(),
                line,
                value: v,
                info,
            });
            Ok(())
        }
        Stmt::Import { path, names, span } => {
            let wanted: Vec<String> = names.iter().map(|(n, _)| n.clone()).collect();
            let imp = cx.env.import(path, &wanted).map_err(|message| EvalError {
                message,
                span: span.clone(),
                hint: None,
            })?;
            let clash =
                |cx: &Cx<'_>, n: &str| cx.locals.contains_key(n) || cx.local_params.contains_key(n);
            for mut decl in imp.params {
                // The same slider through two imports (say, two libraries built on a
                // third) is one slider here.
                if out
                    .params
                    .iter()
                    .any(|p| p.name == decl.name && p.from.is_some())
                {
                    continue;
                }
                if clash(cx, &decl.name) {
                    return err(
                        span,
                        format!(
                            "`{path}` brings the slider `{}`, which this cell already defines",
                            decl.name
                        ),
                    );
                }
                let current = imp
                    .param_values
                    .get(&decl.name)
                    .cloned()
                    .unwrap_or_else(|| decl.default.clone());
                cx.local_params.insert(decl.name.clone(), current);
                decl.from = Some(path.clone());
                out.params.push(decl);
            }
            for (name, local) in names {
                if cx.local_params.contains_key(name) && !imp.values.contains_key(name) {
                    // A slider: it came along above, under its own name.
                    if name != local {
                        return err(
                            span,
                            format!(
                                "`{name}` is a slider; sliders keep their name, so import it without `as`"
                            ),
                        );
                    }
                    continue;
                }
                let Some(v) = imp.values.get(name).cloned() else {
                    return err(span, format!("`{path}` didn't provide `{name}`"));
                };
                if clash(cx, local) {
                    return err(span, format!("`{local}` is already defined in this cell"));
                }
                let mut info = describe(local, &v, BTreeSet::new());
                info.summary = format!("{} (from {path})", info.summary);
                cx.locals.insert(local.clone(), v.clone());
                out.objects.push(NativeObject {
                    name: local.clone(),
                    line,
                    value: v,
                    info,
                });
            }
            Ok(())
        }
        Stmt::Check {
            expr,
            label,
            kwargs,
            over,
            assume,
            anchors,
            span,
        } => {
            let text = src[span.clone()]
                .trim()
                .trim_start_matches(if *assume { "assume" } else { "check" })
                .trim()
                .to_owned();
            let label = label.clone().unwrap_or_else(|| {
                text.split(", tol")
                    .next()
                    .unwrap_or(&text)
                    .trim()
                    .to_owned()
            });
            let mut tol = None;
            for (k, v) in kwargs {
                if k == "tol" {
                    tol = eval(cx, v)?.as_f64();
                }
            }
            if let Some(a) = &cx.unmet {
                out.checks.push(CheckEval {
                    label,
                    expr: text,
                    status: CheckStatus::Unmet,
                    lhs: None,
                    rhs: None,
                    err: None,
                    tol,
                    message: Some(format!("Not an example: the assumption “{a}” doesn't hold")),
                    anchors: anchor_keys(anchors),
                    assume: *assume,
                });
                return Ok(());
            }
            let mut c = match over {
                Some(o) => family_check(cx, expr, o, label, text, tol),
                None => check(cx, expr, label, text, tol),
            };
            c.anchors = anchor_keys(anchors);
            c.assume = *assume;
            if *assume {
                c.label = format!("assume {}", c.label);
                if c.status == CheckStatus::Fail {
                    c.status = CheckStatus::Unmet;
                    c.message =
                        Some("Doesn't hold: the claims after it aren't about an example".into());
                    cx.unmet = Some(c.label.trim_start_matches("assume ").to_owned());
                }
            }
            out.checks.push(c);
            Ok(())
        }
    }
}

/// The most members a family claim checks.
const FAMILY_LIMIT: usize = 100_000;

/// The members of a family: a list's items, a group's or subgroup's elements.
fn members(v: Value, sp: &Range<usize>) -> R<Vec<Value>> {
    let xs: Vec<Value> = match v {
        Value::Tuple(xs) => xs.iter().cloned().collect(),
        Value::Group(g) => (0..g.order()).map(|i| Value::Elem(g.clone(), i)).collect(),
        Value::Subgroup(g, h) => h
            .elements()
            .iter()
            .map(|&i| Value::Elem(g.clone(), i))
            .collect(),
        other => {
            return err(
                sp,
                format!(
                    "a claim runs over a list, a group or a subgroup, not {} \
                     (try groups(8), ints(1, 10) or (a, b, c))",
                    other.type_name()
                ),
            );
        }
    };
    if xs.len() > FAMILY_LIMIT {
        return err(
            sp,
            format!(
                "the family has {} members; a claim checks at most {FAMILY_LIMIT}",
                xs.len()
            ),
        );
    }
    Ok(xs)
}

/// How far a bound is from failing (`a <= b` → b − a), if the claim is a bound.
fn slack_of(expr: &Node, c: &CheckEval) -> Option<f64> {
    let Expr::Binary { op, .. } = &expr.expr else {
        return None;
    };
    let (a, b) = (
        c.lhs.as_ref()?.parse::<f64>().ok()?,
        c.rhs.as_ref()?.parse::<f64>().ok()?,
    );
    match op {
        BinaryOp::Le | BinaryOp::Lt => Some(b - a),
        BinaryOp::Ge | BinaryOp::Gt => Some(a - b),
        _ => None,
    }
}

/// `check expr for var in list if filter`: the claim for every member that meets the
/// filter. It fails at the first member it fails for (families list small members
/// first, so that is the smallest counterexample), and a bound reports its slack.
fn family_check(
    cx: &mut Cx<'_>,
    expr: &Node,
    over: &theorize_expr::Over,
    label: String,
    text: String,
    tol: Option<f64>,
) -> CheckEval {
    let mut c = CheckEval {
        label: label.clone(),
        expr: text.clone(),
        status: CheckStatus::Error,
        lhs: None,
        rhs: None,
        err: None,
        tol,
        message: None,
        anchors: Vec::new(),
        assume: false,
    };
    let all = match eval(cx, &over.list).and_then(|v| members(v, &over.list.span)) {
        Ok(xs) => xs,
        Err(e) => {
            c.message = Some(e.message);
            return c;
        }
    };
    let saved = cx.locals.remove(&over.var);
    let (mut checked, mut skipped) = (0usize, 0usize);
    let mut failures: Vec<(String, CheckEval)> = vec![];
    let mut slack: Option<(f64, Vec<String>)> = None;
    let mut worst_err: Option<f64> = None;
    let mut error: Option<String> = None;
    for x in all {
        let name = x.repr();
        cx.locals.insert(over.var.clone(), x);
        if let Some(f) = &over.filter {
            match eval(cx, f) {
                Ok(Value::Bool(true)) => {}
                Ok(Value::Bool(false)) => {
                    skipped += 1;
                    continue;
                }
                Ok(other) => {
                    error = Some(format!(
                        "the condition after “if” must be true or false, not {}",
                        other.type_name()
                    ));
                    break;
                }
                Err(e) => {
                    error = Some(format!("for {} = {name}: {}", over.var, e.message));
                    break;
                }
            }
        }
        checked += 1;
        let one = check(cx, expr, label.clone(), text.clone(), tol);
        match one.status {
            CheckStatus::Pass => {
                if let Some(e) = one.err {
                    worst_err = Some(worst_err.map_or(e, |w: f64| w.max(e)));
                }
                if let Some(s) = slack_of(expr, &one) {
                    match &mut slack {
                        Some((m, at)) if s == *m => at.push(name),
                        Some((m, _)) if s > *m => {}
                        _ => slack = Some((s, vec![name])),
                    }
                }
            }
            CheckStatus::Fail => failures.push((name, one)),
            _ => {
                error = Some(format!(
                    "for {} = {name}: {}",
                    over.var,
                    one.message
                        .unwrap_or_else(|| "the claim couldn't be checked".into())
                ));
                break;
            }
        }
    }
    cx.locals.remove(&over.var);
    if let Some(v) = saved {
        cx.locals.insert(over.var.clone(), v);
    }
    if let Some(e) = error {
        c.message = Some(e);
        return c;
    }
    let skipped_note = match skipped {
        0 => String::new(),
        1 => " (1 left out by the condition)".into(),
        k => format!(" ({k} left out by the condition)"),
    };
    if checked == 0 {
        c.status = CheckStatus::Unmet;
        c.message = Some("No member of the family meets the condition".into());
        return c;
    }
    if let Some((first, one)) = failures.first() {
        c.status = CheckStatus::Fail;
        c.lhs = one.lhs.clone();
        c.rhs = one.rhs.clone();
        c.err = one.err;
        let n = failures.len();
        let more = if n == 1 {
            String::new()
        } else {
            let rest: Vec<&str> = failures[1..].iter().take(5).map(|f| f.0.as_str()).collect();
            let etc = if n > 6 { ", …" } else { "" };
            format!("; also {}{etc}", rest.join(", "))
        };
        c.message = Some(format!(
            "Fails for {} = {first}{more}: {n} of {checked} fail{skipped_note}",
            over.var
        ));
        return c;
    }
    c.status = CheckStatus::Pass;
    c.err = worst_err;
    let mut msg = format!("Holds for all {checked}{skipped_note}");
    if let Some((m, at)) = slack {
        let shown: Vec<&str> = at.iter().take(6).map(String::as_str).collect();
        let etc = if at.len() > 6 { ", …" } else { "" };
        if m == 0.0 {
            msg += &format!("; tight for {}{etc}", shown.join(", "));
        } else {
            msg += &format!(
                "; least slack {}, for {}{etc}",
                fmt_real(m),
                shown.join(", ")
            );
        }
    }
    c.message = Some(msg);
    c
}

fn param_decl(cx: &mut Cx<'_>, name: &str, args: &[Node], span: &Range<usize>) -> R<ParamDecl> {
    let mut nums = Vec::new();
    let mut flags = Vec::new();
    for a in args {
        match &a.expr {
            Expr::Ident(s) if matches!(s.as_str(), "log" | "int" | "linear") => {
                flags.push(s.clone())
            }
            _ => nums.push(eval(cx, a)?.as_f64().ok_or_else(|| EvalError {
                message: "param(value, lo, hi) takes numbers".into(),
                span: a.span.clone(),
                hint: None,
            })?),
        }
    }
    let (v, lo, hi) = match nums.as_slice() {
        [v] => (*v, v - 1.0_f64.max(v.abs()), v + 1.0_f64.max(v.abs())),
        [v, lo, hi] => (*v, *lo, *hi),
        _ => {
            return err(
                span,
                "write param(value, lo, hi), optionally followed by `log` or `int`",
            );
        }
    };
    if lo >= hi || !(lo..=hi).contains(&v) {
        return err(
            span,
            format!("`{name}` needs lo < hi and lo ≤ value ≤ hi (got {v} in [{lo}, {hi}])"),
        );
    }
    let int = flags.iter().any(|f| f == "int");
    let (kind, domain) = if int {
        (
            ParamKind::Int,
            ParamDomain::Integers {
                lo: lo.ceil() as i64,
                hi: hi.floor() as i64,
            },
        )
    } else {
        let scale = if flags.iter().any(|f| f == "log") {
            Scale::Log
        } else {
            Scale::Linear
        };
        if scale == Scale::Log && lo <= 0.0 {
            return err(span, "a log-scale param needs lo > 0");
        }
        (
            ParamKind::Real,
            ParamDomain::Interval {
                lo,
                hi,
                scale,
                step: None,
            },
        )
    };
    Ok(ParamDecl {
        name: name.to_owned(),
        kind,
        domain,
        default: ParamValue::Number(if int { v.round() } else { v }),
        from: None,
    })
}

/// Whether a param value lies in its domain.
pub fn param_in_domain(v: &ParamValue, d: &ParamDomain) -> bool {
    match (v, d) {
        (ParamValue::Number(x), ParamDomain::Interval { lo, hi, .. }) => (*lo..=*hi).contains(x),
        (ParamValue::Number(x), ParamDomain::Integers { lo, hi }) => {
            x.fract() == 0.0 && (*lo as f64..=*hi as f64).contains(x)
        }
        (ParamValue::Vector(z), ParamDomain::Disc { radius }) => {
            z.len() == 2 && z[0].hypot(z[1]) <= *radius
        }
        (ParamValue::Vector(x), ParamDomain::Boxed { lo, hi }) => {
            x.len() == lo.len()
                && x.iter()
                    .zip(lo)
                    .zip(hi)
                    .all(|((x, l), h)| (*l..=*h).contains(x))
        }
        (v, ParamDomain::Options { options }) => {
            serde_json::to_value(v).is_ok_and(|j| options.contains(&j))
        }
        (ParamValue::Bool(_), _) => true,
        _ => false,
    }
}

/// Replace calls to user functions by their bodies (with arguments substituted), so
/// the expression compiler sees one closed formula.
fn inline(cx: &Cx<'_>, node: &Node, bound: &[String]) -> R<Node> {
    let mapped = |n: &Node| inline(cx, n, bound);
    let expr = match &node.expr {
        Expr::Call { func, args, kwargs } => {
            if !bound.contains(func)
                && let Some(Value::Func(f)) = cx.lookup(func)
            {
                if f.host.is_some() {
                    return err(
                        &node.span,
                        format!(
                            "`{func}` is Python code with no formula, so it can't be used inside another formula; call it on numbers instead"
                        ),
                    );
                }
                if args.len() != f.vars.len() {
                    return err(
                        &node.span,
                        format!(
                            "`{func}` takes {} arguments, got {}",
                            f.vars.len(),
                            args.len()
                        ),
                    );
                }
                let args: Vec<Node> = args.iter().map(mapped).collect::<R<_>>()?;
                let mut body = f.body.clone();
                // Bake in the callee's captured values so its params resolve.
                for (k, v) in &f.env {
                    body = substitute(&body, k, &Node::real(*v));
                }
                return Ok(substitute_all(&body, &f.vars, &args));
            }
            Expr::Call {
                func: func.clone(),
                args: args.iter().map(mapped).collect::<R<_>>()?,
                kwargs: kwargs.clone(),
            }
        }
        Expr::Unary { op, arg } => Expr::Unary {
            op: *op,
            arg: Box::new(mapped(arg)?),
        },
        Expr::Binary { op, lhs, rhs } => Expr::Binary {
            op: *op,
            lhs: Box::new(mapped(lhs)?),
            rhs: Box::new(mapped(rhs)?),
        },
        Expr::Tuple(xs) => Expr::Tuple(xs.iter().map(mapped).collect::<R<_>>()?),
        Expr::Abs(x) => Expr::Abs(Box::new(mapped(x)?)),
        other => other.clone(),
    };
    Ok(Node::new(expr, node.span.clone()))
}

fn substitute(node: &Node, name: &str, with: &Node) -> Node {
    substitute_all(node, &[name.to_owned()], std::slice::from_ref(with))
}

/// Simultaneous substitution of `names[i]` by `with[i]`.
fn substitute_all(node: &Node, names: &[String], with: &[Node]) -> Node {
    let go = |n: &Node| substitute_all(n, names, with);
    let expr = match &node.expr {
        Expr::Ident(s) => {
            if let Some(i) = names.iter().position(|n| n == s) {
                return Node::new(Expr::Tuple(vec![with[i].clone()]), node.span.clone())
                    .unwrap_paren();
            }
            return node.clone();
        }
        Expr::Call { func, args, kwargs } => Expr::Call {
            func: func.clone(),
            args: args.iter().map(go).collect(),
            kwargs: kwargs.iter().map(|(k, v)| (k.clone(), go(v))).collect(),
        },
        Expr::Unary { op, arg } => Expr::Unary {
            op: *op,
            arg: Box::new(go(arg)),
        },
        Expr::Binary { op, lhs, rhs } => Expr::Binary {
            op: *op,
            lhs: Box::new(go(lhs)),
            rhs: Box::new(go(rhs)),
        },
        Expr::Tuple(xs) => Expr::Tuple(xs.iter().map(go).collect()),
        Expr::Matrix(rows) => {
            Expr::Matrix(rows.iter().map(|r| r.iter().map(go).collect()).collect())
        }
        Expr::Abs(x) => Expr::Abs(Box::new(go(x))),
        other => other.clone(),
    };
    Node::new(expr, node.span.clone())
}

trait UnwrapParen {
    fn unwrap_paren(self) -> Node;
}

impl UnwrapParen for Node {
    /// A one-element tuple is just grouping.
    fn unwrap_paren(self) -> Node {
        match self.expr {
            Expr::Tuple(mut xs) if xs.len() == 1 => xs.pop().expect("one element"),
            other => Node::new(other, self.span),
        }
    }
}

fn eval(cx: &mut Cx<'_>, n: &Node) -> R<Value> {
    let sp = &n.span;
    match &n.expr {
        Expr::Int(k) => Ok(Value::Int(*k)),
        Expr::Real(x) => Ok(Value::Real(*x)),
        Expr::Str(s) => Ok(Value::Str(s.as_str().into())),
        Expr::Ident(name) => ident(cx, name, sp),
        Expr::Tuple(xs) => {
            let vs: Vec<Value> = xs.iter().map(|x| eval(cx, x)).collect::<R<_>>()?;
            Ok(if vs.len() == 1 {
                vs.into_iter().next().expect("one")
            } else {
                Value::Tuple(Arc::new(vs))
            })
        }
        Expr::Matrix(rows) => {
            let mut data: Vec<Vec<f64>> = Vec::with_capacity(rows.len());
            for r in rows {
                let mut row = Vec::with_capacity(r.len());
                for x in r {
                    let v = eval(cx, x)?;
                    row.push(v.as_f64().ok_or_else(|| EvalError {
                        message: format!(
                            "matrix entries must be real numbers, not {}",
                            v.type_name()
                        ),
                        span: x.span.clone(),
                        hint: None,
                    })?);
                }
                data.push(row);
            }
            Matrix::from_rows(&data)
                .map(|m| Value::Matrix(Arc::new(m)))
                .or_else(|e| err(sp, e.to_string()))
        }
        Expr::Cycles(cycles) => {
            let mut p = Perm::identity();
            for c in cycles.iter().rev() {
                let pts: Vec<usize> = c.iter().map(|&k| (k as usize).saturating_sub(1)).collect();
                if c.iter().any(|&k| k < 1) {
                    return err(sp, "cycle entries start at 1");
                }
                let q = Perm::cycle(&pts).or_else(|e| err(sp, e.to_string()))?;
                p = &q * &p;
            }
            if let Some(g) = cx.group.clone()
                && let Some(i) = g.element(&p.to_string())
            {
                return Ok(Value::Elem(g, i));
            }
            Ok(Value::Perm(Arc::new(p)))
        }
        Expr::Abs(x) => {
            let v = eval(cx, x)?;
            match v {
                Value::Matrix(m) => m.det().map(Value::Real).or_else(|e| err(sp, e.to_string())),
                Value::Group(g) => Ok(Value::Int(g.order() as i64)),
                Value::Subgroup(_, h) => Ok(Value::Int(h.order() as i64)),
                Value::Tuple(xs) => Ok(Value::Real(
                    xs.iter()
                        .filter_map(|x| x.as_complex())
                        .map(|z| z.norm_sqr())
                        .sum::<f64>()
                        .sqrt(),
                )),
                other => match other.as_complex() {
                    Some(z) => Ok(Value::Real(z.norm())),
                    None => err(sp, format!("|…| is not defined for {}", other.type_name())),
                },
            }
        }
        Expr::Unary {
            op: UnaryOp::Neg,
            arg,
        } => {
            let v = eval(cx, arg)?;
            match v {
                Value::Int(k) => Ok(Value::Int(-k)),
                Value::Matrix(m) => Ok(Value::Matrix(Arc::new(m.scale(-1.0)))),
                Value::Elem(g, i) if g.label(g.element("-1").unwrap_or(usize::MAX)).is_empty() => {
                    Ok(Value::Elem(g, i))
                }
                Value::Elem(g, i) => match g.element("-1") {
                    Some(m) => Ok(Value::Elem(g.clone(), g.mul(m, i))),
                    None => err(sp, "this group has no −1"),
                },
                other => other
                    .as_complex()
                    .map(|z| num(-z))
                    .ok_or(())
                    .or_else(|_| err(sp, format!("cannot negate {}", other.type_name()))),
            }
        }
        Expr::Binary { op, lhs, rhs } => {
            if op.is_comparison() {
                let (a, b) = (eval(cx, lhs)?, eval(cx, rhs)?);
                return compare(*op, &a, &b, None, sp).map(|(ok, _)| Value::Bool(ok));
            }
            let a = eval(cx, lhs)?;
            // Group context flows into the right operand of G / H and products of elements.
            let saved = cx.group.clone();
            if let Value::Group(g) | Value::Elem(g, _) = &a {
                cx.group = Some(g.clone());
            }
            let b = eval(cx, rhs);
            cx.group = saved;
            binary(*op, a, b?, sp)
        }
        Expr::Call { func, args, kwargs } => call(cx, func, args, kwargs, sp),
        Expr::Index { base, args } => {
            // `v[i]`, `A[i, j]`: entries, counted from 1 as in maths.
            if let Ok(b) = eval(cx, base)
                && matches!(b, Value::Tuple(_) | Value::Matrix(_))
            {
                let mut idx = Vec::new();
                for a in args {
                    let v = eval(cx, a)?;
                    match v.as_int() {
                        Some(i) if i >= 1 => idx.push(i as usize - 1),
                        _ => return err(sp, "indices are whole numbers from 1"),
                    }
                }
                return match (&b, idx.as_slice()) {
                    (Value::Tuple(xs), [i]) => xs.get(*i).cloned().map_or_else(
                        || {
                            err(
                                sp,
                                format!("index {} is past the end ({} entries)", i + 1, xs.len()),
                            )
                        },
                        Ok,
                    ),
                    (Value::Matrix(m), [i, j]) => m.get(*i, *j).map(real_value).map_or_else(
                        || {
                            err(
                                sp,
                                format!(
                                    "entry ({}, {}) is outside the {}×{} matrix",
                                    i + 1,
                                    j + 1,
                                    m.rows(),
                                    m.cols()
                                ),
                            )
                        },
                        Ok,
                    ),
                    (Value::Matrix(m), [i]) if m.cols() == 1 || m.rows() == 1 => {
                        let k = *i;
                        let x = if m.cols() == 1 {
                            m.get(k, 0)
                        } else {
                            m.get(0, k)
                        };
                        x.map(real_value)
                            .map_or_else(|| err(sp, "index past the end"), Ok)
                    }
                    (Value::Matrix(_), _) => err(sp, "a matrix entry is A[row, column]"),
                    _ => err(sp, "a vector entry is v[i]"),
                };
            }
            // ZZ[i], ZZ[w]: rings of integers (P0 exposes them by name only).
            let _ = (base, args);
            err(
                sp,
                "rings like ZZ[i] are not available as values yet (P0); use the Rings explorer",
            )
        }
        Expr::Over { .. } => err(
            sp,
            "polynomials `… over GF(p)` are not available as values yet (P0)",
        ),
    }
}

fn ident(cx: &mut Cx<'_>, name: &str, sp: &Range<usize>) -> R<Value> {
    if let Some(v) = cx.lookup(name) {
        return Ok(v);
    }
    match name {
        "pi" => return Ok(Value::Real(std::f64::consts::PI)),
        // Inside a group (`order(D4, e)`) `e` is the identity.
        "e" if cx.group.is_none() => return Ok(Value::Real(std::f64::consts::E)),
        "oo" => return Ok(Value::Real(f64::INFINITY)),
        "true" => return Ok(Value::Bool(true)),
        "false" => return Ok(Value::Bool(false)),
        "Q8" => return Ok(Value::Group(Arc::new(FiniteGroup::quaternion()))),
        "V4" => return Ok(Value::Group(Arc::new(FiniteGroup::klein()))),
        _ => {}
    }
    if let Some(g) = &cx.group
        && let Some(i) = g.element(name)
    {
        return Ok(Value::Elem(g.clone(), i));
    }
    if name == "e" {
        return Ok(match &cx.group {
            Some(g) => Value::Elem(g.clone(), g.identity()),
            None => Value::Real(std::f64::consts::E),
        });
    }
    if name == "i" {
        return Ok(Value::Complex(C::new(0.0, 1.0)));
    }
    Err(EvalError {
        message: format!("`{name}` is not defined"),
        span: sp.clone(),
        hint: Some(
            "define it in a cell above, e.g. `".to_owned() + name + " = …`, or declare a param",
        ),
    })
}

fn binary(op: BinaryOp, a: Value, b: Value, sp: &Range<usize>) -> R<Value> {
    use BinaryOp::*;
    match (&a, &b) {
        (Value::Int(x), Value::Int(y)) => {
            let r = match op {
                Add => x.checked_add(*y),
                Sub => x.checked_sub(*y),
                Mul | Cross => x.checked_mul(*y),
                Div => {
                    return if *y == 0 {
                        err(sp, "division by zero")
                    } else if x % y == 0 {
                        Ok(Value::Int(x / y))
                    } else {
                        Ok(Value::Real(*x as f64 / *y as f64))
                    };
                }
                Pow if *y >= 0 => u32::try_from(*y).ok().and_then(|e| x.checked_pow(e)),
                Pow => return Ok(Value::Real((*x as f64).powf(*y as f64))),
                _ => None,
            };
            return Ok(r.map(Value::Int).unwrap_or_else(|| {
                let (x, y) = (*x as f64, *y as f64);
                Value::Real(match op {
                    Add => x + y,
                    Sub => x - y,
                    Pow => x.powf(y),
                    _ => x * y,
                })
            }));
        }
        (Value::Matrix(m), Value::Matrix(n)) => {
            let r = match op {
                Add => m.add(n),
                Sub => m.sub(n),
                Mul => m.matmul(n),
                _ => return err(sp, format!("`{}` is not defined for matrices", op.symbol())),
            };
            return r
                .map(|m| Value::Matrix(Arc::new(m)))
                .or_else(|e| err(sp, e.to_string()));
        }
        (Value::Matrix(m), s) | (s, Value::Matrix(m))
            if s.as_f64().is_some() && matches!(op, Mul) =>
        {
            return Ok(Value::Matrix(Arc::new(
                m.scale(s.as_f64().expect("checked")),
            )));
        }
        (Value::Matrix(m), k) if matches!(op, Pow) => {
            let Some(k) = k.as_int() else {
                return err(sp, "matrix powers need an integer exponent");
            };
            let base = if k < 0 {
                m.inverse().or_else(|e| err(sp, e.to_string()))?
            } else {
                (**m).clone()
            };
            let mut acc = Matrix::identity(m.rows());
            for _ in 0..k.unsigned_abs() {
                acc = acc.matmul(&base).or_else(|e| err(sp, e.to_string()))?;
            }
            return Ok(Value::Matrix(Arc::new(acc)));
        }
        (Value::Elem(g, x), Value::Elem(h, y)) if Arc::ptr_eq(g, h) && matches!(op, Mul) => {
            return Ok(Value::Elem(g.clone(), g.mul(*x, *y)));
        }
        (Value::Elem(g, x), k) if matches!(op, Pow) => {
            let Some(k) = k.as_int() else {
                return err(sp, "element powers need an integer exponent");
            };
            return Ok(Value::Elem(g.clone(), g.pow(*x, k)));
        }
        (Value::Perm(p), Value::Perm(q)) if matches!(op, Mul) => {
            return Ok(Value::Perm(Arc::new(&**p * &**q)));
        }
        (Value::Perm(p), k) if matches!(op, Pow) => {
            let Some(k) = k.as_int() else {
                return err(sp, "permutation powers need an integer exponent");
            };
            return Ok(Value::Perm(Arc::new(p.pow(k))));
        }
        (Value::Group(g), Value::Group(h)) if matches!(op, Mul | Cross) => {
            return FiniteGroup::direct_product(g, h)
                .map(|p| Value::Group(Arc::new(p)))
                .or_else(|e| err(sp, e.to_string()));
        }
        (Value::Group(g), Value::Subgroup(g2, h)) if matches!(op, Div) && Arc::ptr_eq(g, g2) => {
            return g
                .quotient(h)
                .map(|q| Value::Group(Arc::new(q)))
                .or_else(|e| err(sp, e.to_string()));
        }
        (Value::Group(g), Value::Elem(g2, x)) if matches!(op, Div) && Arc::ptr_eq(g, g2) => {
            let h = g.subgroup(&[*x]);
            return g
                .quotient(&h)
                .map(|q| Value::Group(Arc::new(q)))
                .or_else(|e| err(sp, e.to_string()));
        }
        (Value::Tuple(xs), Value::Tuple(ys)) if matches!(op, Add | Sub) && xs.len() == ys.len() => {
            let v: Vec<Value> = xs
                .iter()
                .cloned()
                .zip(ys.iter().cloned())
                .map(|(x, y)| binary(op, x, y, sp))
                .collect::<R<_>>()?;
            return Ok(Value::Tuple(Arc::new(v)));
        }
        // A matrix acts on a vector written as a tuple: `A * (x, y)`.
        (Value::Matrix(m), Value::Tuple(xs)) if matches!(op, Mul) => {
            let v: Option<Vec<f64>> = xs.iter().map(Value::as_f64).collect();
            let Some(v) = v else {
                return err(sp, "a matrix acts on vectors of real numbers");
            };
            if v.len() != m.cols() {
                return err(
                    sp,
                    format!(
                        "a {}×{} matrix acts on vectors with {} entries, not {}",
                        m.rows(),
                        m.cols(),
                        m.cols(),
                        v.len()
                    ),
                );
            }
            let out = m.matvec(&v).or_else(|e| err(sp, e.to_string()))?;
            return Ok(Value::Tuple(Arc::new(
                out.into_iter().map(real_value).collect(),
            )));
        }
        (Value::Tuple(xs), s) if s.is_numeric() && matches!(op, Div) => {
            let v: Vec<Value> = xs
                .iter()
                .cloned()
                .map(|x| binary(op, x, s.clone(), sp))
                .collect::<R<_>>()?;
            return Ok(Value::Tuple(Arc::new(v)));
        }
        (s, Value::Tuple(ys)) | (Value::Tuple(ys), s) if s.is_numeric() && matches!(op, Mul) => {
            let v: Vec<Value> = ys
                .iter()
                .cloned()
                .map(|y| binary(op, s.clone(), y, sp))
                .collect::<R<_>>()?;
            return Ok(Value::Tuple(Arc::new(v)));
        }
        _ => {}
    }
    let (Some(x), Some(y)) = (a.as_complex(), b.as_complex()) else {
        return err(
            sp,
            format!(
                "`{}` is not defined for {} and {}",
                op.symbol(),
                a.type_name(),
                b.type_name()
            ),
        );
    };
    let z = match op {
        Add => x + y,
        Sub => x - y,
        Mul | Cross => x * y,
        Div => {
            if y == C::new(0.0, 0.0) {
                return err(sp, "division by zero");
            }
            x / y
        }
        Pow => {
            if x.im == 0.0 && y.im == 0.0 && (x.re >= 0.0 || y.re.fract() == 0.0) {
                C::new(x.re.powf(y.re), 0.0)
            } else {
                theorize_expr::functions::cpow(x, y)
            }
        }
        _ => return err(sp, "unsupported operator"),
    };
    Ok(num(z))
}

/// Compare two values; returns (holds, error magnitude when numeric).
fn compare(
    op: BinaryOp,
    a: &Value,
    b: &Value,
    tol: Option<f64>,
    sp: &Range<usize>,
) -> R<(bool, Option<f64>)> {
    use BinaryOp::*;
    let approx = matches!(op, Approx);
    let eq = |a: &Value, b: &Value| -> R<(bool, Option<f64>)> {
        match (a, b) {
            (Value::Int(x), Value::Int(y)) if !approx => Ok((x == y, Some((x - y).abs() as f64))),
            (Value::Matrix(m), Value::Matrix(n)) => {
                if m.rows() != n.rows() || m.cols() != n.cols() {
                    return Ok((false, None));
                }
                let d = m.sub(n).map(|d| d.norm_fro()).unwrap_or(f64::INFINITY);
                let scale = m.norm_fro().max(n.norm_fro()).max(1.0);
                Ok((d.is_finite() && d <= tol.unwrap_or(1e-9) * scale, Some(d)))
            }
            (Value::Elem(g, x), Value::Elem(h, y)) => Ok((Arc::ptr_eq(g, h) && x == y, None)),
            (Value::Perm(p), Value::Perm(q)) => {
                let n = p.degree().max(q.degree());
                Ok((p.images(n) == q.images(n), None))
            }
            (Value::Group(g), Value::Group(h)) => {
                // Groups compare up to isomorphism, as identified.
                let (ig, ih) = (g.identify(), h.identify());
                Ok((
                    g.order() == h.order() && ig.certain && ih.certain && ig.name == ih.name,
                    None,
                ))
            }
            (Value::Subgroup(g, x), Value::Subgroup(h, y)) => {
                Ok((Arc::ptr_eq(g, h) && x.elements() == y.elements(), None))
            }
            (Value::Tuple(xs), Value::Tuple(ys)) => {
                if xs.len() != ys.len() {
                    return Ok((false, None));
                }
                let mut worst: f64 = 0.0;
                for (x, y) in xs.iter().zip(ys.iter()) {
                    let (ok, e) = compare(op, x, y, tol, sp)?;
                    if !ok {
                        return Ok((false, e));
                    }
                    worst = worst.max(e.unwrap_or(0.0));
                }
                Ok((true, Some(worst)))
            }
            (Value::Str(x), Value::Str(y)) => Ok((x == y, None)),
            (Value::Bool(x), Value::Bool(y)) => Ok((x == y, None)),
            // `"false" == false`: a wrong answer, not an error.
            (Value::Str(_), Value::Bool(_)) | (Value::Bool(_), Value::Str(_)) => Ok((false, None)),
            _ => match (a.as_complex(), b.as_complex()) {
                (Some(x), Some(y)) => {
                    let d = (x - y).norm();
                    let scale = x.norm().max(y.norm()).max(1.0);
                    let t = tol.unwrap_or(if approx { 1e-9 } else { 1e-12 });
                    // Infinity is not close to anything finite (inf ≤ tol·inf would say so).
                    Ok((x == y || (d.is_finite() && d <= t * scale), Some(d)))
                }
                _ => err(
                    sp,
                    format!("cannot compare {} with {}", a.type_name(), b.type_name()),
                ),
            },
        }
    };
    match op {
        Eq | Approx => eq(a, b),
        Ne => eq(a, b).map(|(ok, e)| (!ok, e)),
        Lt | Le | Gt | Ge => {
            let (Some(x), Some(y)) = (a.as_f64(), b.as_f64()) else {
                return err(sp, format!("`{}` compares real numbers", op.symbol()));
            };
            let ok = match op {
                Lt => x < y,
                Le => x <= y,
                Gt => x > y,
                _ => x >= y,
            };
            Ok((ok, None))
        }
        _ => err(sp, "not a comparison"),
    }
}

fn check(cx: &mut Cx<'_>, expr: &Node, label: String, text: String, tol: Option<f64>) -> CheckEval {
    let mut c = CheckEval {
        label,
        expr: text,
        status: CheckStatus::Error,
        lhs: None,
        rhs: None,
        err: None,
        tol,
        message: None,
        anchors: Vec::new(),
        assume: false,
    };
    let res = (|| -> R<()> {
        if let Expr::Binary { op, lhs, rhs } = &expr.expr
            && op.is_comparison()
        {
            let (a, b) = (eval(cx, lhs)?, eval(cx, rhs)?);
            c.lhs = Some(a.repr());
            c.rhs = Some(b.repr());
            let (ok, e) = compare(*op, &a, &b, tol, &expr.span)?;
            c.err = e;
            c.status = if ok {
                CheckStatus::Pass
            } else {
                CheckStatus::Fail
            };
            return Ok(());
        }
        let v = eval(cx, expr)?;
        c.lhs = Some(v.repr());
        c.status = match v {
            Value::Bool(true) => CheckStatus::Pass,
            Value::Bool(false) => CheckStatus::Fail,
            other => {
                return err(
                    &expr.span,
                    format!(
                        "a claim must be a comparison or true/false, not {}",
                        other.type_name()
                    ),
                );
            }
        };
        Ok(())
    })();
    if let Err(e) = res {
        c.status = CheckStatus::Error;
        c.message = Some(e.message);
    }
    c
}

// ── builtin calls ────────────────────────────────────────────────────────────

fn call(
    cx: &mut Cx<'_>,
    func: &str,
    args: &[Node],
    kwargs: &[(String, Node)],
    sp: &Range<usize>,
) -> R<Value> {
    // User functions: evaluate numerically at the given point.
    if let Some(Value::Func(f)) = cx.lookup(func) {
        let vals: Vec<Value> = args.iter().map(|a| eval(cx, a)).collect::<R<_>>()?;
        return apply_func(&f, &vals, sp);
    }

    // Group-aware calls evaluate their later arguments with the group in scope.
    let group_scoped = matches!(
        func,
        "subgroup"
            | "order"
            | "normal"
            | "index"
            | "centralizer"
            | "centraliser"
            | "conj"
            | "cosets"
            | "elem"
    );
    let mut vals = Vec::with_capacity(args.len());
    let saved = cx.group.clone();
    for (i, a) in args.iter().enumerate() {
        // `d(f, x)`: the variable is a name, not a value.
        if func == "d" && i == 1 && matches!(&a.expr, Expr::Ident(n) if cx.lookup(n).is_none()) {
            vals.push(Value::Bool(false));
            continue;
        }
        let v = eval(cx, a)?;
        if group_scoped && let Value::Group(g) | Value::Subgroup(g, _) = &v {
            cx.group = Some(g.clone());
        }
        vals.push(v);
    }
    cx.group = saved;
    let _ = kwargs;

    let arity = |n: usize| -> R<()> {
        if vals.len() == n {
            Ok(())
        } else {
            err(
                sp,
                format!(
                    "`{func}` takes {n} argument{}",
                    if n == 1 { "" } else { "s" }
                ),
            )
        }
    };
    let int_arg = |i: usize| -> R<i64> {
        vals.get(i)
            .and_then(Value::as_int)
            .ok_or_else(|| EvalError {
                message: format!("`{func}` needs an integer"),
                span: sp.clone(),
                hint: None,
            })
    };
    let usize_arg = |i: usize| -> R<usize> {
        let k = int_arg(i)?;
        usize::try_from(k).map_err(|_| EvalError {
            message: format!("`{func}` needs a non-negative integer"),
            span: sp.clone(),
            hint: None,
        })
    };
    let matrix_arg = || -> R<Arc<Matrix>> {
        match vals.first() {
            Some(Value::Matrix(m)) => Ok(m.clone()),
            _ => err(sp, format!("`{func}` needs a matrix")),
        }
    };
    let group_arg = |i: usize| -> R<Arc<FiniteGroup>> {
        match vals.get(i) {
            Some(Value::Group(g)) => Ok(g.clone()),
            _ => err(sp, format!("`{func}` needs a group")),
        }
    };
    let ge = |r: Result<FiniteGroup, theorize_math::groups::GroupError>| {
        r.map(|g| Value::Group(Arc::new(g)))
            .or_else(|e| err(sp, e.to_string()))
    };

    match func {
        // families
        "groups" => {
            arity(1)?;
            let n = usize_arg(0)?;
            if n > 15 {
                return err(sp, "groups(n) lists every group up to order 15 for now");
            }
            small_groups(n)
                .map(|gs| {
                    Value::Tuple(Arc::new(
                        gs.into_iter().map(|g| Value::Group(Arc::new(g))).collect(),
                    ))
                })
                .or_else(|e| err(sp, e.to_string()))
        }
        "ints" => {
            arity(2)?;
            let (Some(a), Some(b)) = (vals[0].as_int(), vals[1].as_int()) else {
                return err(sp, "ints(a, b) takes two integers");
            };
            if b >= a && (b - a) as u64 >= FAMILY_LIMIT as u64 {
                return err(
                    sp,
                    format!("ints(a, b) lists at most {FAMILY_LIMIT} integers"),
                );
            }
            Ok(Value::Tuple(Arc::new((a..=b).map(Value::Int).collect())))
        }
        // groups
        "Z" | "C" => {
            arity(1)?;
            ge(FiniteGroup::cyclic(usize_arg(0)?))
        }
        "D" => {
            arity(1)?;
            ge(FiniteGroup::dihedral(usize_arg(0)?))
        }
        "S" => {
            arity(1)?;
            ge(FiniteGroup::symmetric(usize_arg(0)?))
        }
        "A" => {
            arity(1)?;
            ge(FiniteGroup::alternating(usize_arg(0)?))
        }
        "Dic" => {
            arity(1)?;
            ge(FiniteGroup::dicyclic(usize_arg(0)?))
        }
        "group" => {
            let mut perms = Vec::new();
            for v in &vals {
                match v {
                    Value::Perm(p) => perms.push((**p).clone()),
                    _ => {
                        return err(
                            sp,
                            "group(…) takes permutations in cycle notation, e.g. group((1 2 3), (1 2))",
                        );
                    }
                }
            }
            ge(FiniteGroup::from_permutations(&perms))
        }
        "subgroup" => {
            let g = group_arg(0)?;
            let mut gens = Vec::new();
            for v in &vals[1..] {
                gens.push(as_element(&g, v, sp)?);
            }
            Ok(Value::Subgroup(g.clone(), Arc::new(g.subgroup(&gens))))
        }
        "center" | "centre" => {
            let g = group_arg(0)?;
            Ok(Value::Subgroup(g.clone(), Arc::new(g.centre())))
        }
        "derived" | "commutator" if vals.len() == 1 => {
            let g = group_arg(0)?;
            Ok(Value::Subgroup(g.clone(), Arc::new(g.derived_subgroup())))
        }
        "order" => match vals.as_slice() {
            [Value::Group(g)] => Ok(Value::Int(g.order() as i64)),
            [Value::Subgroup(_, h)] => Ok(Value::Int(h.order() as i64)),
            [Value::Elem(g, x)] => Ok(Value::Int(g.element_order(*x) as i64)),
            [Value::Perm(p)] => Ok(p
                .order()
                .to_string()
                .parse()
                .map(Value::Int)
                .unwrap_or(Value::Real(f64::INFINITY))),
            [Value::Zmod(z)] => Ok(Value::Int(z.modulus() as i64)),
            [Value::Field(f)] => Ok(f
                .order()
                .to_string()
                .parse()
                .map(Value::Int)
                .unwrap_or(Value::Real(f64::INFINITY))),
            [Value::Group(g), x] => Ok(Value::Int(g.element_order(as_element(g, x, sp)?) as i64)),
            _ => err(sp, "order(…) takes a group, subgroup, element or ring"),
        },
        "abelian" => match vals.as_slice() {
            [Value::Group(g)] => Ok(Value::Bool(g.is_abelian())),
            [Value::Subgroup(g, h)] => Ok(Value::Bool(g.is_abelian_subgroup(h))),
            _ => err(sp, "abelian(…) takes a group or subgroup"),
        },
        "cyclic" => {
            let g = group_arg(0)?;
            Ok(Value::Bool(g.is_cyclic()))
        }
        "solvable" => {
            let g = group_arg(0)?;
            Ok(Value::Bool(g.is_solvable()))
        }
        "nilpotent" => {
            let g = group_arg(0)?;
            Ok(Value::Bool(g.is_nilpotent()))
        }
        "normal" => match vals.as_slice() {
            [Value::Subgroup(g, h)] | [Value::Subgroup(g, h), Value::Group(_)] => {
                Ok(Value::Bool(g.is_normal(h)))
            }
            _ => err(sp, "normal(H) or normal(H, G) takes a subgroup"),
        },
        "index" => match vals.as_slice() {
            [Value::Subgroup(g, h)] | [Value::Group(_), Value::Subgroup(g, h)] => {
                Ok(Value::Int(g.index(h) as i64))
            }
            _ => err(sp, "index(G, H) takes a group and a subgroup"),
        },
        "classes" => {
            let g = group_arg(0)?;
            Ok(Value::Int(g.conjugacy_classes().classes.len() as i64))
        }
        "subgroups" => {
            let g = group_arg(0)?;
            Ok(Value::Int(g.subgroups().len() as i64))
        }
        "normals" | "normal_subgroups" => {
            let g = group_arg(0)?;
            Ok(Value::Int(g.normal_subgroups().len() as i64))
        }
        "exponent" => {
            let g = group_arg(0)?;
            Ok(Value::Int(g.exponent() as i64))
        }
        "identify" | "iso" => match vals.as_slice() {
            [Value::Group(g)] => Ok(Value::Str(g.identify().name.into())),
            [Value::Subgroup(g, h)] => Ok(Value::Str(g.identify_subgroup(h).name.into())),
            _ => err(sp, "identify(…) takes a group or subgroup"),
        },
        "inv" if matches!(vals.first(), Some(Value::Elem(..))) => {
            let Some(Value::Elem(g, x)) = vals.first() else {
                unreachable!()
            };
            Ok(Value::Elem(g.clone(), g.inv(*x)))
        }

        // linear algebra
        "det" => {
            arity(1)?;
            matrix_arg()?
                .det()
                .map(Value::Real)
                .or_else(|e| err(sp, e.to_string()))
        }
        "tr" | "trace" => {
            arity(1)?;
            matrix_arg()?
                .trace()
                .map(Value::Real)
                .or_else(|e| err(sp, e.to_string()))
        }
        "rank" => {
            arity(1)?;
            matrix_arg()?
                .rank(None)
                .map(|r| Value::Int(r as i64))
                .or_else(|e| err(sp, e.to_string()))
        }
        "inv" => {
            arity(1)?;
            matrix_arg()?
                .inverse()
                .map(|m| Value::Matrix(Arc::new(m)))
                .or_else(|e| err(sp, e.to_string()))
        }
        "transpose" | "T" => {
            arity(1)?;
            Ok(Value::Matrix(Arc::new(matrix_arg()?.transpose())))
        }
        "eig" | "eigenvalues" => {
            arity(1)?;
            let mut ev = matrix_arg()?
                .eigenvalues()
                .or_else(|e| err(sp, e.to_string()))?;
            ev.sort_by(|a, b| b.re.total_cmp(&a.re).then(b.im.total_cmp(&a.im)));
            Ok(Value::Tuple(Arc::new(
                ev.into_iter().map(|z| num(clean(z))).collect(),
            )))
        }
        "randn" | "goe" => {
            // randn(n, m[, seed]): n × m standard normal; goe(n[, seed]): GOE matrix.
            let ints: Vec<i64> = vals.iter().filter_map(|v| v.as_int()).collect();
            if ints.len() != vals.len() {
                return err(sp, format!("{func} takes whole numbers"));
            }
            let rng = |seed: Option<&i64>| {
                theorize_math::linalg::random::Rng::seed_from_u64(seed.copied().unwrap_or(0) as u64)
            };
            let m = match (func, ints.as_slice()) {
                ("randn", [n, m, rest @ ..]) if rest.len() <= 1 && *n > 0 && *m > 0 => {
                    if n * m > 4_000_000 {
                        return err(sp, "randn is limited to 4 million entries");
                    }
                    let mut r = rng(rest.first());
                    Matrix::from_fn(*n as usize, *m as usize, |_, _| r.normal())
                }
                ("goe", [n, rest @ ..]) if rest.len() <= 1 && *n > 0 && *n <= 2000 => {
                    theorize_math::linalg::random::goe(*n as usize, &mut rng(rest.first()))
                        .or_else(|e| err(sp, e.to_string()))?
                }
                ("randn", _) => return err(sp, "write randn(n, m) or randn(n, m, seed)"),
                _ => return err(sp, "write goe(n) or goe(n, seed), n ≤ 2000"),
            };
            Ok(Value::Matrix(Arc::new(m)))
        }
        "cov" => {
            // Sample covariance XᵀX / n of a data matrix with n rows.
            arity(1)?;
            let x = matrix_arg()?;
            let c = x
                .transpose()
                .matmul(&x)
                .or_else(|e| err(sp, e.to_string()))?
                .scale(1.0 / x.rows() as f64);
            Ok(Value::Matrix(Arc::new(c)))
        }
        "svd" | "singular_values" => {
            arity(1)?;
            let s = matrix_arg()?
                .singular_values()
                .or_else(|e| err(sp, e.to_string()))?;
            Ok(Value::Tuple(Arc::new(
                s.into_iter().map(Value::Real).collect(),
            )))
        }
        "lower" => match vals.as_slice() {
            [Value::Str(t)] => Ok(Value::Str(t.trim().to_lowercase().into())),
            _ => err(
                sp,
                "lower(text) takes one piece of text, e.g. lower(\"B\") is \"b\"",
            ),
        },
        "dot" => match vals.as_slice() {
            [Value::Tuple(a), Value::Tuple(b)] if a.len() == b.len() => {
                let mut acc = Value::Int(0);
                for (x, y) in a.iter().zip(b.iter()) {
                    let p = binary(BinaryOp::Mul, x.clone(), y.clone(), sp)?;
                    acc = binary(BinaryOp::Add, acc, p, sp)?;
                }
                Ok(acc)
            }
            [Value::Tuple(_), Value::Tuple(_)] => {
                err(sp, "dot needs two vectors of the same length")
            }
            _ => err(sp, "dot(v, w) takes two vectors, e.g. dot((1, 2), (3, 4))"),
        },
        "cross" => match vals.as_slice() {
            [Value::Tuple(a), Value::Tuple(b)] if a.len() == 3 && b.len() == 3 => {
                let m = |x: &Value, y: &Value| binary(BinaryOp::Mul, x.clone(), y.clone(), sp);
                let s = |x: Value, y: Value| binary(BinaryOp::Sub, x, y, sp);
                Ok(Value::Tuple(Arc::new(vec![
                    s(m(&a[1], &b[2])?, m(&a[2], &b[1])?)?,
                    s(m(&a[2], &b[0])?, m(&a[0], &b[2])?)?,
                    s(m(&a[0], &b[1])?, m(&a[1], &b[0])?)?,
                ])))
            }
            _ => err(sp, "cross(v, w) takes two vectors in 3-D"),
        },
        "norm" => match vals.as_slice() {
            [Value::Matrix(m)] => m
                .norm_2()
                .map(Value::Real)
                .or_else(|e| err(sp, e.to_string())),
            [Value::Tuple(xs)] => Ok(Value::Real(
                xs.iter()
                    .filter_map(Value::as_complex)
                    .map(|z| z.norm_sqr())
                    .sum::<f64>()
                    .sqrt(),
            )),
            [x] if x.is_numeric() => Ok(Value::Real(
                x.as_complex().map(|z| z.norm()).unwrap_or(f64::NAN),
            )),
            _ => err(sp, "norm(…) takes a matrix, vector or number"),
        },
        "I" | "eye" => {
            arity(1)?;
            Ok(Value::Matrix(Arc::new(Matrix::identity(usize_arg(0)?))))
        }

        // rings and number theory
        "Zmod" => {
            arity(1)?;
            Zmod::new(int_arg(0)?.max(0) as u64)
                .map(|z| Value::Zmod(Arc::new(z)))
                .or_else(|e| err(sp, e.to_string()))
        }
        "GF" => {
            arity(1)?;
            let q = int_arg(0)?;
            let Some((p, k)) = prime_power(q.max(0) as u64) else {
                return err(sp, format!("GF(q) needs a prime power, and {q} is not one"));
            };
            FiniteField::new(p, k)
                .map(|f| Value::Field(Arc::new(f)))
                .or_else(|e| err(sp, e.to_string()))
        }
        "units" => match vals.as_slice() {
            [Value::Zmod(z)] => z
                .units()
                .map(|u| Value::Int(u.len() as i64))
                .or_else(|e| err(sp, e.to_string())),
            [Value::Field(f)] => Ok(f
                .order()
                .to_string()
                .parse::<i64>()
                .map(|q| Value::Int(q - 1))
                .unwrap_or(Value::Real(f64::INFINITY))),
            _ => err(sp, "units(R) takes Zmod(n) or GF(q)"),
        },
        "unitgroup" => match vals.as_slice() {
            [Value::Zmod(z)] => Ok(Value::Str(z.unit_group().describe().into())),
            _ => err(sp, "unitgroup(R) takes Zmod(n)"),
        },
        "phi" | "totient" => {
            arity(1)?;
            rings(
                theorize_math::rings::euler_phi(int_arg(0)?.max(0) as u64),
                sp,
            )
        }
        "gcd" => {
            arity(2)?;
            Ok(Value::Int(theorize_math::rings::gcd(
                int_arg(0)?.unsigned_abs(),
                int_arg(1)?.unsigned_abs(),
            ) as i64))
        }
        "lcm" => {
            arity(2)?;
            rings(
                theorize_math::rings::lcm(int_arg(0)?.unsigned_abs(), int_arg(1)?.unsigned_abs()),
                sp,
            )
        }
        "isprime" | "prime" => {
            arity(1)?;
            Ok(Value::Bool(
                int_arg(0)? > 1 && theorize_math::rings::is_prime(int_arg(0)? as u64),
            ))
        }
        "legendre" | "jacobi" => {
            arity(2)?;
            rings(
                theorize_math::rings::jacobi(int_arg(0)? as i128, int_arg(1)?.max(0) as u64),
                sp,
            )
            .map(|v| match v {
                Value::Int(k) => Value::Int(k),
                o => o,
            })
        }
        "factor" => {
            arity(1)?;
            let n = int_arg(0)?;
            if n < 2 {
                return err(sp, "factor(n) needs n ≥ 2");
            }
            let f = theorize_math::rings::factor(n as u64).or_else(|e| err(sp, e.to_string()))?;
            Ok(Value::Str(fmt_factorization(&f).into()))
        }
        "mod" if vals.len() == 2 && vals.iter().all(|v| v.as_int().is_some()) => {
            Ok(Value::Int(int_arg(0)?.rem_euclid(int_arg(1)?.max(1))))
        }

        // `x = elem(D4, r*s)`: a group element as a value, to name and compare.
        "elem" => match vals.as_slice() {
            [Value::Group(_), v @ Value::Elem(..)] => Ok(v.clone()),
            _ => err(
                sp,
                "elem(G, x) takes a group and one of its elements, e.g. elem(D4, r*s)",
            ),
        },

        // calculus on expression objects
        "d" | "grad" | "jacobian" | "hessian" => calculus(cx, func, args, &vals, sp),

        // scalar functions
        _ => scalar_call(func, &vals, sp),
    }
}

fn rings<T: TryInto<i64>>(
    r: Result<T, theorize_math::rings::RingError>,
    sp: &Range<usize>,
) -> R<Value> {
    match r {
        Ok(v) => v
            .try_into()
            .map(Value::Int)
            .or_else(|_| err(sp, "result too large")),
        Err(e) => err(sp, e.to_string()),
    }
}

fn clean(z: C) -> C {
    let s = z.norm().max(1.0) * 1e-12;
    C::new(
        if z.re.abs() < s { 0.0 } else { z.re },
        if z.im.abs() < s { 0.0 } else { z.im },
    )
}

fn prime_power(q: u64) -> Option<(u64, usize)> {
    if q < 2 {
        return None;
    }
    match theorize_math::rings::factor(q).ok()?.as_slice() {
        [(p, k)] => Some((*p, *k as usize)),
        _ => None,
    }
}

fn fmt_factorization(f: &[(u64, u32)]) -> String {
    f.iter()
        .map(|(p, k)| {
            if *k == 1 {
                p.to_string()
            } else {
                format!("{p}^{k}")
            }
        })
        .collect::<Vec<_>>()
        .join(" · ")
}

/// Every group of order at most `n` (≤ 15), up to isomorphism, smallest order first.
fn small_groups(n: usize) -> Result<Vec<FiniteGroup>, theorize_math::groups::GroupError> {
    let z = FiniteGroup::cyclic;
    let x = |a: FiniteGroup, b: FiniteGroup| FiniteGroup::direct_product(&a, &b);
    let mut out = vec![];
    for k in 1..=n {
        out.push(z(k)?);
        match k {
            4 => out.push(FiniteGroup::klein()),
            6 => out.push(FiniteGroup::dihedral(3)?),
            8 => {
                out.push(x(z(4)?, z(2)?)?);
                out.push(x(x(z(2)?, z(2)?)?, z(2)?)?);
                out.push(FiniteGroup::dihedral(4)?);
                out.push(FiniteGroup::quaternion());
            }
            9 => out.push(x(z(3)?, z(3)?)?),
            10 => out.push(FiniteGroup::dihedral(5)?),
            12 => {
                out.push(x(z(6)?, z(2)?)?);
                out.push(FiniteGroup::alternating(4)?);
                out.push(FiniteGroup::dihedral(6)?);
                out.push(FiniteGroup::dicyclic(3)?);
            }
            14 => out.push(FiniteGroup::dihedral(7)?),
            _ => {}
        }
    }
    Ok(out)
}

fn as_element(g: &Arc<FiniteGroup>, v: &Value, sp: &Range<usize>) -> R<usize> {
    match v {
        Value::Elem(h, x) if Arc::ptr_eq(g, h) => Ok(*x),
        Value::Elem(h, x) => g.element(h.label(*x)).ok_or(()).or_else(|_| {
            err(
                sp,
                format!("{} is not an element of {}", h.label(*x), g.name()),
            )
        }),
        Value::Perm(p) => g
            .element(&p.to_string())
            .ok_or(())
            .or_else(|_| err(sp, format!("{p} is not in {}", g.name()))),
        Value::Int(k) if g.is_additive() => g
            .element(&k.rem_euclid(g.order() as i64).to_string())
            .ok_or(())
            .or_else(|_| err(sp, "not an element")),
        other => err(
            sp,
            format!("{} is not an element of {}", other.repr(), g.name()),
        ),
    }
}

fn apply_func(f: &FuncDef, vals: &[Value], sp: &Range<usize>) -> R<Value> {
    // A single tuple argument spreads: F((1, 0)) = F(1, 0).
    let flat: Vec<Value> = match vals {
        [Value::Tuple(xs)] if f.vars.len() == xs.len() && xs.len() > 1 => {
            xs.iter().cloned().collect()
        }
        _ => vals.to_vec(),
    };
    if flat.len() != f.vars.len() {
        return err(
            sp,
            format!(
                "`{}` takes {} arguments, got {}",
                f.name,
                f.vars.len(),
                flat.len()
            ),
        );
    }
    match f.kind {
        FuncKind::Complex => {
            let z = flat[0]
                .as_complex()
                .ok_or(())
                .or_else(|_| err(sp, "complex functions take a number"))?;
            Ok(num(f.complex().or_else(|e| err(sp, e))?.eval(z)))
        }
        FuncKind::Real | FuncKind::Map if !matches!(f.body.expr, Expr::Tuple(_)) => {
            let x: Vec<f64> = flat
                .iter()
                .map(|v| v.as_f64())
                .collect::<Option<_>>()
                .ok_or(())
                .or_else(|_| err(sp, "real functions take real numbers"))?;
            Ok(Value::Real(f.real().or_else(|e| err(sp, e))?.eval(&x)))
        }
        _ => {
            let x: Vec<f64> = flat
                .iter()
                .map(|v| v.as_f64())
                .collect::<Option<_>>()
                .ok_or(())
                .or_else(|_| err(sp, "this function takes real numbers"))?;
            let v = f.vector().or_else(|e| err(sp, e))?.eval(&x);
            Ok(Value::Tuple(Arc::new(
                v.into_iter().map(Value::Real).collect(),
            )))
        }
    }
}

fn calculus(
    cx: &mut Cx<'_>,
    func: &str,
    args: &[Node],
    vals: &[Value],
    sp: &Range<usize>,
) -> R<Value> {
    let Some(Value::Func(f)) = vals.first() else {
        return err(
            sp,
            format!("`{func}` takes a function defined in a cell, e.g. {func}(f)"),
        );
    };
    let vars: Vec<&str> = f.vars.iter().map(String::as_str).collect();
    if f.host.is_some() {
        return host_calculus(f, func, vals, sp);
    }
    let point = |i: usize| -> R<Vec<f64>> {
        match vals.get(i) {
            Some(Value::Tuple(xs)) => xs
                .iter()
                .map(|v| v.as_f64())
                .collect::<Option<_>>()
                .ok_or(())
                .or_else(|_| err(sp, "the point must be real")),
            Some(v) if v.as_f64().is_some() => Ok(vec![v.as_f64().expect("checked")]),
            _ => err(sp, format!("{func}(f, point) needs a point")),
        }
    };
    let derived = |name: String, body: Node, kind: FuncKind| -> Value {
        Value::Func(Arc::new(FuncDef {
            name,
            vars: f.vars.clone(),
            env: f.env.clone(),
            body: theorize_expr::simplify(&body),
            kind,
            host: None,
        }))
    };
    match func {
        "d" => {
            let var = match args.get(1).map(|a| &a.expr) {
                Some(Expr::Ident(v)) if f.vars.contains(v) => v.clone(),
                _ if f.vars.len() == 1 => f.vars[0].clone(),
                _ => {
                    return err(
                        sp,
                        format!(
                            "write d({}, x) with one of its variables: {}",
                            f.name,
                            f.vars.join(", ")
                        ),
                    );
                }
            };
            let _ = cx;
            Ok(derived(
                format!("∂{}/∂{var}", f.name),
                theorize_expr::diff(&f.body, &var),
                f.kind,
            ))
        }
        "grad" => {
            if f.kind != FuncKind::Real {
                return err(sp, "grad(f) takes a real function f(x, y, …)");
            }
            let g = theorize_expr::gradient(&f.body, &vars);
            let field = derived(
                format!("∇{}", f.name),
                Node::new(Expr::Tuple(g), sp.clone()),
                FuncKind::Field,
            );
            if vals.len() > 1 {
                apply_func(
                    match &field {
                        Value::Func(d) => d,
                        _ => unreachable!(),
                    },
                    &[Value::Tuple(Arc::new(
                        point(1)?.into_iter().map(Value::Real).collect(),
                    ))],
                    sp,
                )
            } else {
                Ok(field)
            }
        }
        "jacobian" | "hessian" => {
            let rows = if func == "jacobian" {
                theorize_expr::jacobian(&f.body, &vars)
            } else {
                theorize_expr::hessian(&f.body, &vars)
            };
            let p = point(1)?;
            let mut data = Vec::with_capacity(rows.len());
            for r in rows {
                let mut row = Vec::with_capacity(r.len());
                for e in r {
                    let mut c = theorize_expr::compile_real(&e, &vars)
                        .or_else(|e| err(sp, e.to_string()))?;
                    c.bind_env(&|n| f.env.get(n).copied());
                    row.push(c.eval(&p));
                }
                data.push(row);
            }
            Matrix::from_rows(&data)
                .map(|m| Value::Matrix(Arc::new(m)))
                .or_else(|e| err(sp, e.to_string()))
        }
        _ => unreachable!(),
    }
}

/// Derivatives of a host function: central differences at a point (no formula to
/// differentiate symbolically).
fn host_calculus(f: &FuncDef, func: &str, vals: &[Value], sp: &Range<usize>) -> R<Value> {
    let p: Vec<f64> = match vals.get(1) {
        Some(Value::Tuple(xs)) => xs.iter().filter_map(|v| v.as_f64()).collect(),
        Some(v) if v.as_f64().is_some() => vec![v.as_f64().expect("checked")],
        _ => {
            return err(
                sp,
                format!(
                    "`{}` is Python code with no formula: {func}({}, point) works at a point (numerically); for a symbolic {func}, use th.{func} in Python or write the function with arithmetic and numpy",
                    f.name, f.name
                ),
            );
        }
    };
    if p.len() != f.vars.len() {
        return err(sp, format!("the point needs {} coordinates", f.vars.len()));
    }
    let n = p.len();
    // value(x) as a vector (real functions: length 1)
    let val = |x: &[f64]| -> R<Vec<f64>> { f.sample(x, 1).or_else(|e| err(sp, e)) };
    let h = |x: f64| 1e-5 * x.abs().max(1.0);
    let jac = |x: &[f64]| -> R<Vec<Vec<f64>>> {
        let mut cols = Vec::with_capacity(n);
        for k in 0..n {
            let (mut a, mut b) = (x.to_vec(), x.to_vec());
            a[k] += h(x[k]);
            b[k] -= h(x[k]);
            let (fa, fb) = (val(&a)?, val(&b)?);
            cols.push(
                fa.iter()
                    .zip(&fb)
                    .map(|(u, v)| (u - v) / (2.0 * h(x[k])))
                    .collect::<Vec<_>>(),
            );
        }
        // rows = output components
        let m = cols.first().map_or(0, Vec::len);
        Ok((0..m)
            .map(|i| cols.iter().map(|c| c[i]).collect())
            .collect())
    };
    let rows = match func {
        "jacobian" => jac(&p)?,
        "grad" if f.kind == FuncKind::Real => {
            let g = jac(&p)?;
            return Ok(Value::Tuple(Arc::new(
                g.first()
                    .cloned()
                    .unwrap_or_default()
                    .into_iter()
                    .map(Value::Real)
                    .collect(),
            )));
        }
        "hessian" if f.kind == FuncKind::Real => {
            let mut hm = vec![vec![0.0; n]; n];
            for (i, row) in hm.iter_mut().enumerate() {
                let (mut a, mut b) = (p.clone(), p.clone());
                let s = 1e-4 * p[i].abs().max(1.0);
                a[i] += s;
                b[i] -= s;
                let (ga, gb) = (jac(&a)?, jac(&b)?);
                for (j, x) in row.iter_mut().enumerate() {
                    *x = (ga[0][j] - gb[0][j]) / (2.0 * s);
                }
            }
            hm
        }
        _ => return err(sp, format!("{func} doesn't apply to `{}`", f.name)),
    };
    Matrix::from_rows(&rows)
        .map(|m| Value::Matrix(Arc::new(m)))
        .or_else(|e| err(sp, e.to_string()))
}

fn scalar_call(func: &str, vals: &[Value], sp: &Range<usize>) -> R<Value> {
    use theorize_expr::functions as fx;
    let all_real = vals.iter().all(|v| v.as_f64().is_some());
    match vals {
        [x] if all_real => {
            let x = x.as_f64().expect("real");
            // Real functions that leave the reals (sqrt(-1), log(-1)) fall through to complex.
            let out_of_domain = matches!(func, "sqrt" if x < 0.0)
                || matches!(func, "log" | "ln" if x < 0.0)
                || matches!(func, "asin" | "acos" if x.abs() > 1.0);
            if !out_of_domain && let Some(f) = fx::real1(func) {
                return Ok(Value::Real(f(x)));
            }
            if let Some(f) = fx::complex1(func) {
                return Ok(num(clean(f(C::new(x, 0.0)))));
            }
        }
        [x] => {
            if let (Some(z), Some(f)) = (x.as_complex(), fx::complex1(func)) {
                return Ok(num(f(z)));
            }
        }
        [a, b] if all_real => {
            if let Some(f) = fx::real2(func) {
                return Ok(Value::Real(f(
                    a.as_f64().expect("real"),
                    b.as_f64().expect("real"),
                )));
            }
        }
        _ => {}
    }
    if theorize_expr::builtins::is_builtin_function(func) {
        return err(
            sp,
            format!(
                "`{func}` does not apply to {}",
                vals.iter()
                    .map(Value::type_name)
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        );
    }
    let hint = match reference::closest(func) {
        Some(e) => format!(
            "did you mean `{}`? ({}: {}) Or define your own first, e.g. `{func}(x) = …`",
            e.name, e.signature, e.summary
        ),
        None => format!("define it first, e.g. `{func}(x) = …`"),
    };
    Err(EvalError {
        message: format!("`{func}` is not a known function"),
        span: sp.clone(),
        hint: Some(hint),
    })
}

// ── describing objects ───────────────────────────────────────────────────────

/// Type, summary, facts, views and queries for a value (as native cells report them).
pub fn describe_value(name: &str, v: &Value, reads: BTreeSet<String>) -> ObjectInfo {
    describe(name, v, reads)
}

fn describe(name: &str, v: &Value, reads: BTreeSet<String>) -> ObjectInfo {
    let mut facts = Vec::new();
    let mut views: Vec<&str> = vec![];
    let mut queries: Vec<&str> = vec![];
    let mut ty = TypeRef::new(v.type_name());
    let mut summary = String::new();
    match v {
        Value::Bool(_) | Value::Int(_) | Value::Real(_) | Value::Complex(_) | Value::Str(_) => {
            summary = format!("{} · {}", v.type_name(), v.repr());
            facts.push(Fact::exact("value", "value", v.repr()));
        }
        Value::Tuple(xs) => {
            ty = ty.with("dim", xs.len());
            summary = format!("Vector · {}", v.repr());
        }
        Value::Perm(p) => {
            summary = format!("Permutation · {p}");
            facts.push(Fact::exact("order", "order", p.order().to_string()));
            facts.push(Fact::exact("even", "even", p.is_even()));
        }
        Value::Matrix(m) => {
            let (r, c) = (m.rows(), m.cols());
            ty = ty.with("n", r).with("m", c).with("ring", "R");
            summary = format!("Linear map · {r}×{c}");
            // Big matrices get cheap facts only; their spectra are a query away.
            let big = r * c > 250_000;
            if big {
                facts.push(Fact::exact("shape", "shape", format!("{r} × {c}")));
            }
            if r == c && !big {
                if let Ok(d) = m.det() {
                    facts.push(Fact::numeric("det", "det", round(d), 1e-12));
                }
                if let Ok(t) = m.trace() {
                    facts.push(Fact::numeric("trace", "trace", round(t), 1e-12));
                }
                if let Ok(ev) = m.eigenvalues() {
                    let mut ev: Vec<C> = ev.into_iter().map(clean).collect();
                    ev.sort_by(|a, b| b.re.total_cmp(&a.re).then(b.im.total_cmp(&a.im)));
                    facts.push(Fact::numeric(
                        "eigenvalues",
                        "eigenvalues",
                        ev.iter()
                            .map(|z| fmt_complex(*z))
                            .collect::<Vec<_>>()
                            .join(", "),
                        1e-9,
                    ));
                }
                facts.push(Fact::exact("symmetric", "symmetric", m.is_symmetric(1e-12)));
            }
            if !big && let Ok(k) = m.rank(None) {
                facts.push(Fact::numeric("rank", "rank", k, 0.0));
            }
            views = if r == c && (r == 2 || r == 3) {
                vec!["linear-map", "matrix"]
            } else if r != c && r >= 20 {
                // Rows as samples: a data matrix.
                vec!["projection", "spectrum", "matrix"]
            } else {
                vec!["matrix", "spectrum"]
            };
            queries = vec![
                "spectrum.density",
                "project.pca",
                "structure.entries",
                "structure.analysis",
                "spectrum.eigen",
                "exact.jordan",
            ];
        }
        Value::Func(f) => {
            ty = ty.with("dim", f.vars.len());
            let latex = if f.host.is_some() {
                format!("\\text{{{} (Python)}}", f.name)
            } else {
                theorize_expr::to_latex(&f.body)
            };
            let what = match f.kind {
                FuncKind::Real => "Real function",
                FuncKind::Complex => "Complex function",
                FuncKind::Field => "Vector field",
                FuncKind::Map => "Map",
                FuncKind::Curve => "Curve",
            };
            summary = format!("{what} of {}", f.vars.join(", "));
            facts.push(Fact::exact("formula", "formula", latex));
            (views, queries) = match (f.kind, f.vars.len()) {
                (FuncKind::Real, 1) => (vec!["plot"], vec!["sample.grid1d"]),
                (FuncKind::Real, 2) => (
                    vec!["contour", "surface"],
                    vec!["sample.grid2d", "contour", "analysis.criticalPoints"],
                ),
                (FuncKind::Complex, _) => (
                    vec!["domain-colouring"],
                    vec!["sample.grid2d", "analysis.zerosPoles", "expr.compile"],
                ),
                (FuncKind::Field, 2) => (
                    vec!["phase"],
                    vec![
                        "sample.grid2d",
                        "trajectory",
                        "analysis.fixedPoints",
                        "analysis.limitCycles",
                        "nullclines",
                        "streamlines",
                    ],
                ),
                (FuncKind::Map, 1) => (vec!["cobweb", "orbit"], vec!["orbit", "cobweb"]),
                (FuncKind::Curve, _) => (vec!["curve"], vec!["sample.curve"]),
                _ => (vec![], vec![]),
            };
        }
        Value::Group(g) => group_facts(
            g,
            &mut facts,
            &mut ty,
            &mut views,
            &mut queries,
            &mut summary,
        ),
        Value::Elem(g, x) => {
            summary = format!("Element of {} · order {}", g.name(), g.element_order(*x));
            facts.push(Fact::exact("order", "order", g.element_order(*x)));
            facts.push(Fact::exact(
                "class_size",
                "conjugacy class size",
                g.conjugacy_class(*x).len(),
            ));
        }
        Value::Subgroup(g, h) => {
            let id = g.identify_subgroup(h);
            summary = format!(
                "Subgroup of {} · order {} · index {}{}",
                g.name(),
                h.order(),
                g.index(h),
                if g.is_normal(h) { " · normal" } else { "" }
            );
            facts.push(Fact::exact("order", "order", h.order()));
            facts.push(Fact::exact("index", "index", g.index(h)));
            facts.push(Fact::exact("normal", "normal", g.is_normal(h)));
            facts.push(Fact::exact("iso", "isomorphic to", id.name.clone()));
            if g.is_normal(h)
                && let Ok(q) = g.identify_quotient(h)
            {
                facts.push(Fact::exact("quotient", "quotient", q.name));
            }
            views = vec!["cayley", "table", "lattice"];
            queries = vec!["structure.cosets"];
        }
        Value::Zmod(z) => {
            let n = z.modulus();
            let units = z.units().map(|u| u.len()).unwrap_or(0);
            summary = format!("Ring ℤ/{n} · {units} units");
            facts.push(Fact::exact("order", "order", n));
            facts.push(Fact::exact("units", "units", units));
            facts.push(Fact::exact(
                "unit_group",
                "unit group",
                z.unit_group().describe(),
            ));
            facts.push(Fact::exact(
                "field",
                "field",
                n > 1 && theorize_math::rings::is_prime(n),
            ));
            views = vec!["table"];
            queries = vec!["structure.table"];
        }
        Value::Field(f) => {
            summary = format!("Field 𝔽{}", f.order());
            facts.push(Fact::exact("order", "order", f.order().to_string()));
            views = vec!["table"];
            queries = vec!["structure.table"];
        }
    }
    let _ = name;
    ObjectInfo {
        ty,
        latex: match v {
            Value::Func(f) if f.host.is_none() => Some(theorize_expr::to_latex(&f.body)),
            _ => None,
        },
        summary,
        facts,
        views: views.into_iter().map(str::to_owned).collect(),
        queries: queries.into_iter().map(str::to_owned).collect(),
        reads,
    }
}

fn group_facts(
    g: &FiniteGroup,
    facts: &mut Vec<Fact>,
    ty: &mut TypeRef,
    views: &mut Vec<&str>,
    queries: &mut Vec<&str>,
    summary: &mut String,
) {
    let f = g.facts();
    *ty = TypeRef::new("Group").with("order", f.order).with(
        "repr",
        if g.permutations().is_some() {
            "permutation"
        } else {
            "table"
        },
    );
    *summary = format!(
        "Group · order {} · {}{}",
        f.order,
        if f.abelian { "abelian" } else { "non-abelian" },
        if f.identification.certain {
            format!(" · ≅ {}", f.identification.name)
        } else {
            String::new()
        }
    );
    facts.push(Fact::exact("order", "order", f.order));
    facts.push(Fact::exact("abelian", "abelian", f.abelian));
    facts.push(Fact::exact(
        "iso",
        "isomorphic to",
        f.identification.name.clone(),
    ));
    facts.push(Fact::exact("centre", "centre size", f.centre_order));
    facts.push(Fact::exact("classes", "conjugacy classes", f.class_count));
    facts.push(Fact::exact(
        "class_equation",
        "class equation",
        f.class_equation.clone(),
    ));
    facts.push(Fact::exact("subgroups", "subgroups", f.subgroup_count));
    facts.push(Fact::exact(
        "normal_subgroups",
        "normal subgroups",
        f.normal_subgroup_count,
    ));
    facts.push(Fact::exact("exponent", "exponent", f.exponent));
    facts.push(Fact::exact("solvable", "solvable", f.solvable));
    *views = vec!["cayley", "table", "lattice", "character-table"];
    *queries = vec![
        "structure.characters",
        "structure.table",
        "structure.classes",
        "structure.subgroups",
        "structure.cayley",
        "structure.cosets",
    ];
}

fn round(x: f64) -> f64 {
    let r = (x * 1e12).round() / 1e12;
    if r == 0.0 { 0.0 } else { r }
}

// ── queries ──────────────────────────────────────────────────────────────────

/// A query answer: JSON payload plus binary arrays.
pub struct Answer {
    pub payload: Json,
    pub buffers: Vec<ArrayRef>,
    pub frames: Vec<Vec<u8>>,
    pub warnings: Vec<String>,
}

impl Answer {
    fn json(payload: Json) -> Answer {
        Answer {
            payload,
            buffers: vec![],
            frames: vec![],
            warnings: vec![],
        }
    }

    /// Attach an f64 array; returns its buffer index for the payload.
    fn push_f64(&mut self, data: &[f64], shape: &[u64]) -> u32 {
        let idx = self.frames.len() as u32;
        let mut bytes = Vec::with_capacity(data.len() * 8);
        for x in data {
            bytes.extend_from_slice(&x.to_le_bytes());
        }
        self.frames.push(bytes);
        self.buffers.push(ArrayRef {
            buffer: idx,
            dtype: ArrayDType::F64,
            shape: shape.to_vec(),
            byte_offset: 0,
        });
        idx
    }
}

fn to_json<T: serde::Serialize>(v: &T) -> Json {
    serde_json::to_value(v).unwrap_or(Json::Null)
}

fn ode_rect(region: Option<&Region>, default: f64) -> theorize_math::ode::Rect {
    match region {
        Some(r) if r.lo.len() >= 2 && r.hi.len() >= 2 => {
            theorize_math::ode::Rect::new(r.lo[0], r.hi[0], r.lo[1], r.hi[1])
        }
        _ => theorize_math::ode::Rect::new(-default, default, -default, default),
    }
}

fn arg_f64(args: &Json, key: &str) -> Option<f64> {
    args.get(key).and_then(Json::as_f64)
}

fn arg_point(args: &Json, key: &str) -> Option<[f64; 2]> {
    let a = args.get(key)?.as_array()?;
    Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?])
}

/// Answer `kind` on value `v`.
pub fn query(
    v: &Value,
    kind: &str,
    args: &Json,
    region: Option<&Region>,
    resolution: Option<&[u32]>,
    _env: &dyn Env,
) -> Result<Answer, String> {
    let res = |d: u32| -> (usize, usize) {
        match resolution {
            Some([nx, ny, ..]) => ((*nx).clamp(2, 2048) as usize, (*ny).clamp(2, 2048) as usize),
            Some([n]) => ((*n).clamp(2, 1 << 16) as usize, 1),
            _ => (d as usize, d as usize),
        }
    };
    let unsupported = || Err(format!("{} does not answer `{kind}`", v.type_name()));
    match v {
        Value::Func(f) => match (f.kind, kind) {
            (FuncKind::Real | FuncKind::Map, "sample.grid1d") if f.vars.len() == 1 => {
                let (n, _) = res(512);
                let (lo, hi) = region.map(|r| (r.lo[0], r.hi[0])).unwrap_or((-5.0, 5.0));
                let xs: Vec<f64> = (0..n)
                    .map(|i| lo + (hi - lo) * i as f64 / (n - 1) as f64)
                    .collect();
                let ys = f.sample(&xs, n)?;
                let mut a = Answer::json(Json::Null);
                let bx = a.push_f64(&xs, &[n as u64]);
                let by = a.push_f64(&ys, &[n as u64]);
                a.payload = json!({ "x": bx, "y": by });
                Ok(a)
            }
            (FuncKind::Real | FuncKind::Field | FuncKind::Complex, "sample.grid2d") => {
                let (nx, ny) = res(128);
                let r = ode_rect(region, 3.0);
                let xs = |i: usize| r.x_min + (r.x_max - r.x_min) * i as f64 / (nx - 1) as f64;
                let ys = |j: usize| r.y_min + (r.y_max - r.y_min) * j as f64 / (ny - 1) as f64;
                let mut a = Answer::json(Json::Null);
                let k: u64 = match f.kind {
                    FuncKind::Real if f.vars.len() == 2 => 1,
                    FuncKind::Field if f.vars.len() == 2 => 2,
                    FuncKind::Complex => 2,
                    _ => return unsupported(),
                };
                // One batch: a single host call for host functions.
                let mut pts = Vec::with_capacity(nx * ny * 2);
                for j in 0..ny {
                    for i in 0..nx {
                        pts.push(xs(i));
                        pts.push(ys(j));
                    }
                }
                let data = f.sample(&pts, nx * ny)?;
                let shape: Vec<u64> = if k == 1 {
                    vec![ny as u64, nx as u64]
                } else {
                    vec![ny as u64, nx as u64, k]
                };
                let b = a.push_f64(&data, &shape);
                a.payload = json!({ "values": b, "region": { "lo": [r.x_min, r.y_min], "hi": [r.x_max, r.y_max] } });
                Ok(a)
            }
            (FuncKind::Field, "trajectory") => {
                let field = f.field2()?;
                let p0 = arg_point(args, "start").ok_or("trajectory needs args.start = [x, y]")?;
                let mut opts = theorize_math::ode::TrajectoryOptions::default();
                if let Some(t) = arg_f64(args, "t") {
                    opts.t_forward = t;
                }
                if let Some(t) = arg_f64(args, "tBack") {
                    opts.t_backward = t;
                }
                let tr = theorize_math::ode::trajectory_2d(field, p0, &opts);
                Ok(Answer::json(to_json(&tr)))
            }
            (FuncKind::Field, "analysis.fixedPoints") => {
                let fp = theorize_math::ode::find_fixed_points(
                    f.field2()?,
                    &ode_rect(region, 3.0),
                    &Default::default(),
                );
                Ok(Answer::json(
                    json!({ "method": "newton-grid", "items": to_json(&fp) }),
                ))
            }
            (FuncKind::Field, "analysis.limitCycles") => {
                let origin = arg_point(args, "origin").unwrap_or([0.0, 0.0]);
                let dir = arg_point(args, "direction").unwrap_or([1.0, 0.0]);
                let section =
                    theorize_math::ode::Section::new(origin, dir).ok_or("bad section direction")?;
                let cycles = theorize_math::ode::find_limit_cycles(
                    f.field2()?,
                    &section,
                    &Default::default(),
                );
                Ok(Answer::json(
                    json!({ "method": "poincare-return-map", "items": to_json(&cycles) }),
                ))
            }
            (FuncKind::Field, "nullclines") => {
                let (nx, ny) = res(160);
                Ok(Answer::json(to_json(&theorize_math::ode::nullclines(
                    f.field2()?,
                    &ode_rect(region, 3.0),
                    nx,
                    ny,
                ))))
            }
            (FuncKind::Field, "streamlines") => {
                let mut opts = theorize_math::ode::StreamlineOptions::default();
                if let Some(d) = arg_f64(args, "dsep") {
                    opts.dsep = d;
                }
                Ok(Answer::json(to_json(&theorize_math::ode::streamlines(
                    f.field2()?,
                    &ode_rect(region, 3.0),
                    &opts,
                ))))
            }
            (FuncKind::Real, "contour") if f.vars.len() == 2 => {
                // One level (`level`) or several (`levels: [...]`, answered as a list of
                // curve sets). The grid is sampled once, in one batch.
                let (nx, ny) = res(160);
                let rect = ode_rect(region, 3.0);
                let mut pts = Vec::with_capacity(nx * ny * 2);
                for j in 0..ny {
                    for i in 0..nx {
                        pts.push(
                            rect.x_min + (rect.x_max - rect.x_min) * i as f64 / (nx - 1) as f64,
                        );
                        pts.push(
                            rect.y_min + (rect.y_max - rect.y_min) * j as f64 / (ny - 1) as f64,
                        );
                    }
                }
                let vals = f.sample(&pts, nx * ny)?;
                let table: std::collections::HashMap<(u64, u64), f64> = pts
                    .chunks(2)
                    .zip(&vals)
                    .map(|(p, v)| ((p[0].to_bits(), p[1].to_bits()), *v))
                    .collect();
                let g = f.real()?;
                let at = |x: f64, y: f64| {
                    table
                        .get(&(x.to_bits(), y.to_bits()))
                        .copied()
                        .unwrap_or_else(|| g.eval(&[x, y]))
                };
                if let Some(levels) = args.get("levels").and_then(Json::as_array) {
                    let sets: Vec<Json> = levels
                        .iter()
                        .filter_map(Json::as_f64)
                        .map(|level| {
                            json!({ "level": level, "curves": to_json(&theorize_math::ode::contour_fn(at, &rect, nx, ny, level)) })
                        })
                        .collect();
                    return Ok(Answer::json(json!(sets)));
                }
                let level = arg_f64(args, "level").unwrap_or(0.0);
                Ok(Answer::json(to_json(&theorize_math::ode::contour_fn(
                    at, &rect, nx, ny, level,
                ))))
            }
            (_, "sample.points") => {
                // Values at given points: `points: [[x, y], …]` (complex: [re, im]).
                let pts: Vec<f64> = args
                    .get("points")
                    .and_then(Json::as_array)
                    .ok_or("sample.points needs args.points = [[x, y], …]")?
                    .iter()
                    .flat_map(|p| p.as_array().cloned().unwrap_or_default())
                    .filter_map(|v| v.as_f64())
                    .collect();
                let k = if f.kind == FuncKind::Complex {
                    2
                } else {
                    f.vars.len().max(1)
                };
                let n = pts.len() / k;
                let vals = f.sample(&pts[..n * k], n)?;
                let dim = vals.len().checked_div(n).unwrap_or(0);
                let mut a = Answer::json(Json::Null);
                let b = a.push_f64(&vals, &[n as u64, dim as u64]);
                a.payload = json!({ "values": b });
                Ok(a)
            }
            (FuncKind::Real, "analysis.criticalPoints") if f.vars.len() == 2 => {
                let g = f.real()?;
                let r = ode_rect(region, 3.0);
                let rect = theorize_math::linalg::calculus::Rect {
                    x0: r.x_min,
                    x1: r.x_max,
                    y0: r.y_min,
                    y1: r.y_max,
                };
                let cp = theorize_math::linalg::calculus::critical_points(
                    &|x, y| g.eval(&[x, y]),
                    &rect,
                    &Default::default(),
                )
                .map_err(|e| e.to_string())?;
                Ok(Answer::json(
                    json!({ "method": "newton-grid", "result": to_json(&cp) }),
                ))
            }
            (FuncKind::Complex, "analysis.zerosPoles") => {
                let g = f.complex()?;
                let s = theorize_math::complex::zeros_and_poles(
                    |z| g.eval(z),
                    &ode_rect(region, 3.0),
                    &Default::default(),
                );
                Ok(Answer::json(
                    json!({ "method": "log-modulus+newton", "items": to_json(&s) }),
                ))
            }
            (FuncKind::Complex, "expr.compile") if f.host.is_none() => {
                let params: Vec<String> = f.env.keys().cloned().collect();
                let glsl = theorize_expr::to_glsl(
                    &f.body,
                    &theorize_expr::GlslOptions::complex(&f.vars[0], &params),
                )
                .map_err(|e| e.to_string())?;
                let values: Vec<f64> = params.iter().map(|p| f.env[p]).collect();
                Ok(Answer::json(
                    json!({ "glsl": glsl, "lib": theorize_expr::GLSL_LIB.as_str(), "params": params, "values": values }),
                ))
            }
            (FuncKind::Map, "orbit" | "cobweb") if f.vars.len() == 1 => {
                let g = f.real()?;
                let x0 = arg_f64(args, "x0").unwrap_or(0.1);
                let n = arg_f64(args, "n").unwrap_or(100.0).clamp(1.0, 1e6) as usize;
                let h = |x: f64| g.eval(&[x]);
                Ok(Answer::json(if kind == "orbit" {
                    json!({ "orbit": theorize_math::ode::orbit(h, x0, n) })
                } else {
                    json!({ "cobweb": theorize_math::ode::cobweb(h, x0, n) })
                }))
            }
            (FuncKind::Curve, "sample.curve") => {
                let (n, _) = res(512);
                let (lo, hi) = (
                    arg_f64(args, "t0").unwrap_or(0.0),
                    arg_f64(args, "t1").unwrap_or(std::f64::consts::TAU),
                );
                let g = f.vector()?;
                let pts: Vec<Vec<f64>> = (0..n)
                    .map(|i| g.eval(&[lo + (hi - lo) * i as f64 / (n - 1) as f64]))
                    .collect();
                Ok(Answer::json(json!({ "points": pts })))
            }
            _ => unsupported(),
        },
        Value::Matrix(m) => match kind {
            "spectrum.density" => spectrum_density(m, args),
            "project.pca" => project_pca(m, args),
            "structure.entries" => {
                // The entries, row-major: { rows, cols, data } with data a buffer.
                let (r, c) = (m.rows(), m.cols());
                let data: Vec<f64> = (0..r)
                    .flat_map(|i| (0..c).map(move |j| (i, j)))
                    .map(|(i, j)| m.get(i, j).unwrap_or(f64::NAN))
                    .collect();
                let mut a = Answer::json(Json::Null);
                let b = a.push_f64(&data, &[r as u64, c as u64]);
                a.payload = json!({ "rows": r, "cols": c, "data": b });
                Ok(a)
            }
            "structure.analysis" => {
                let data: Vec<f64> = (0..m.rows())
                    .flat_map(|i| (0..m.cols()).map(move |j| (i, j)))
                    .map(|(i, j)| m.get(i, j).unwrap_or(f64::NAN))
                    .collect();
                match (m.rows(), m.cols()) {
                    (2, 2) => {
                        let a = theorize_math::linalg::geometry::analyze2(&[
                            data[0], data[1], data[2], data[3],
                        ])
                        .map_err(|e| e.to_string())?;
                        Ok(Answer::json(
                            json!({ "description": a.description.clone(), "analysis": to_json(&a) }),
                        ))
                    }
                    (3, 3) => {
                        let arr: [f64; 9] = data.try_into().map_err(|_| "3×3")?;
                        let a = theorize_math::linalg::geometry::analyze3(&arr)
                            .map_err(|e| e.to_string())?;
                        Ok(Answer::json(
                            json!({ "description": a.description.clone(), "analysis": to_json(&a) }),
                        ))
                    }
                    _ => {
                        Err("structure.analysis is for 2×2 and 3×3 maps; use spectrum.eigen".into())
                    }
                }
            }
            "spectrum.eigen" => {
                let e = m.eigen().map_err(|e| e.to_string())?;
                Ok(Answer::json(to_json(&e)))
            }
            "exact.jordan" => {
                let rows: Vec<Vec<f64>> = (0..m.rows())
                    .map(|i| {
                        (0..m.cols())
                            .map(|j| m.get(i, j).unwrap_or(f64::NAN))
                            .collect()
                    })
                    .collect();
                let rm = theorize_math::linalg::RatMatrix::from_matrix(
                    &Matrix::from_rows(&rows).map_err(|e| e.to_string())?,
                )
                .map_err(|e| e.to_string())?;
                Ok(Answer::json(to_json(
                    &rm.jordan().map_err(|e| e.to_string())?,
                )))
            }
            _ => unsupported(),
        },
        Value::Group(g) => group_query(g, None, kind, args),
        Value::Subgroup(g, h) => group_query(g, Some(h), kind, args),
        Value::Zmod(z) if kind == "structure.table" => {
            let op = args.get("op").and_then(Json::as_str).unwrap_or("mul");
            let t = if op == "add" {
                z.addition_table()
            } else {
                z.multiplication_table()
            }
            .map_err(|e| e.to_string())?;
            Ok(Answer::json(to_json(&t)))
        }
        _ => unsupported(),
    }
}

fn group_query(
    g: &FiniteGroup,
    h: Option<&Subgroup>,
    kind: &str,
    args: &Json,
) -> Result<Answer, String> {
    match kind {
        "structure.table" => Ok(Answer::json(
            json!({ "labels": g.labels(), "table": g.table() }),
        )),
        "structure.characters" => {
            let t = theorize_math::groups::character_table(g)?;
            Ok(Answer::json(character_table_json(
                g,
                &t,
                "burnside (numeric)",
            )))
        }
        "structure.classes" => {
            let c = g.conjugacy_classes();
            Ok(Answer::json(
                json!({ "classes": c.classes, "classOf": c.class_of }),
            ))
        }
        "structure.subgroups" => {
            let lat = g.subgroups();
            let layout = g.lattice_layout(
                &lat,
                args.get("byClass").and_then(Json::as_bool).unwrap_or(false),
            );
            Ok(Answer::json(
                json!({ "lattice": to_json(&lat), "layout": to_json(&layout), "hasse": lat.hasse_edges() }),
            ))
        }
        "structure.cayley" => {
            let gens: Vec<usize> = match args.get("generators").and_then(Json::as_array) {
                Some(a) => a
                    .iter()
                    .filter_map(|x| x.as_str().and_then(|s| g.element(s)))
                    .collect(),
                None => g.generators().to_vec(),
            };
            let graph = g.cayley_graph(&gens);
            let dim = args.get("dim").and_then(Json::as_u64).unwrap_or(2) as usize;
            let layout = g.cayley_layout(LayoutKind::Symmetric, &gens, dim.clamp(2, 3));
            Ok(Answer::json(
                json!({ "graph": to_json(&graph), "positions": layout, "labels": g.labels() }),
            ))
        }
        "structure.cosets" => {
            let h = match h {
                Some(h) => h.clone(),
                None => {
                    let gens: Vec<usize> = args
                        .get("subgroup")
                        .and_then(Json::as_array)
                        .map(|a| {
                            a.iter()
                                .filter_map(|x| x.as_str().and_then(|s| g.element(s)))
                                .collect()
                        })
                        .ok_or("structure.cosets on a group needs args.subgroup = [elements]")?;
                    g.subgroup(&gens)
                }
            };
            let side = if args.get("side").and_then(Json::as_str) == Some("right") {
                theorize_math::groups::CosetSide::Right
            } else {
                theorize_math::groups::CosetSide::Left
            };
            Ok(Answer::json(
                json!({ "cosets": to_json(&g.cosets(&h, side)), "normal": g.is_normal(&h) }),
            ))
        }
        _ => Err(format!("Group does not answer `{kind}`")),
    }
}

/// Empirical spectrum of a matrix with a reference law fitted (args: `bins`, `of`:
/// auto | covariance | eigenvalues | singular, `law`: auto | marchenko-pastur | semicircle | none).
fn spectrum_density(m: &Matrix, args: &Json) -> Result<Answer, String> {
    use theorize_math::linalg::spectra;
    let (r, c) = (m.rows(), m.cols());
    let of = args.get("of").and_then(Json::as_str).unwrap_or("auto");
    let symmetric = r == c && m.is_symmetric(1e-10);
    let of = match of {
        "auto" if symmetric => "eigenvalues",
        "auto" => "covariance",
        o => o,
    };
    let values: Vec<f64> = match of {
        "eigenvalues" if symmetric => m.hermitian_eigenvalues().map_err(|e| e.to_string())?,
        "eigenvalues" => {
            return Err(
                "eigenvalue densities need a symmetric matrix; use of: covariance or singular"
                    .into(),
            );
        }
        "singular" => m.singular_values().map_err(|e| e.to_string())?,
        "covariance" => spectra::covariance_eigenvalues(m).map_err(|e| e.to_string())?,
        o => return Err(format!("unknown `of`: {o}")),
    };
    let law = match args.get("law").and_then(Json::as_str).unwrap_or("auto") {
        "auto" if of == "covariance" => "marchenko-pastur",
        "auto" if of == "eigenvalues" => "semicircle",
        "auto" => "none",
        l => l,
    };
    let fit = match law {
        "marchenko-pastur" if of == "covariance" => Some(
            spectra::fit_marchenko_pastur(&values, c as f64 / r as f64)
                .map_err(|e| e.to_string())?,
        ),
        "marchenko-pastur" => {
            return Err("Marchenko–Pastur applies to covariance spectra (of: covariance)".into());
        }
        "semicircle" => Some(spectra::fit_semicircle(&values).map_err(|e| e.to_string())?),
        "none" => None,
        l => return Err(format!("unknown law: {l}")),
    };
    let n = values.len();
    let bins = args
        .get("bins")
        .and_then(Json::as_u64)
        .map(|b| b as usize)
        .unwrap_or_else(|| ((n as f64).sqrt() * 1.5).clamp(12.0, 120.0) as usize);
    // Leave the atom at zero out of the histogram range so the continuous part is visible.
    let atom = fit.as_ref().map_or(0.0, |f| f.atom);
    let shown: Vec<f64> = if atom > 0.0 {
        values.iter().copied().filter(|v| v.abs() > 1e-9).collect()
    } else {
        values.clone()
    };
    let hist = spectra::histogram(if shown.is_empty() { &values } else { &shown }, bins, None)
        .map_err(|e| e.to_string())?;
    // Re-normalise the bars to the whole sample, so they line up with the law's continuous part.
    let frac = shown.len() as f64 / n.max(1) as f64;
    let hist_density: Vec<f64> = hist
        .density
        .iter()
        .map(|d| d * if shown.is_empty() { 1.0 } else { frac })
        .collect();
    let mean = values.iter().sum::<f64>() / n.max(1) as f64;
    let (lo, hi) = (
        values.iter().copied().fold(f64::INFINITY, f64::min),
        values.iter().copied().fold(f64::NEG_INFINITY, f64::max),
    );
    let mut a = Answer::json(Json::Null);
    let vb = a.push_f64(&values, &[n as u64]);
    a.payload = json!({
        "of": of,
        "values": vb,
        "n": n,
        "shape": [r, c],
        "summary": { "min": lo, "max": hi, "mean": mean },
        "histogram": { "edges": hist.edges, "density": hist_density, "counts": hist.counts },
        "fit": fit.map(|f| json!({
            "law": f.law,
            "params": f.params.into_iter().map(|(k, v)| (k, json!(v))).collect::<serde_json::Map<_, _>>(),
            "x": f.x, "density": f.density, "atom": f.atom, "ks": f.ks,
            "support": [f.support.0, f.support.1], "outliers": f.outliers,
        })),
    });
    Ok(a)
}

/// Principal components of the rows of a data matrix (args: `k` = 2 or 3, `scale`:
/// divide columns by their standard deviation).
fn project_pca(m: &Matrix, args: &Json) -> Result<Answer, String> {
    let (n, p) = (m.rows(), m.cols());
    let k = args
        .get("k")
        .and_then(Json::as_u64)
        .unwrap_or(2)
        .clamp(1, 3) as usize;
    if n < 2 || p < 1 {
        return Err("PCA needs at least 2 rows".into());
    }
    if p > 3000 && n > 3000 {
        return Err(format!(
            "{n} × {p} is too large for PCA here (one side must be ≤ 3000)"
        ));
    }
    let scale = args.get("scale").and_then(Json::as_bool).unwrap_or(false);
    let mean: Vec<f64> = (0..p)
        .map(|j| (0..n).map(|i| m.get(i, j).unwrap_or(0.0)).sum::<f64>() / n as f64)
        .collect();
    let sd: Vec<f64> = (0..p)
        .map(|j| {
            let v = (0..n)
                .map(|i| (m.get(i, j).unwrap_or(0.0) - mean[j]).powi(2))
                .sum::<f64>()
                / (n - 1).max(1) as f64;
            if scale && v > 0.0 { v.sqrt() } else { 1.0 }
        })
        .collect();
    let xc = Matrix::from_fn(n, p, |i, j| (m.get(i, j).unwrap_or(0.0) - mean[j]) / sd[j]);
    let k = k.min(p).min(n);
    // Components from the smaller of the covariance (p × p) and Gram (n × n) matrices.
    let (components, variances): (Vec<Vec<f64>>, Vec<f64>) = if p <= n {
        let c = xc
            .transpose()
            .matmul(&xc)
            .map_err(|e| e.to_string())?
            .scale(1.0 / (n - 1) as f64);
        let e = c.hermitian_eigen().map_err(|e| e.to_string())?;
        let idx: Vec<usize> = (0..p).rev().take(k).collect();
        (
            idx.iter()
                .map(|&j| (0..p).map(|i| e.vectors[(i, j)]).collect())
                .collect(),
            e.values.iter().rev().copied().collect(),
        )
    } else {
        let g = xc.matmul(&xc.transpose()).map_err(|e| e.to_string())?;
        let e = g.hermitian_eigen().map_err(|e| e.to_string())?;
        let mut comps = Vec::new();
        for j in (0..n).rev().take(k) {
            let u: Vec<f64> = (0..n).map(|i| e.vectors[(i, j)]).collect();
            let mut v: Vec<f64> = (0..p)
                .map(|c| (0..n).map(|i| xc.get(i, c).unwrap_or(0.0) * u[i]).sum())
                .collect();
            let norm = v.iter().map(|x| x * x).sum::<f64>().sqrt().max(1e-300);
            v.iter_mut().for_each(|x| *x /= norm);
            comps.push(v);
        }
        (
            comps,
            e.values.iter().rev().map(|v| v / (n - 1) as f64).collect(),
        )
    };
    let total: f64 = variances
        .iter()
        .filter(|v| **v > 0.0)
        .sum::<f64>()
        .max(1e-300);
    let mut coords = Vec::with_capacity(n * k);
    for i in 0..n {
        for comp in &components {
            coords.push(
                (0..p)
                    .map(|j| xc.get(i, j).unwrap_or(0.0) * comp[j])
                    .sum::<f64>(),
            );
        }
    }
    let flat: Vec<f64> = components.iter().flatten().copied().collect();
    let mut a = Answer::json(Json::Null);
    let cb = a.push_f64(&coords, &[n as u64, k as u64]);
    let pb = a.push_f64(&flat, &[k as u64, p as u64]);
    a.payload = json!({
        "method": "pca",
        "coords": cb,
        "components": pb,
        "explained": variances.iter().take(k).map(|v| v.max(0.0) / total).collect::<Vec<_>>(),
        "variances": variances.iter().take(k.max(10).min(variances.len())).collect::<Vec<_>>(),
        "mean": mean,
        "n": n, "d": p, "k": k,
    });
    Ok(a)
}

/// The character table of the group generated by permutations in cycle notation (for
/// representations defined in Python: the host sends its group's generators).
pub fn character_table_of_permutations(gens: &[String]) -> Result<Json, String> {
    let perms = gens
        .iter()
        .map(|g| Perm::parse(g).map_err(|e| e.to_string()))
        .collect::<Result<Vec<_>, _>>()?;
    let g = FiniteGroup::from_permutations(&perms).map_err(|e| e.to_string())?;
    let t = theorize_math::groups::character_table(&g)?;
    Ok(character_table_json(&g, &t, "burnside (numeric)"))
}

/// The character table payload shared by the native and the Sage (GAP) answers.
fn character_table_json(
    g: &FiniteGroup,
    t: &theorize_math::groups::CharacterTable,
    method: &str,
) -> Json {
    json!({
        "method": method,
        "order": g.order(),
        "classes": t.classes.iter().map(|c| json!({
            "rep": g.label(c.rep), "size": c.size, "order": c.order,
            "centralizer": c.centralizer, "square": c.square,
        })).collect::<Vec<_>>(),
        "characters": t.characters.iter().enumerate().map(|(i, ch)| json!({
            "name": format!("χ{}", i + 1),
            "degree": ch.degree,
            "indicator": ch.indicator,
            "kernel": ch.kernel,
            "values": ch.values.iter().zip(&ch.exact).map(|(v, e)| json!({
                "re": v.re, "im": v.im,
                "text": e.as_ref().map(|e| e.text.clone()),
                "latex": e.as_ref().map(|e| e.latex.clone()),
            })).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
        "residual": t.residual,
        "exact": t.characters.iter().all(|c| c.exact.iter().all(Option::is_some)),
    })
}

/// A real number as a value: whole numbers stay integers (so `A * (1, 0) == (2, 3)`).
fn real_value(x: f64) -> Value {
    if x.is_finite() && x == x.round() && x.abs() < 9.0e15 {
        Value::Int(x as i64)
    } else {
        Value::Real(x)
    }
}
