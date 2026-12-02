//! Number formatting for facts: significant figures, Unicode minus, `≈` for approximations.

use num_complex::Complex64 as C;

/// `x` to `sig` significant figures, trailing zeros trimmed, `−` for negatives, tiny values
/// (relative to `1e-12`) shown as 0.
pub fn num(x: f64, sig: usize) -> String {
    if x.is_nan() {
        return "NaN".into();
    }
    if x.is_infinite() {
        return if x > 0.0 {
            "∞".into()
        } else {
            "−∞".into()
        };
    }
    if x.abs() < 1e-12 {
        return "0".into();
    }
    let mag = x.abs().log10().floor() as i32;
    let s = if !(-4..=5).contains(&mag) {
        let m = x / 10f64.powi(mag);
        let mut ms = format!("{:.*}", sig.saturating_sub(1), m);
        if ms.contains('.') {
            ms = ms.trim_end_matches('0').trim_end_matches('.').to_owned();
        }
        format!("{ms}e{mag}")
    } else {
        let dec = (sig as i32 - 1 - mag).max(0) as usize;
        let mut s = format!("{x:.dec$}");
        if s.contains('.') {
            s = s.trim_end_matches('0').trim_end_matches('.').to_owned();
        }
        s
    };
    let s = if s == "-0" { "0".to_owned() } else { s };
    s.replace('-', "−")
}

/// Default 4 significant figures.
pub fn n4(x: f64) -> String {
    num(x, 4)
}

/// A point `(x, y)`.
pub fn pt(p: [f64; 2]) -> String {
    format!("({}, {})", n4(clean(p[0])), n4(clean(p[1])))
}

/// Round values within `1e-9` of an integer or zero, to hide solver noise.
pub fn clean(x: f64) -> f64 {
    let r = x.round();
    if (x - r).abs() < 1e-9 { r + 0.0 } else { x }
}

/// A complex number `a + bi`.
pub fn complex(z: C) -> String {
    let (re, im) = (clean(z.re), clean(z.im));
    if im.abs() < 1e-12 * re.abs().max(1.0) {
        return n4(re);
    }
    let ims = if (im.abs() - 1.0).abs() < 1e-12 {
        String::new()
    } else {
        n4(im.abs())
    };
    if re.abs() < 1e-12 * im.abs().max(1.0) {
        return format!("{}{}i", if im < 0.0 { "−" } else { "" }, ims);
    }
    format!("{} {} {}i", n4(re), if im < 0.0 { "−" } else { "+" }, ims)
}

/// An eigenvalue pair: `a ± bi` for a conjugate pair, `a, b` otherwise.
pub fn eig_pair(ev: [C; 2]) -> String {
    if ev[0].im.abs() > 1e-12 && (ev[0].im + ev[1].im).abs() < 1e-9 * ev[0].im.abs() {
        let re = clean(ev[0].re);
        let im = clean(ev[0].im.abs());
        let ims = if (im - 1.0).abs() < 1e-12 {
            "1".to_owned()
        } else {
            n4(im)
        };
        if re.abs() < 1e-12 {
            format!("±{ims}i")
        } else {
            format!("{} ± {ims}i", n4(re))
        }
    } else {
        format!("{}, {}", complex(ev[0]), complex(ev[1]))
    }
}

/// `[a, b] × [c, d]`, or `[a, b]²` for a square.
pub fn region(r: [f64; 4]) -> String {
    let (x0, y0, x1, y1) = (r[0], r[1], r[2], r[3]);
    if (x0 - y0).abs() < 1e-12 && (x1 - y1).abs() < 1e-12 {
        format!("[{}, {}]²", n4(x0), n4(x1))
    } else {
        format!("[{}, {}] × [{}, {}]", n4(x0), n4(x1), n4(y0), n4(y1))
    }
}

/// `1 fixed point`, `2 fixed points`.
pub fn plural(n: usize, word: &str) -> String {
    if n == 1 {
        format!("1 {word}")
    } else if word.ends_with('x') {
        format!("{n} {word}es")
    } else {
        format!("{n} {word}s")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats() {
        assert_eq!(num(0.30000000001, 4), "0.3");
        assert_eq!(num(-2.0, 4), "−2");
        assert_eq!(num(0.5477225575, 4), "0.5477");
        assert_eq!(num(std::f64::consts::TAU, 4), "6.283");
        assert_eq!(num(1234567.0, 4), "1.235e6");
        assert_eq!(num(-0.0, 4), "0");
        assert_eq!(eig_pair([C::new(0.3, 1.0), C::new(0.3, -1.0)]), "0.3 ± 1i");
        assert_eq!(region([-3.0, -3.0, 3.0, 3.0]), "[−3, 3]²");
        assert_eq!(complex(C::new(0.0, -1.0)), "−i");
    }
}
