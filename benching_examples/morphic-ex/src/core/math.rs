//! Port of `core/math.mor`.

pub const MAX_I64: i64 = 2305843009213693951;

pub fn cmp_max(a: i64, b: i64) -> i64 {
    if a > b { a } else { b }
}

pub fn cmp_min(a: i64, b: i64) -> i64 {
    if a < b { a } else { b }
}

pub fn i64_bit_not(a: i64) -> i64 {
    a.wrapping_neg().wrapping_sub(1)
}

pub fn rem(a: i64, b: i64) -> i64 {
    a.wrapping_sub(b.wrapping_mul(a / b))
}

pub fn modulo(a: i64, b: i64) -> i64 {
    if a < 0 { rem(a, b) + b } else { rem(a, b) }
}

pub fn pow(a: i64, b: i64) -> i64 {
    let (mut accum, mut b) = (1i64, b);
    while b != 0 {
        accum = a.wrapping_mul(accum);
        b -= 1;
    }
    accum
}

pub fn u8_pow(a: u8, b: u8) -> u8 {
    let (mut accum, mut b) = (1u8, b);
    while b != 0 {
        accum = a.wrapping_mul(accum);
        b -= 1;
    }
    accum
}

pub fn f64_pow(base: f64, exp: i64) -> f64 {
    if exp == 0 {
        1.0
    } else if exp < 0 {
        1.0 / f64_pow(base, -exp)
    } else if (exp & 1) == 0 {
        f64_pow(base * base, exp >> 1)
    } else {
        base * f64_pow(base * base, exp >> 1)
    }
}
