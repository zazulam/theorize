//! Static analysis of Python notebook cells.
//!
//! [`analyse`] parses one cell with Ruff's error-recovering parser and works out which names the
//! cell binds at module scope (`defines`, `imports`) and which free names it reads from the shared
//! namespace (`reads`). The engine uses this to build the dependency graph between cells before
//! anything runs.
//!
//! The analysis is a two-phase scope walk: first every scope (module, function, lambda, class,
//! comprehension, PEP 695 annotation scope) records the names it binds, its `global`/`nonlocal`
//! declarations and the names it loads; then each load is resolved with Python's LEGB rules
//! (class scopes are invisible to nested scopes). Deferring resolution gives Python's "any binding
//! anywhere in the function makes the name local" rule for free, and also implements the cell rule
//! that a name defined anywhere in the cell is never a read, regardless of order.

use std::collections::{BTreeSet, HashSet};
use std::ops::Range;

use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{
    Comprehension, ExceptHandler, Expr, ExprContext, Parameters, Pattern, Stmt, TypeParam,
    TypeParams,
};
use ruff_python_parser::{Mode, ParseOptions, parse_unchecked};

/// Result of statically analysing one Python cell.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PyCellStatic {
    /// Names bound at the cell's top level (module scope), in first-binding order, excluding imports.
    pub defines: Vec<String>,
    /// Names bound at top level by `import` / `from … import` (kept separate: re-importing in several cells is fine).
    pub imports: Vec<String>,
    /// Free names the cell reads from the shared namespace: any scope (including bodies of
    /// functions, lambdas, comprehensions, classes) that loads a name not bound locally in that
    /// scope or an enclosing function scope, and not bound in this cell's own top level, and not a
    /// Python builtin. Sorted set.
    pub reads: BTreeSet<String>,
    /// Whether the last top-level statement is a bare expression (its value is displayed).
    pub ends_with_expr: bool,
    /// Syntax errors: (message, byte range within the cell source).
    pub diagnostics: Vec<(String, Option<Range<usize>>)>,
}

/// Names never reported as reads: `dir(builtins)` for CPython 3.12, plus `__builtins__` (always in
/// module globals) and `th`, the notebook's pre-bound API module.
const IMPLICIT: &str = "\
    ArithmeticError AssertionError AttributeError BaseException BaseExceptionGroup BlockingIOError \
    BrokenPipeError BufferError BytesWarning ChildProcessError ConnectionAbortedError \
    ConnectionError ConnectionRefusedError ConnectionResetError DeprecationWarning EOFError \
    Ellipsis EncodingWarning EnvironmentError Exception ExceptionGroup False FileExistsError \
    FileNotFoundError FloatingPointError FutureWarning GeneratorExit IOError ImportError \
    ImportWarning IndentationError IndexError InterruptedError IsADirectoryError KeyError \
    KeyboardInterrupt LookupError MemoryError ModuleNotFoundError NameError None \
    NotADirectoryError NotImplemented NotImplementedError OSError OverflowError \
    PendingDeprecationWarning PermissionError ProcessLookupError RecursionError ReferenceError \
    ResourceWarning RuntimeError RuntimeWarning StopAsyncIteration StopIteration SyntaxError \
    SyntaxWarning SystemError SystemExit TabError TimeoutError True TypeError UnboundLocalError \
    UnicodeDecodeError UnicodeEncodeError UnicodeError UnicodeTranslateError UnicodeWarning \
    UserWarning ValueError Warning ZeroDivisionError __build_class__ __builtins__ __debug__ \
    __doc__ __import__ __loader__ __name__ __package__ __spec__ abs aiter all anext any ascii bin \
    bool breakpoint bytearray bytes callable chr classmethod compile complex copyright credits \
    delattr dict dir divmod enumerate eval exec exit filter float format frozenset getattr globals \
    hasattr hash help hex id input int isinstance issubclass iter len license list locals map max \
    memoryview min next object oct open ord pow print property quit range repr reversed round set \
    setattr slice sorted staticmethod str sum super tuple type vars zip th";

