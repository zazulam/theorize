//! Numeric implementations of the built-in functions, in `f64` and
//! [`Complex64`].
//!
//! Complex functions use principal branches (branch cut of `log`, `sqrt` and
//! `z^w` along the negative real axis; `asin acos atan` as in C99). `gamma`
//! uses the Lanczos approximation (g = 7, 9 terms) with the reflection
//! formula for `Re z < 1/2`, as v1 does.

use std::f64::consts::PI;

use num_complex::Complex64;

/// Lanczos coefficients (g = 7, n = 9), as in v1.
pub const LANCZOS: [f64; 9] = [
    0.999_999_999_999_809_9,
    676.520_368_121_885_1,
    -1_259.139_216_722_402_8,
    771.323_428_777_653_1,
    -176.615_029_162_140_6,
    12.507_343_278_686_905,
    -0.138_571_095_265_720_12,
    9.984_369_578_019_572e-6,
    1.505_632_735_149_311_6e-7,
];

const SQRT_2PI: f64 = 2.506_628_274_631_000_2;

/// Real gamma function.
pub fn gamma(x: f64) -> f64 {
    if x < 0.5 {
        return PI / ((PI * x).sin() * gamma(1.0 - x));
    }
    let y = x - 1.0;
    let mut s = LANCZOS[0];
    for (k, c) in LANCZOS.iter().enumerate().skip(1) {
        s += c / (y + k as f64);
    }
    let t = y + 7.5;
    SQRT_2PI * t.powf(y + 0.5) * (-t).exp() * s
}

/// Complex gamma function.
pub fn cgamma(z: Complex64) -> Complex64 {
    if z.re < 0.5 {
        let s = (z * PI).sin();
        return Complex64::new(PI, 0.0) / (s * cgamma(Complex64::new(1.0 - z.re, -z.im)));
    }
    let y = z - 1.0;
    let mut s = Complex64::new(LANCZOS[0], 0.0);
    for (k, c) in LANCZOS.iter().enumerate().skip(1) {
        s += Complex64::new(*c, 0.0) / (y + k as f64);
    }
    let t = y + 7.5;
    cpow(t, y + 0.5) * (-t).exp() * s * SQRT_2PI
}

/// `sign` as in JavaScript: −1, 0 or 1 (NaN stays NaN; `-0` stays `-0`).
pub fn sign(x: f64) -> f64 {
    if x > 0.0 {
        1.0
    } else if x < 0.0 {
        -1.0
    } else {
        x
    }
}

/// Floored modulo: `a - b·floor(a/b)` (the sign follows `b`, as in GLSL).
pub fn modulo(a: f64, b: f64) -> f64 {
    a - b * (a / b).floor()
}

/// `min`/`max` as in JavaScript: NaN if either argument is NaN.
pub fn min(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.min(b)
    }
}

/// See [`min`].
pub fn max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.max(b)
    }
}

/// One-argument real function by name.
pub fn real1(name: &str) -> Option<fn(f64) -> f64> {
    let f: fn(f64) -> f64 = match name {
        "exp" => f64::exp,
        "log" | "ln" => f64::ln,
        "sqrt" => f64::sqrt,
        "sin" => f64::sin,
        "cos" => f64::cos,
        "tan" => f64::tan,
        "sec" => |x: f64| 1.0 / x.cos(),
        "csc" => |x: f64| 1.0 / x.sin(),
        "cot" => |x: f64| 1.0 / x.tan(),
        "sinh" => f64::sinh,
        "cosh" => f64::cosh,
        "tanh" => f64::tanh,
        "asin" => f64::asin,
        "acos" => f64::acos,
        "atan" => f64::atan,
        "abs" => f64::abs,
        "sign" => sign,
        "floor" => f64::floor,
        "ceil" => f64::ceil,
        "gamma" => gamma,
        _ => return None,
    };
    Some(f)
}

/// Two-argument real function by name.
pub fn real2(name: &str) -> Option<fn(f64, f64) -> f64> {
    let f: fn(f64, f64) -> f64 = match name {
        "min" => min,
        "max" => max,
        "atan2" => f64::atan2,
        "mod" => modulo,
        _ => return None,
    };
    Some(f)
}

/// Principal power `a^b`; `0^b = 0` as in v1.
pub fn cpow(a: Complex64, b: Complex64) -> Complex64 {
    if a.re == 0.0 && a.im == 0.0 {
        return Complex64::new(0.0, 0.0);
    }
    (b * a.ln()).exp()
}

/// Integer power by repeated squaring.
pub fn cpowi(z: Complex64, n: i64) -> Complex64 {
    let mut r = Complex64::new(1.0, 0.0);
    let mut b = z;
    let mut m = n.unsigned_abs();
    while m > 0 {
        if m & 1 == 1 {
            r *= b;
        }
        b *= b;
        m >>= 1;
    }
    if n < 0 {
        Complex64::new(1.0, 0.0) / r
    } else {
        r
    }
}

/// One-argument complex function by name.
pub fn complex1(name: &str) -> Option<fn(Complex64) -> Complex64> {
    let f: fn(Complex64) -> Complex64 = match name {
        "exp" => |z: Complex64| z.exp(),
        "log" | "ln" => |z: Complex64| z.ln(),
        "sqrt" => |z: Complex64| z.sqrt(),
        "sin" => |z: Complex64| z.sin(),
        "cos" => |z: Complex64| z.cos(),
        "tan" => |z: Complex64| z.tan(),
        "sec" => |z: Complex64| z.cos().inv(),
        "csc" => |z: Complex64| z.sin().inv(),
        "cot" => |z: Complex64| z.tan().inv(),
        "sinh" => |z: Complex64| z.sinh(),
        "cosh" => |z: Complex64| z.cosh(),
        "tanh" => |z: Complex64| z.tanh(),
        "asin" => |z: Complex64| z.asin(),
        "acos" => |z: Complex64| z.acos(),
        "atan" => |z: Complex64| z.atan(),
        "conj" => |z: Complex64| z.conj(),
        "re" => |z: Complex64| Complex64::new(z.re, 0.0),
        "im" => |z: Complex64| Complex64::new(z.im, 0.0),
        "abs" => |z: Complex64| Complex64::new(z.norm(), 0.0),
        "arg" => |z: Complex64| Complex64::new(z.arg(), 0.0),
        "gamma" => cgamma,
        _ => return None,
    };
    Some(f)
}
