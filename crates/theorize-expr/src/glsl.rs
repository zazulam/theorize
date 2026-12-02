//! Shader code generation (GLSL ES 3.0, as WebGL2 uses).
//!
//! Complex mode is ported from v1: values are `vec2` (re, im), the variable is
//! the GLSL `vec2 z`, parameters are real uniforms `u_p[k]` (as
//! `vec2(u_p[k],0.0)`), and functions come from [`GLSL_LIB`]
//! (`cmul cdiv cexp clog cpow cpowi csqrt csin … cgamma`). Integer powers with
//! `|k| <= 64` use `cpowi`, `e^w` uses `cexp`.
//!
//! Real mode emits `float` code: variables map to GLSL expressions the caller
//! names (e.g. `x` → `p.x`), parameters are `u_p[k]`, and integer powers use
//! `rpowi` from [`GLSL_REAL_LIB`] (GLSL's `pow` is undefined for negative
//! bases).
//!
//! WGSL is not implemented yet ([`to_wgsl`] returns an error).

use std::fmt::Write;

use crate::ast::{BinaryOp, Expr, Node, UnaryOp};
use crate::builtins;
use crate::error::CodegenError;
use crate::eval::small_int;
use crate::functions::LANCZOS;

/// Which kind of code to emit.
#[derive(Debug, Clone, PartialEq)]
pub enum GlslMode {
    /// `vec2` complex code in the GLSL variable `z`; `var` is the source name.
    Complex { var: String },
    /// `float` code; each source variable maps to a GLSL expression.
    Real { vars: Vec<(String, String)> },
}

/// Options for [`to_glsl`].
#[derive(Debug, Clone, PartialEq)]
pub struct GlslOptions {
    pub mode: GlslMode,
    /// Parameter names; parameter `k` is `uniform[k]`.
    pub params: Vec<String>,
    /// Name of the `float` uniform array holding parameter values (v1: `u_p`).
    pub uniform: String,
}

impl GlslOptions {
    /// v1 complex mode: variable `var`, parameters in `u_p`.
    pub fn complex(var: &str, params: &[String]) -> Self {
        GlslOptions {
            mode: GlslMode::Complex { var: var.into() },
            params: params.to_vec(),
            uniform: "u_p".into(),
        }
    }
    /// Real mode with `(source name, GLSL expression)` pairs.
    pub fn real(vars: &[(&str, &str)], params: &[String]) -> Self {
        GlslOptions {
            mode: GlslMode::Real {
                vars: vars
                    .iter()
                    .map(|(a, b)| (a.to_string(), b.to_string()))
                    .collect(),
            },
            params: params.to_vec(),
            uniform: "u_p".into(),
        }
    }
}

/// A GLSL float literal (always has a `.` or an exponent).
pub fn glsl_float(x: f64) -> String {
    let s = format!("{x:?}");
    if s.contains(['.', 'e', 'N', 'i']) {
        s
    } else {
        format!("{s}.0")
    }
}

fn lanczos_list() -> String {
    LANCZOS
        .iter()
        .map(|c| glsl_float(*c))
        .collect::<Vec<_>>()
        .join(",")
}