/// Analyse one cell. Never panics; syntax errors are reported in `diagnostics` and the analysis
/// runs on whatever the parser recovered.
pub fn analyse(src: &str) -> PyCellStatic {
    // Parsing and walking grow the stack as they go, but dropping a deeply nested tree
    // recurses too, and Windows' 1 MB stacks (and its larger debug frames) overflow on
    // pathological input. Run the whole analysis, drop included, with room to spare: the
    // stack is reserved, not committed, so this costs little.
    stacker::maybe_grow(16 * 1024 * 1024, 64 * 1024 * 1024, || analyse_inner(src))
}

fn analyse_inner(src: &str) -> PyCellStatic {
    let parsed = parse_unchecked(src, ParseOptions::from(Mode::Module));
    let diagnostics = parsed
        .errors()
        .iter()
        .map(|e| {
            let (s, t) = (
                usize::from(e.location.start()),
                usize::from(e.location.end()),
            );
            let r = s.min(src.len())..t.min(src.len());
            (e.error.to_string(), Some(r))
        })
        .collect();
    let Some(module) = parsed.syntax().as_module() else {
        return PyCellStatic {
            diagnostics,
            ..Default::default()
        };
    };

    let mut a = Analyser::default();
    a.scopes.push(Scope::new(Kind::Module, None));
    a.visit_body(&module.body);

    let module_bound: HashSet<&str> = a
        .defines
        .iter()
        .chain(&a.imports)
        .map(String::as_str)
        .collect();
    let mut reads = BTreeSet::new();
    for (i, scope) in a.scopes.iter().enumerate() {
        for name in &scope.loads {
            if a.resolves_to_module(i, name)
                && !module_bound.contains(name.as_str())
                && !IMPLICIT.split_ascii_whitespace().any(|b| b == name)
            {
                reads.insert(name.clone());
            }
        }
    }

    PyCellStatic {
        ends_with_expr: matches!(module.body.last(), Some(Stmt::Expr(_))),
        defines: a.defines,
        imports: a.imports,
        reads,
        diagnostics,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Module,
    /// Functions, lambdas, and PEP 695 annotation scopes (type parameters, `type` aliases).
    Function,
    Class,
    Comprehension,
}

struct Scope {
    kind: Kind,
    parent: Option<usize>,
    /// Names bound anywhere in this scope (module scope uses `Analyser::defines/imports`).
    bound: HashSet<String>,
    globals: HashSet<String>,
    nonlocals: HashSet<String>,
    /// Names loaded in this scope, resolved after the walk.
    loads: Vec<String>,
}

impl Scope {
    fn new(kind: Kind, parent: Option<usize>) -> Self {
        Self {
            kind,
            parent,
            bound: HashSet::new(),
            globals: HashSet::new(),
            nonlocals: HashSet::new(),
            loads: Vec::new(),
        }
    }
}

#[derive(Default)]
struct Analyser {
    scopes: Vec<Scope>,
    /// Index of the scope currently being walked.
    cur: usize,
    defines: Vec<String>,
    imports: Vec<String>,
}

impl Analyser {
    /// Does a load of `name` in scope `i` fall through to module globals?
    fn resolves_to_module(&self, mut i: usize, name: &str) -> bool {
        let mut first = true;
        loop {
            let s = &self.scopes[i];
            // Class scopes are visible only to code directly in the class body.
            if first || s.kind != Kind::Class {
                if s.kind == Kind::Module || s.globals.contains(name) {
                    return true;
                }
                if s.bound.contains(name) && !s.nonlocals.contains(name) {
                    return false;
                }
            }
            first = false;
            match s.parent {
                Some(p) => i = p,
                None => return true,
            }
        }
    }

    /// Record a binding of `name` in scope `i` (redirected to module scope by `global`).
    fn bind_in(&mut self, i: usize, name: &str, import: bool) {
        let s = &mut self.scopes[i];
        if s.kind == Kind::Module || s.globals.contains(name) {
            let list = if import {
                &mut self.imports
            } else {
                &mut self.defines
            };
            if !list.iter().any(|n| n == name) {
                list.push(name.to_owned());
            }
        } else {
            s.bound.insert(name.to_owned());
        }
    }

    fn bind(&mut self, name: &str) {
        self.bind_in(self.cur, name, false);
    }

    fn push(&mut self, kind: Kind) -> usize {
        let saved = self.cur;
        self.scopes.push(Scope::new(kind, Some(saved)));
        self.cur = self.scopes.len() - 1;
        saved
    }

    /// Enter a PEP 695 annotation scope if there are type parameters; returns the scope to restore.
    fn type_param_scope(&mut self, tps: Option<&TypeParams>) -> usize {
        let saved = self.cur;
        if let Some(tps) = tps {
            self.push(Kind::Function);
            self.visit_type_params(tps);
        }
        saved
    }

    fn bind_params(&mut self, params: &Parameters) {
        for p in params.iter() {
            self.bind(p.name().as_str());
        }
    }

    /// Comprehension: the first iterable is evaluated in the enclosing scope, everything else in
    /// a fresh scope.
    fn comprehension(&mut self, gens: &[Comprehension], elts: &[&Expr]) {
        let Some(first) = gens.first() else { return };
        self.visit_expr(&first.iter);
        let saved = self.push(Kind::Comprehension);
        for (i, g) in gens.iter().enumerate() {
            if i > 0 {
                self.visit_expr(&g.iter);
            }
            self.visit_expr(&g.target);
            for cond in &g.ifs {
                self.visit_expr(cond);
            }
        }
        for e in elts {
            self.visit_expr(e);
        }
        self.cur = saved;
    }

    /// Nearest enclosing scope that is not a comprehension (where a walrus binds, PEP 572).
    fn walrus_scope(&self) -> usize {
        let mut i = self.cur;
        while self.scopes[i].kind == Kind::Comprehension {
            match self.scopes[i].parent {
                Some(p) => i = p,
                None => break,
            }
        }
        i
    }
}

impl<'a> Visitor<'a> for Analyser {
    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        // Guard against stack overflow on pathologically nested input.
        stacker::maybe_grow(64 * 1024, 1024 * 1024, || self.stmt(stmt));
    }

    fn visit_expr(&mut self, expr: &'a Expr) {
        stacker::maybe_grow(64 * 1024, 1024 * 1024, || self.expr(expr));
    }

    fn visit_except_handler(&mut self, handler: &'a ExceptHandler) {
        let ExceptHandler::ExceptHandler(h) = handler;
        if let Some(name) = &h.name {
            self.bind(name.as_str());
        }
        visitor::walk_except_handler(self, handler);
    }

    fn visit_pattern(&mut self, pattern: &'a Pattern) {
        let name = match pattern {
            Pattern::MatchAs(p) => p.name.as_ref(),
            Pattern::MatchStar(p) => p.name.as_ref(),
            Pattern::MatchMapping(p) => p.rest.as_ref(),
            _ => None,
        };
        // Sub-patterns bind first (`[a, b] as c`, `{..., **rest}`), matching source order.
        visitor::walk_pattern(self, pattern);
        if let Some(name) = name {
            self.bind(name.as_str());
        }
    }

    fn visit_type_param(&mut self, tp: &'a TypeParam) {
        self.bind(tp.name().as_str());
        visitor::walk_type_param(self, tp);
    }
}

