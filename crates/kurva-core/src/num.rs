//! Number helpers that reproduce JavaScript semantics where the DAC bytes depend on them.

/// `Math.round`: halves round up (towards +∞), unlike `f64::round`.
pub fn js_round(x: f64) -> f64 {
    (x + 0.5).floor()
}

/// `x | 0` after `Math.trunc`: wraps into the i32 range.
pub fn to_i32(x: f64) -> i32 {
    if !x.is_finite() {
        return 0;
    }
    (x.trunc() as i64) as i32
}

/// `Number.prototype.toFixed` for the small values the UI and APO export use.
pub fn to_fixed(x: f64, digits: usize) -> String {
    let p = 10f64.powi(digits as i32);
    let r = js_round(x * p) / p;
    let r = if r == 0.0 { 0.0 } else { r }; // no "-0.0"
    format!("{r:.digits$}")
}

/// `parseFloat`: the longest numeric prefix (after leading whitespace), or NaN.
pub fn parse_float(s: &str) -> f64 {
    let s = s.trim_start();
    let b = s.as_bytes();
    let mut i = 0;
    if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
        i += 1;
    }
    let start_digits = i;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    if i < b.len() && b[i] == b'.' {
        i += 1;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
    }
    if i == start_digits || (i == start_digits + 1 && b[start_digits] == b'.') {
        return f64::NAN;
    }
    let mut end = i;
    if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
        let mut j = i + 1;
        if j < b.len() && (b[j] == b'+' || b[j] == b'-') {
            j += 1;
        }
        let d = j;
        while j < b.len() && b[j].is_ascii_digit() {
            j += 1;
        }
        if j > d {
            end = j;
        }
    }
    s[..end].parse().unwrap_or(f64::NAN)
}

pub fn clamp(v: f64, a: f64, b: f64) -> f64 {
    v.max(a).min(b)
}

/// Round to one decimal (`Math.round(v * 10) / 10`).
pub fn r1(v: f64) -> f64 {
    js_round(v * 10.0) / 10.0
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn js_like() {
        assert_eq!(js_round(-2.5), -2.0);
        assert_eq!(js_round(2.5), 3.0);
        assert_eq!(to_i32(2147483648.0), -2147483648);
        assert_eq!(to_fixed(-0.04, 1), "0.0");
        assert_eq!(to_fixed(1.25, 1), "1.3");
        assert_eq!(parse_float(" 1.5e3Hz"), 1500.0);
        assert_eq!(parse_float("-6.3dB"), -6.3);
        assert_eq!(parse_float("1.2.3"), 1.2);
        assert!(parse_float("abc").is_nan());
        assert_eq!(parse_float(".5"), 0.5);
    }
}