/// Complex helper library (v1 `GLSL_LIB`). Include it once before code from
/// [`to_glsl`] in complex mode.
pub static GLSL_LIB: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
    format!(
        r#"
const float PI=3.14159265358979;
vec2 cmul(vec2 a,vec2 b){{return vec2(a.x*b.x-a.y*b.y,a.x*b.y+a.y*b.x);}}
vec2 cdiv(vec2 a,vec2 b){{return vec2(a.x*b.x+a.y*b.y,a.y*b.x-a.x*b.y)/dot(b,b);}}
vec2 cexp(vec2 z){{return exp(z.x)*vec2(cos(z.y),sin(z.y));}}
vec2 clog(vec2 z){{return vec2(log(length(z)),atan(z.y,z.x));}}
vec2 cpow(vec2 a,vec2 b){{return dot(a,a)==0.0?vec2(0.0):cexp(cmul(b,clog(a)));}}
vec2 cpowi(vec2 z,int n){{vec2 r=vec2(1.0,0.0);vec2 b=z;int m=n<0?-n:n;for(int k=0;k<7;k++){{if(m==0)break;if((m&1)==1)r=cmul(r,b);b=cmul(b,b);m=m>>1;}}return n<0?cdiv(vec2(1.0,0.0),r):r;}}
vec2 csqrt(vec2 z){{float r=length(z);float a=sqrt(0.5*(r+z.x));float b=sqrt(max(0.0,0.5*(r-z.x)));return vec2(a,z.y<0.0?-b:b);}}
vec2 csin(vec2 z){{return vec2(sin(z.x)*cosh(z.y),cos(z.x)*sinh(z.y));}}
vec2 ccos(vec2 z){{return vec2(cos(z.x)*cosh(z.y),-sin(z.x)*sinh(z.y));}}
vec2 ctan(vec2 z){{return cdiv(csin(z),ccos(z));}}
vec2 csec(vec2 z){{return cdiv(vec2(1.0,0.0),ccos(z));}}
vec2 ccsc(vec2 z){{return cdiv(vec2(1.0,0.0),csin(z));}}
vec2 ccot(vec2 z){{return cdiv(ccos(z),csin(z));}}
vec2 csinh(vec2 z){{return vec2(sinh(z.x)*cos(z.y),cosh(z.x)*sin(z.y));}}
vec2 ccosh(vec2 z){{return vec2(cosh(z.x)*cos(z.y),sinh(z.x)*sin(z.y));}}
vec2 ctanh(vec2 z){{return cdiv(csinh(z),ccosh(z));}}
vec2 casin(vec2 z){{vec2 l=clog(vec2(-z.y,z.x)+csqrt(vec2(1.0,0.0)-cmul(z,z)));return vec2(l.y,-l.x);}}
vec2 cacos(vec2 z){{vec2 a=casin(z);return vec2(PI/2.0-a.x,-a.y);}}
vec2 catan(vec2 z){{vec2 d=clog(vec2(1.0+z.y,-z.x))-clog(vec2(1.0-z.y,z.x));return vec2(-d.y,d.x)*0.5;}}
vec2 cconj(vec2 z){{return vec2(z.x,-z.y);}}
vec2 cre(vec2 z){{return vec2(z.x,0.0);}}
vec2 cim(vec2 z){{return vec2(z.y,0.0);}}
vec2 cabs(vec2 z){{return vec2(length(z),0.0);}}
vec2 carg(vec2 z){{return vec2(atan(z.y,z.x),0.0);}}
const float LC[9]=float[9]({lc});
vec2 cgamma(vec2 z){{bool rf=z.x<0.5;vec2 y=rf?vec2(1.0,0.0)-z:z;y.x-=1.0;vec2 x=vec2(LC[0],0.0);
for(int k=1;k<9;k++)x+=cdiv(vec2(LC[k],0.0),y+vec2(float(k),0.0));
vec2 t=y+vec2(7.5,0.0);vec2 g=2.5066282746310002*cmul(cmul(cpow(t,y+vec2(0.5,0.0)),cexp(-t)),x);
return rf?cdiv(vec2(PI,0.0),cmul(csin(PI*z),g)):g;}}
"#,
        lc = lanczos_list()
    )
});

/// Real helper library: `rpowi` (integer powers) and `rgamma`. Its names do
/// not clash with [`GLSL_LIB`], so both may be included.
pub static GLSL_REAL_LIB: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
    format!(
        r#"
const float R_PI=3.14159265358979;
float rpowi(float x,int n){{float r=1.0;float b=x;int m=n<0?-n:n;for(int k=0;k<7;k++){{if(m==0)break;if((m&1)==1)r*=b;b*=b;m=m>>1;}}return n<0?1.0/r:r;}}
const float R_LC[9]=float[9]({lc});
float rgamma(float x){{bool rf=x<0.5;float y=(rf?1.0-x:x)-1.0;float s=R_LC[0];
for(int k=1;k<9;k++)s+=R_LC[k]/(y+float(k));
float t=y+7.5;float g=2.5066282746310002*pow(t,y+0.5)*exp(-t)*s;
return rf?R_PI/(sin(R_PI*x)*g):g;}}
"#,
        lc = lanczos_list()
    )
});