impl Analyser {
    fn stmt(&mut self, stmt: &Stmt) {
        match stmt {
            Stmt::FunctionDef(f) => {
                // Decorators and defaults run in the enclosing scope; annotations in the
                // annotation scope if there are type parameters.
                for d in &f.decorator_list {
                    self.visit_expr(&d.expression);
                }
                self.bind(f.name.as_str());
                for d in f
                    .parameters
                    .iter_non_variadic_params()
                    .filter_map(|p| p.default())
                {
                    self.visit_expr(d);
                }
                let outer = self.type_param_scope(f.type_params.as_deref());
                for p in f.parameters.iter() {
                    if let Some(ann) = p.annotation() {
                        self.visit_annotation(ann);
                    }
                }
                if let Some(r) = &f.returns {
                    self.visit_annotation(r);
                }
                self.push(Kind::Function);
                self.bind_params(&f.parameters);
                self.visit_body(&f.body);
                self.cur = outer;
            }
            Stmt::ClassDef(c) => {
                for d in &c.decorator_list {
                    self.visit_expr(&d.expression);
                }
                self.bind(c.name.as_str());
                let outer = self.type_param_scope(c.type_params.as_deref());
                if let Some(args) = &c.arguments {
                    self.visit_arguments(args);
                }
                self.push(Kind::Class);
                self.visit_body(&c.body);
                self.cur = outer;
            }
            Stmt::TypeAlias(t) => {
                if let Expr::Name(n) = t.name.as_ref() {
                    self.bind(n.id.as_str());
                }
                // The value is lazily evaluated in its own annotation scope.
                let outer = self.cur;
                self.push(Kind::Function);
                if let Some(tps) = &t.type_params {
                    self.visit_type_params(tps);
                }
                self.visit_expr(&t.value);
                self.cur = outer;
            }
            Stmt::Import(i) => {
                for alias in &i.names {
                    // `import a.b.c` binds `a`; `import a.b as c` binds `c`.
                    let name = match &alias.asname {
                        Some(a) => a.as_str(),
                        None => alias.name.as_str().split('.').next().unwrap_or_default(),
                    };
                    self.bind_in(self.cur, name, true);
                }
            }
            Stmt::ImportFrom(i) => {
                for alias in &i.names {
                    let name = alias.asname.as_ref().unwrap_or(&alias.name).as_str();
                    if name != "*" {
                        self.bind_in(self.cur, name, true);
                    }
                }
            }
            Stmt::Global(g) => {
                if self.scopes[self.cur].kind != Kind::Module {
                    let names = g.names.iter().map(|n| n.to_string());
                    self.scopes[self.cur].globals.extend(names);
                }
            }
            Stmt::Nonlocal(n) => {
                let names = n.names.iter().map(|n| n.to_string());
                self.scopes[self.cur].nonlocals.extend(names);
            }
            Stmt::AnnAssign(a) => {
                self.visit_annotation(&a.annotation);
                if let Some(v) = &a.value {
                    self.visit_expr(v);
                    self.visit_expr(&a.target);
                } else if let Expr::Name(n) = a.target.as_ref() {
                    // `x: int` binds nothing at runtime, but still makes `x` local to a function.
                    if self.scopes[self.cur].kind == Kind::Function {
                        self.bind(n.id.as_str());
                    }
                } else {
                    // `a.b: int` still evaluates `a`.
                    self.visit_expr(&a.target);
                }
            }
            _ => visitor::walk_stmt(self, stmt),
        }
    }

