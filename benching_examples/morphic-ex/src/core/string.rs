//! Port of `core/string.mor` (strings are `Array U8`, here `Vec<u8>`).

use crate::core::{array, iter, option};
use crate::fun;

pub fn bool_to_string(b: bool) -> Vec<u8> {
    if b { b"True".to_vec() } else { b"False".to_vec() }
}

fn nat_to_string(i: i64) -> Vec<u8> {
    let digit_to_string = |d: i64| -> &'static [u8] {
        match d {
            0 => b"0",
            1 => b"1",
            2 => b"2",
            3 => b"3",
            4 => b"4",
            5 => b"5",
            6 => b"6",
            7 => b"7",
            8 => b"8",
            9 => b"9",
            _ => b"",
        }
    };
    if i == 0 {
        Vec::new()
    } else {
        array::concat(nat_to_string(i / 10), digit_to_string(i - i / 10 * 10))
    }
}

pub fn i64_to_string(i: i64) -> Vec<u8> {
    if i == 0 {
        b"0".to_vec()
    } else if i < 0 {
        array::concat(b"-".to_vec(), &nat_to_string(0i64.wrapping_sub(i)))
    } else {
        nat_to_string(i)
    }
}

pub const DIGIT_ASCII_BASE: u8 = 48;

pub fn digit_to_nat(c: u8) -> Option<i64> {
    match c {
        48..=57 => Some((c - 48) as i64),
        _ => None,
    }
}

fn chars_to_nat(chars: iter::Iter<u8>) -> Option<i64> {
    match iter::next(&chars) {
        None => None,
        Some(_) => iter::foldl(
            chars,
            Some(0),
            fun(|(acc_opt, c): (Option<i64>, u8)| {
                option::and_then(
                    acc_opt,
                    fun(move |acc: i64| {
                        option::map(digit_to_nat(c), fun(move |digit| acc.wrapping_mul(10).wrapping_add(digit)))
                    }),
                )
            }),
        ),
    }
}

pub fn string_to_nat(s: &[u8]) -> Option<i64> {
    chars_to_nat(iter::items(s.to_vec()))
}

pub fn string_to_i64(s: &[u8]) -> Option<i64> {
    match iter::next(&iter::items(s.to_vec())) {
        Some((first, rest)) => {
            if first == b'-' {
                chars_to_nat(rest)
            } else {
                string_to_nat(s)
            }
        }
        None => None,
    }
}

pub fn equal(a: &[u8], b: &[u8]) -> bool {
    array::equal(a, b, fun(|(x, y): (u8, u8)| x == y))
}

pub fn concat(x: Vec<u8>, y: &[u8]) -> Vec<u8> {
    array::concat(x, y)
}

pub fn join(xs: &[Vec<u8>], sep: &[u8]) -> Vec<u8> {
    array::from_iter(iter::join(
        iter::map(iter::items(xs.to_vec()), fun(|s: Vec<u8>| iter::items(s))),
        iter::items(sep.to_vec()),
    ))
}