fn err(n: &Node, msg: impl Into<String>) -> CodegenError {
    CodegenError::Unsupported {
        message: msg.into(),
        span: n.span.clone(),
    }
}

/// GLSL expression for `node`.
pub fn to_glsl(node: &Node, opts: &GlslOptions) -> Result<String, CodegenError> {
    let mut out = String::new();
    match &opts.mode {
        GlslMode::Complex { var } => complex(node, var, opts, &mut out)?,
        GlslMode::Real { vars } => real(node, vars, opts, &mut out)?,
    }
    Ok(out)
}

/// WGSL output: not implemented yet.
pub fn to_wgsl(_node: &Node, _opts: &GlslOptions) -> Result<String, CodegenError> {
    Err(CodegenError::NotImplemented("WGSL".into()))
}

fn param_index(n: &Node, name: &str, opts: &GlslOptions) -> Result<usize, CodegenError> {
    opts.params
        .iter()
        .position(|p| p == name)
        .ok_or_else(|| err(n, format!("Unknown name “{name}”")))
}

fn complex(n: &Node, var: &str, opts: &GlslOptions, o: &mut String) -> Result<(), CodegenError> {
    let g = |x: &Node, o: &mut String| complex(x, var, opts, o);
    match &n.expr {
        Expr::Int(k) => {
            let _ = write!(o, "vec2({},0.0)", glsl_float(*k as f64));
        }
        Expr::Real(x) => {
            let _ = write!(o, "vec2({},0.0)", glsl_float(*x));
        }
        Expr::Ident(s) if s == var => o.push('z'),
        Expr::Ident(s) => match s.as_str() {
            "i" => o.push_str("vec2(0.0,1.0)"),
            "pi" => o.push_str("vec2(3.14159265358979,0.0)"),
            "e" => o.push_str("vec2(2.71828182845905,0.0)"),
            _ => {
                let k = param_index(n, s, opts)?;
                let _ = write!(o, "vec2({}[{k}],0.0)", opts.uniform);
            }
        },
        Expr::Unary {
            op: UnaryOp::Neg,
            arg,
        } => {
            o.push_str("(-(");
            g(arg, o)?;
            o.push_str("))");
        }
        Expr::Abs(a) => {
            o.push_str("cabs(");
            g(a, o)?;
            o.push(')');
        }
        Expr::Binary {
            op: BinaryOp::Pow,
            lhs,
            rhs,
        } => {
            if let Some(k) = small_int(rhs) {
                o.push_str("cpowi(");
                g(lhs, o)?;
                let _ = write!(o, ",{k})");
            } else if lhs.as_ident() == Some("e") && var != "e" {
                o.push_str("cexp(");
                g(rhs, o)?;
                o.push(')');
            } else {
                o.push_str("cpow(");
                g(lhs, o)?;
                o.push(',');
                g(rhs, o)?;
                o.push(')');
            }
        }
        Expr::Binary { op, lhs, rhs } => {
            let (pre, mid, post) = match op {
                BinaryOp::Add => ("(", "+", ")"),
                BinaryOp::Sub => ("(", "-", ")"),
                BinaryOp::Mul | BinaryOp::Cross => ("cmul(", ",", ")"),
                BinaryOp::Div => ("cdiv(", ",", ")"),
                _ => {
                    return Err(err(
                        n,
                        format!("Can’t compare complex numbers with {}", op.symbol()),
                    ));
                }
            };
            o.push_str(pre);
            g(lhs, o)?;
            o.push_str(mid);
            g(rhs, o)?;
            o.push_str(post);
        }
        Expr::Call { func, args, kwargs }
            if kwargs.is_empty() && args.len() == 1 && builtins::CFUN.contains(&func.as_str()) =>
        {
            let name = if func == "ln" { "log" } else { func };
            let _ = write!(o, "c{name}(");
            g(&args[0], o)?;
            o.push(')');
        }
        Expr::Call { func, .. } => {
            return Err(err(
                n,
                format!("{func} isn’t available in complex shader code"),
            ));
        }
        _ => return Err(err(n, "This can’t be drawn as a complex function")),
    }
    Ok(())
}

