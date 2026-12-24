//! Floating point. WebAssembly can neither report exceptions nor change the
//! rounding mode, so both are worked out from the error of each result.

pub const NX: u32 = 1;
pub const UF: u32 = 2;
pub const OF: u32 = 4;
pub const DZ: u32 = 8;
pub const NV: u32 = 16;

const RNE: u32 = 0;
const RTZ: u32 = 1;
const RDN: u32 = 2;
const RUP: u32 = 3;
const RMM: u32 = 4;

macro_rules! float {
    ($name:ident, $f:ty, $u:ty, $quiet:expr, $canonical:expr) => {
        pub mod $name {
            use super::*;

            pub fn snan(a: $f) -> bool {
                a.is_nan() && a.to_bits() & $quiet == 0
            }
            fn nan() -> $f {
                <$f>::from_bits($canonical)
            }
            /// Moves the nearest result `r` to the one the rounding mode asks
            /// for. The exact result is r + err / scale.
            fn fix(r: $f, err: $f, scale: $f, rm: u32, fl: &mut u32) -> $f {
                if err == 0.0 || err.is_nan() {
                    return r;
                }
                *fl |= NX;
                if r.abs() < <$f>::MIN_POSITIVE {
                    *fl |= UF;
                }
                let above = (err > 0.0) == (scale > 0.0);
                match rm {
                    RTZ if r > 0.0 && !above => r.next_down(),
                    RTZ if r < 0.0 && above => r.next_up(),
                    RDN if !above => r.next_down(),
                    RUP if above => r.next_up(),
                    // An exact tie must go away from zero.
                    RMM if above == r.is_sign_positive() => {
                        let next = if above { r.next_up() } else { r.next_down() };
                        if (next - r) * scale == err * 2.0 { next } else { r }
                    }
                    _ => r,
                }
            }
            fn overflow(r: $f, rm: u32, fl: &mut u32) -> $f {
                *fl |= OF | NX;
                match rm {
                    RTZ if r > 0.0 => <$f>::MAX,
                    RTZ => <$f>::MIN,
                    RDN if r > 0.0 => <$f>::MAX,
                    RUP if r < 0.0 => <$f>::MIN,
                    _ => r,
                }
            }
            /// The error only matters if it can change the result or the flags.
            fn needed(rm: u32, fl: u32) -> bool {
                rm != RNE || fl & NX == 0
            }
            fn two_sum_err(a: $f, b: $f, r: $f) -> $f {
                let bb = r - a;
                (a - (r - bb)) + (b - bb)
            }

            pub fn add(a: $f, b: $f, rm: u32, fl: &mut u32) -> $f {
                let r = a + b;
                if r.is_nan() {
                    if snan(a) || snan(b) || !(a.is_nan() || b.is_nan()) {
                        *fl |= NV;
                    }
                    return nan();
                }
                if r.is_infinite() {
                    return if a.is_finite() && b.is_finite() { overflow(r, rm, fl) } else { r };
                }
                if !needed(rm, *fl) {
                    return r;
                }
                if r == 0.0 && rm == RDN && a.is_sign_negative() != b.is_sign_negative() {
                    return -0.0;
                }
                fix(r, two_sum_err(a, b, r), 1.0, rm, fl)
            }
            pub fn mul(a: $f, b: $f, rm: u32, fl: &mut u32) -> $f {
                let r = a * b;
                if r.is_nan() {
                    if snan(a) || snan(b) || !(a.is_nan() || b.is_nan()) {
                        *fl |= NV;
                    }
                    return nan();
                }
                if r.is_infinite() {
                    return if a.is_finite() && b.is_finite() { overflow(r, rm, fl) } else { r };
                }
                if !needed(rm, *fl) {
                    return r;
                }
                let mut err = a.mul_add(b, -r);
                if r == 0.0 && a != 0.0 && b != 0.0 {
                    err = if a.is_sign_negative() == b.is_sign_negative() { 1.0 } else { -1.0 };
                }
                fix(r, err, 1.0, rm, fl)
            }
            pub fn div(a: $f, b: $f, rm: u32, fl: &mut u32) -> $f {
                let r = a / b;
                if r.is_nan() {
                    if snan(a) || snan(b) || !(a.is_nan() || b.is_nan()) {
                        *fl |= NV;
                    }
                    return nan();
                }
                if r.is_infinite() {
                    if a.is_infinite() {
                        return r;
                    }
                    if b == 0.0 {
                        *fl |= DZ;
                        return r;
                    }
                    return overflow(r, rm, fl);
                }
                if b.is_infinite() || !needed(rm, *fl) {
                    return r;
                }
                fix(r, (-r).mul_add(b, a), b, rm, fl)
            }
            pub fn sqrt(a: $f, rm: u32, fl: &mut u32) -> $f {
                let r = a.sqrt();
                if r.is_nan() {
                    if snan(a) || !a.is_nan() {
                        *fl |= NV;
                    }
                    return nan();
                }
                if r.is_infinite() || !needed(rm, *fl) {
                    return r;
                }
                fix(r, (-r).mul_add(r, a), 1.0, rm, fl)
            }
            pub fn madd(a: $f, b: $f, c: $f, rm: u32, fl: &mut u32) -> $f {
                let r = a.mul_add(b, c);
                if (a.is_infinite() && b == 0.0) || (a == 0.0 && b.is_infinite()) {
                    *fl |= NV;
                    return nan();
                }
                if r.is_nan() {
                    if snan(a) || snan(b) || snan(c) || !(a.is_nan() || b.is_nan() || c.is_nan()) {
                        *fl |= NV;
                    }
                    return nan();
                }
                if r.is_infinite() {
                    let finite = a.is_finite() && b.is_finite() && c.is_finite();
                    return if finite { overflow(r, rm, fl) } else { r };
                }
                if !needed(rm, *fl) {
                    return r;
                }
                let p = a * b;
                let e = a.mul_add(b, -p);
                let s = p + c;
                let t = two_sum_err(p, c, s);
                fix(r, (s - r) + t + e, 1.0, rm, fl)
            }
            pub fn min(a: $f, b: $f, fl: &mut u32) -> $f {
                if snan(a) || snan(b) {
                    *fl |= NV;
                }
                if a.is_nan() {
                    return if b.is_nan() { nan() } else { b };
                }
                if b.is_nan() || a < b || (a == b && a.is_sign_negative()) { a } else { b }
            }
            pub fn max(a: $f, b: $f, fl: &mut u32) -> $f {
                if snan(a) || snan(b) {
                    *fl |= NV;
                }
                if a.is_nan() {
                    return if b.is_nan() { nan() } else { b };
                }
                if b.is_nan() || a > b || (a == b && b.is_sign_negative()) { a } else { b }
            }
            /// `kind`: 0 is <=, 1 is <, 2 is ==.
            pub fn compare(a: $f, b: $f, kind: u32, fl: &mut u32) -> bool {
                if a.is_nan() || b.is_nan() {
                    if kind != 2 || snan(a) || snan(b) {
                        *fl |= NV;
                    }
                    return false;
                }
                match kind {
                    0 => a <= b,
                    1 => a < b,
                    _ => a == b,
                }
            }
            pub fn class(a: $f) -> u64 {
                let neg = a.is_sign_negative();
                if a.is_nan() {
                    return if snan(a) { 1 << 8 } else { 1 << 9 };
                }
                let (n, p) = if a.is_infinite() {
                    (0, 7)
                } else if a == 0.0 {
                    (3, 4)
                } else if a.is_subnormal() {
                    (2, 5)
                } else {
                    (1, 6)
                };
                1 << if neg { n } else { p }
            }
            /// Converts to an integer. `kind`: 0 i32, 1 u32, 2 i64, 3 u64.
            pub fn to_int(a: $f, kind: u32, rm: u32, fl: &mut u32) -> u64 {
                let (lo, hi): (i128, i128) = match kind {
                    0 => (i32::MIN as i128, i32::MAX as i128),
                    1 => (0, u32::MAX as i128),
                    2 => (i64::MIN as i128, i64::MAX as i128),
                    _ => (0, u64::MAX as i128),
                };
                let r = match rm {
                    RNE => a.round_ties_even(),
                    RTZ => a.trunc(),
                    RDN => a.floor(),
                    RUP => a.ceil(),
                    _ => a.round(),
                };
                let v = if a.is_nan() { i128::MAX } else { r as i128 };
                let v = if v < lo || v > hi {
                    *fl |= NV;
                    if v < lo { lo } else { hi }
                } else {
                    if r != a {
                        *fl |= NX;
                    }
                    v
                };
                if kind < 2 { v as i32 as u64 } else { v as u64 }
            }
            pub fn from_int(v: i128, rm: u32, fl: &mut u32) -> $f {
                let r = v as $f;
                fix(r, (v - r as i128) as $f, 1.0, rm, fl)
            }
        }
    };
}

