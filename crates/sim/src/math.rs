//! Curves for the rules. The standard library's `powf` and `exp` may round differently on each
//! platform; these use only operations that IEEE 754 defines to the last bit.

use std::f64::consts::{LN_2, SQRT_2};

/// For positive, normal numbers.
pub fn ln(x: f64) -> f64 {
    let bits = x.to_bits();
    let mut exponent = (bits >> 52) as i32 - 1023;
    let mut m = f64::from_bits(bits & ((1 << 52) - 1) | 1023 << 52);
    if m > SQRT_2 {
        m /= 2.0;
        exponent += 1;
    }
    let s = (m - 1.0) / (m + 1.0);
    let series = (0..10).rev().fold(0.0, |sum, i| sum * s * s + 1.0 / (2 * i + 1) as f64);
    exponent as f64 * LN_2 + 2.0 * s * series
}

pub fn exp(x: f64) -> f64 {
    let x = x.clamp(-700.0, 700.0);
    let k = (x / LN_2).round();
    let r = x - k * LN_2;
    let series = (1..=14).rev().fold(1.0, |sum, i| 1.0 + sum * r / i as f64);
    series * f64::from_bits(((1023 + k as i64) as u64) << 52)
}

pub fn pow(x: f64, y: f64) -> f64 {
    if x <= 0.0 { 0.0 } else { exp(y * ln(x)) }
}

/// Rises smoothly from 0 to 1 around 0.
pub fn sigmoid(x: f64) -> f64 {
    1.0 / (1.0 + exp(-x))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[expect(clippy::disallowed_methods, reason = "compares with the standard library's")]
    #[test]
    fn close_to_the_standard_library() {
        for i in 1..2000 {
            let x = i as f64 * i as f64 * 0.37;
            assert!((ln(x) - x.ln()).abs() < 1e-10, "ln {x}");
            assert!((pow(x, 0.73) / x.powf(0.73) - 1.0).abs() < 1e-10, "{x}^0.73");
            let y = (i - 1000) as f64 * 0.05;
            assert!((exp(y) / y.exp() - 1.0).abs() < 1e-10, "exp {y}");
        }
        assert_eq!(pow(0.0, 0.6), 0.0);
    }
}