fn real(
    n: &Node,
    vars: &[(String, String)],
    opts: &GlslOptions,
    o: &mut String,
) -> Result<(), CodegenError> {
    let g = |x: &Node, o: &mut String| real(x, vars, opts, o);
    match &n.expr {
        Expr::Int(k) => o.push_str(&glsl_float(*k as f64)),
        Expr::Real(x) => o.push_str(&glsl_float(*x)),
        Expr::Ident(s) => {
            if let Some((_, gl)) = vars.iter().find(|v| &v.0 == s) {
                o.push_str(gl);
            } else {
                match s.as_str() {
                    "pi" => o.push_str("3.14159265358979"),
                    "e" => o.push_str("2.71828182845905"),
                    _ => {
                        let k = param_index(n, s, opts)?;
                        let _ = write!(o, "{}[{k}]", opts.uniform);
                    }
                }
            }
        }
        Expr::Unary {
            op: UnaryOp::Neg,
            arg,
        } => {
            o.push_str("(-(");
            g(arg, o)?;
            o.push_str("))");
        }
        Expr::Abs(a) => {
            o.push_str("abs(");
            g(a, o)?;
            o.push(')');
        }
        Expr::Binary {
            op: BinaryOp::Pow,
            lhs,
            rhs,
        } => {
            let e_is_var = vars.iter().any(|v| v.0 == "e");
            if let Some(k) = small_int(rhs) {
                o.push_str("rpowi(");
                g(lhs, o)?;
                let _ = write!(o, ",{k})");
            } else if lhs.as_ident() == Some("e") && !e_is_var {
                o.push_str("exp(");
                g(rhs, o)?;
                o.push(')');
            } else {
                o.push_str("pow(");
                g(lhs, o)?;
                o.push(',');
                g(rhs, o)?;
                o.push(')');
            }
        }
        Expr::Binary { op, lhs, rhs } => {
            let mid = match op {
                BinaryOp::Add => "+",
                BinaryOp::Sub => "-",
                BinaryOp::Mul | BinaryOp::Cross => "*",
                BinaryOp::Div => "/",
                _ => return Err(err(n, "Comparisons can’t be drawn")),
            };
            o.push('(');
            g(lhs, o)?;
            o.push_str(mid);
            g(rhs, o)?;
            o.push(')');
        }
        Expr::Call { func, args, kwargs } if kwargs.is_empty() => {
            let (pre, post) = match (func.as_str(), args.len()) {
                (
                    "exp" | "log" | "sqrt" | "sin" | "cos" | "tan" | "sinh" | "cosh" | "tanh"
                    | "asin" | "acos" | "atan" | "abs" | "sign" | "floor" | "ceil",
                    1,
                ) => (format!("{func}("), ")"),
                ("ln", 1) => ("log(".into(), ")"),
                ("sec", 1) => ("(1.0/cos(".into(), "))"),
                ("csc", 1) => ("(1.0/sin(".into(), "))"),
                ("cot", 1) => ("(1.0/tan(".into(), "))"),
                ("gamma", 1) => ("rgamma(".into(), ")"),
                ("min" | "max" | "mod", 2) => (format!("{func}("), ")"),
                ("atan2", 2) => ("atan(".into(), ")"),
                _ => {
                    return Err(err(
                        n,
                        format!("{func} isn’t available in real shader code"),
                    ));
                }
            };
            o.push_str(&pre);
            for (k, a) in args.iter().enumerate() {
                if k > 0 {
                    o.push(',');
                }
                g(a, o)?;
            }
            o.push_str(post);
        }
        _ => return Err(err(n, "This can’t be drawn as a real function")),
    }
    Ok(())
}