float!(s, f32, u32, 0x0040_0000, 0x7fc0_0000);
float!(d, f64, u64, 0x0008_0000_0000_0000, 0x7ff8_0000_0000_0000);

pub fn narrow(a: f64, rm: u32, fl: &mut u32) -> f32 {
    if a.is_nan() {
        if d::snan(a) {
            *fl |= NV;
        }
        return f32::from_bits(0x7fc0_0000);
    }
    let r = a as f32;
    if a.is_infinite() {
        return r;
    }
    if r.is_infinite() {
        *fl |= OF | NX;
        return match rm {
            RTZ => if r > 0.0 { f32::MAX } else { f32::MIN },
            RDN if r > 0.0 => f32::MAX,
            RUP if r < 0.0 => f32::MIN,
            _ => r,
        };
    }
    let err = a - r as f64;
    if err == 0.0 {
        return r;
    }
    *fl |= NX;
    if r.abs() < f32::MIN_POSITIVE {
        *fl |= UF;
    }
    match rm {
        RTZ if a > 0.0 && err < 0.0 => r.next_down(),
        RTZ if a < 0.0 && err > 0.0 => r.next_up(),
        RDN if err < 0.0 => r.next_down(),
        RUP if err > 0.0 => r.next_up(),
        RMM if (err > 0.0) == (a > 0.0) => {
            let next = if err > 0.0 { r.next_up() } else { r.next_down() };
            if next as f64 - r as f64 == err * 2.0 { next } else { r }
        }
        _ => r,
    }
}

pub fn widen(a: f32, fl: &mut u32) -> f64 {
    if a.is_nan() {
        if s::snan(a) {
            *fl |= NV;
        }
        return f64::from_bits(0x7ff8_0000_0000_0000);
    }
    a as f64
}