    fn expr(&mut self, expr: &Expr) {
        match expr {
            Expr::Name(n) => match n.ctx {
                ExprContext::Load => self.scopes[self.cur].loads.push(n.id.to_string()),
                ExprContext::Store => self.bind(n.id.as_str()),
                ExprContext::Del | ExprContext::Invalid => {}
            },
            Expr::Named(n) => {
                self.visit_expr(&n.value);
                if let Expr::Name(t) = n.target.as_ref() {
                    let s = self.walrus_scope();
                    self.bind_in(s, t.id.as_str(), false);
                }
            }
            Expr::Lambda(l) => {
                if let Some(p) = &l.parameters {
                    visitor::walk_parameters(self, p);
                }
                let outer = self.push(Kind::Function);
                if let Some(p) = &l.parameters {
                    self.bind_params(p);
                }
                self.visit_expr(&l.body);
                self.cur = outer;
            }
            Expr::ListComp(c) => self.comprehension(&c.generators, &[&c.elt]),
            Expr::SetComp(c) => self.comprehension(&c.generators, &[&c.elt]),
            Expr::Generator(c) => self.comprehension(&c.generators, &[&c.elt]),
            Expr::DictComp(c) => {
                let elts: Vec<&Expr> = c.key.as_deref().into_iter().chain([&*c.value]).collect();
                self.comprehension(&c.generators, &elts);
            }
            _ => visitor::walk_expr(self, expr),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reads(src: &str) -> Vec<String> {
        analyse(src).reads.into_iter().collect()
    }
    fn defines(src: &str) -> Vec<String> {
        analyse(src).defines
    }
    fn v(names: &[&str]) -> Vec<String> {
        names.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn spec_example() {
        let r = analyse(
            "import numpy as np\n\
             mu = th.param(\"mu\", 0.3, -1, 1)\n\
             F = th.VectorField(lambda x, y: (mu*x - y - x*(x**2 + y**2), x + mu*y - k*y))\n\
             def g(t, *, s=G):\n    z = t + w\n    return [z*q for q in range(3)]\n",
        );
        assert_eq!(r.defines, v(&["mu", "F", "g"]));
        assert_eq!(r.imports, v(&["np"]));
        assert_eq!(r.reads.into_iter().collect::<Vec<_>>(), v(&["G", "k", "w"]));
        assert!(!r.ends_with_expr);
        assert!(r.diagnostics.is_empty());
    }

    #[test]
    fn unpacking_and_starred() {
        assert_eq!(
            defines("a, (b, [c, *d]) = e\nf = g = 1"),
            v(&["a", "b", "c", "d", "f", "g"])
        );
        assert_eq!(reads("a, (b, [c, *d]) = e"), v(&["e"]));
    }

    #[test]
    fn annotated_assignment() {
        let r = analyse("x: int = y\nz: Foo\n");
        assert_eq!(r.defines, v(&["x"]));
        assert_eq!(r.reads.into_iter().collect::<Vec<_>>(), v(&["Foo", "y"]));
        // In a function a bare annotation makes the name local.
        assert_eq!(reads("def f():\n    z: int\n    return z\n"), v(&[]));
    }

    #[test]
    fn augmented_assignment() {
        let r = analyse("x += 1\ny.attr += z");
        assert_eq!(r.defines, v(&["x"]));
        assert_eq!(r.reads.into_iter().collect::<Vec<_>>(), v(&["y", "z"]));
    }

    #[test]
    fn walrus() {
        assert_eq!(defines("if (n := 10) > 5: pass"), v(&["n"]));
        // PEP 572: walrus in a comprehension binds in the containing scope.
        let r = analyse("ys = [last := x for x in xs]");
        assert_eq!(r.defines, v(&["last", "ys"]));
        assert_eq!(r.reads.into_iter().collect::<Vec<_>>(), v(&["xs"]));
        // ...but in a function it binds in the function.
        assert_eq!(
            defines("def f():\n    [t := 1 for _ in a]\n    return t"),
            v(&["f"])
        );
    }

    #[test]
    fn for_with_except_targets() {
        let src = "for i, j in pairs: pass\nwith open(p) as fh, ctx() as (u, w): pass\n\
                   try: pass\nexcept ValueError as err: pass\n";
        let r = analyse(src);
        assert_eq!(r.defines, v(&["i", "j", "fh", "u", "w", "err"]));
        assert_eq!(
            r.reads.into_iter().collect::<Vec<_>>(),
            v(&["ctx", "p", "pairs"])
        );
    }

    #[test]
    fn def_class_and_del() {
        let r = analyse("def f(): pass\nclass C: pass\ndel q\ndel a[k]");
        assert_eq!(r.defines, v(&["f", "C"]));
        assert_eq!(r.reads.into_iter().collect::<Vec<_>>(), v(&["a", "k"]));
    }

    #[test]
    fn imports() {
        let r = analyse(
            "import os.path\nimport a.b as c\nfrom m import x, y as z\nfrom . import rel\nfrom s import *",
        );
        assert_eq!(r.imports, v(&["os", "c", "x", "z", "rel"]));
        assert!(r.defines.is_empty() && r.reads.is_empty());
        // Imports inside a function are local to it.
        let r = analyse("def f():\n    import math\n    return math.pi");
        assert!(r.imports.is_empty() && r.reads.is_empty());
    }

    #[test]
    fn global_in_function_defines() {
        let r = analyse(
            "def f():\n    global counter, other\n    counter = counter + 1\n    return other",
        );
        assert_eq!(r.defines, v(&["f", "counter"]));
        assert_eq!(
            reads("def f():\n    global other\n    return other"),
            v(&["other"])
        );
    }

    #[test]
    fn nonlocal() {
        let src =
            "def f():\n    n = 0\n    def g():\n        nonlocal n\n        n += 1\n    return g";
        assert_eq!(reads(src), v(&[]));
    }

    #[test]
    fn match_captures() {
        let src = "match cmd:\n    case [Point(x=px), *rest]: pass\n    case {'k': kv, **others}: pass\n    \
                   case Color.RED | Color.BLUE as alias: pass\n";
        let r = analyse(src);
        assert_eq!(r.defines, v(&["px", "rest", "kv", "others", "alias"]));
        assert_eq!(
            r.reads.into_iter().collect::<Vec<_>>(),
            v(&["Color", "Point", "cmd"])
        );
    }

    #[test]
    fn type_alias() {
        let r = analyse("type Pair[T] = tuple[T, T]\ntype V = list[Elem]");
        assert_eq!(r.defines, v(&["Pair", "V"]));
        assert_eq!(r.reads.into_iter().collect::<Vec<_>>(), v(&["Elem"]));
        assert!(r.diagnostics.is_empty());
    }

    #[test]
    fn generic_function_type_params() {
        let r = analyse("def first[T: Bound](xs: list[T]) -> T:\n    return xs[0]");
        assert_eq!(r.defines, v(&["first"]));
        assert_eq!(r.reads.into_iter().collect::<Vec<_>>(), v(&["Bound"]));
    }

    #[test]
    fn defined_and_read_in_same_cell_in_any_order() {
        assert_eq!(reads("print(a)\na = 1"), v(&[]));
        assert_eq!(reads("def f(): return later\nlater = 2"), v(&[]));
    }

    #[test]
    fn function_parameters_all_kinds() {
        let src = "def f(a, /, b, *args, c, d=1, **kw):\n    return a+b+c+d+args+kw+e";
        assert_eq!(reads(src), v(&["e"]));
        assert_eq!(
            reads("h = lambda p, *q, r=s, **t: p+q+r+t+u"),
            v(&["s", "u"])
        );
    }

    #[test]
    fn function_local_anywhere_in_body() {
        // Assignment after use still makes `x` local to the function (UnboundLocalError at runtime).
        assert_eq!(reads("def f():\n    print(x)\n    x = 1"), v(&[]));
        assert_eq!(
            reads("def f():\n    if c:\n        for y in r: pass\n    return y"),
            v(&["c", "r"])
        );
    }

    #[test]
    fn closures_see_enclosing_function_locals() {
        let src = "def outer(a):\n    b = 1\n    def inner():\n        return a + b + c\n    return inner";
        assert_eq!(reads(src), v(&["c"]));
    }

    #[test]
    fn decorators_defaults_annotations_in_enclosing_scope() {
        let src = "@deco(arg)\ndef f(x: XT = dflt, *a: AT) -> RT:\n    return x";
        assert_eq!(reads(src), v(&["AT", "RT", "XT", "arg", "deco", "dflt"]));
        // A default referencing the parameter's own name reads the enclosing binding.
        assert_eq!(reads("def f(x=x): return x"), v(&["x"]));
    }

    #[test]
    fn class_body_not_visible_to_methods() {
        let src = "class C(Base, metaclass=Meta):\n    k = 1\n    j = k + 1\n    def m(self):\n        return k\n";
        let r = analyse(src);
        assert_eq!(r.defines, v(&["C"]));
        assert_eq!(
            r.reads.into_iter().collect::<Vec<_>>(),
            v(&["Base", "Meta", "k"])
        );
        // Class-level comprehension: first iterable sees the class scope, the element does not.
        assert_eq!(
            reads("class D:\n    n = 3\n    xs = [n for _ in range(n)]"),
            v(&["n"])
        );
        assert_eq!(
            reads("class D:\n    n = 3\n    xs = [i for i in range(n)]"),
            v(&[])
        );
    }

    #[test]
    fn class_in_function_sees_function_locals() {
        let src = "def f():\n    v = 1\n    class K:\n        w = v\n        def m(self): return v\n    return K";
        assert_eq!(reads(src), v(&[]));
    }

    #[test]
    fn comprehension_scopes() {
        let r = analyse(
            "s = {k: val for k, val in d.items() if k in keep}\ng = (i*j for i in a for j in range(i))",
        );
        assert_eq!(r.defines, v(&["s", "g"]));
        assert_eq!(
            r.reads.into_iter().collect::<Vec<_>>(),
            v(&["a", "d", "keep"])
        );
        // Comprehension variables don't leak.
        assert_eq!(reads("[q for q in z]\nprint(q)"), v(&["q", "z"]));
    }

    #[test]
    fn builtins_and_th_excluded() {
        assert_eq!(
            reads("print(len(range(3)), __name__, ValueError, th.x, None, True, Exception)"),
            v(&[])
        );
    }

    #[test]
    fn attributes_and_fstrings() {
        assert_eq!(reads("a.b.c(d.e)"), v(&["a", "d"]));
        assert_eq!(
            reads("s = f\"{x!r:>{width}} and {y.z} {'lit'}\""),
            v(&["width", "x", "y"])
        );
        assert_eq!(reads("s = 'just {text}'"), v(&[]));
    }

    #[test]
    fn ends_with_expr() {
        assert!(analyse("x = 1\nx + 1\n").ends_with_expr);
        assert!(analyse("x\n# comment\n").ends_with_expr);
        assert!(!analyse("x\ny = 2").ends_with_expr);
        assert!(!analyse("").ends_with_expr);
        assert!(!analyse("if a:\n    b\n").ends_with_expr);
    }

    #[test]
    fn diagnostics_have_byte_ranges() {
        let src = "é = 1\nx = (1 +\n";
        let r = analyse(src);
        assert!(!r.diagnostics.is_empty());
        for (msg, range) in &r.diagnostics {
            assert!(!msg.is_empty());
            let range = range.clone().unwrap();
            assert!(range.start <= range.end && range.end <= src.len());
            assert!(src.is_char_boundary(range.start) && src.is_char_boundary(range.end));
        }
        // Analysis still runs on the recovered tree.
        assert_eq!(r.defines, v(&["é", "x"]));
        let r = analyse("def f(:\n    pass\ny = q");
        assert!(!r.diagnostics.is_empty());
        assert!(r.reads.contains("q"));
    }

    #[test]
    fn never_panics_on_truncations_and_garbage() {
        let programs = [
            "import numpy as np\nmu = th.param(\"mu\", 0.3, -1, 1)\nF = th.VectorField(lambda x, y: (mu*x - y, x + k*y))\n",
            "@d\nclass C[T](B):\n    x: int = 1\n    def m(self, *a, **k) -> T:\n        global g\n        g = [z := i for i in a if (w := i)]\n        return f\"{g!r:{w}}\"\n",
            "match p:\n    case {'a': [1, *r], **kw} if r: pass\n    case C(x=1) | D() as e: pass\ntype X[*Ts, **P] = Y\n",
            "try:\n    async def f():\n        async with a as b:\n            async for c in d: await e\nexcept* E as ex:\n    del ex\nfinally:\n    lambda: (yield)\n",
        ];
        // Deterministic pseudo-random truncations and byte splices.
        let mut seed: u64 = 0x2545_F491_4F6C_DD1D;
        let mut rnd = |n: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % n.max(1) as u64) as usize
        };
        for p in programs {
            for end in (0..=p.len()).filter(|&i| p.is_char_boundary(i)) {
                analyse(&p[..end]);
            }
            for _ in 0..200 {
                let (a, b) = (rnd(p.len()), rnd(p.len()));
                let (a, b) = (a.min(b), a.max(b));
                if p.is_char_boundary(a) && p.is_char_boundary(b) {
                    let spliced = format!("{}{}{}", &p[b..], &p[..a], &p[a..b]);
                    analyse(&spliced);
                }
            }
        }
        for junk in [
            "(",
            ")",
            "\t\n  x",
            "\\",
            "f'{",
            "'''",
            "def",
            "class:",
            "lambda",
            "@",
            "\u{feff}x",
        ] {
            analyse(junk);
        }
    }

    #[test]
    fn deep_nesting_does_not_overflow() {
        let n = 20_000;
        analyse(&format!("x = {}1{}", "(".repeat(n), ")".repeat(n)));
        analyse(&format!("x = {}1", "-".repeat(n)));
        analyse(&format!("x = {}", "[".repeat(n)));
    }
}
