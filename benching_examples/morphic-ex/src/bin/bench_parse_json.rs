//! Port of samples/bench_parse_json.mor (Morphic, da679c4).
//!
//! The input is read into one `Rc<Vec<u8>>` ([`parse::Input`]) that every
//! iteration's parse shares, as Morphic shares the immutable array.

use std::rc::Rc;

use morphic_ex::bench_common as bench;
use morphic_ex::core::math::f64_pow;
use morphic_ex::core::state::{self, State};
use morphic_ex::core::{array, io, iter, string};
use morphic_ex::parse::{self, Input, Parse};
use morphic_ex::{Fun, fun};

const ASCII_ZERO: u8 = 48;
const ASCII_NINE: u8 = 57;
const ASCII_SPACE: u8 = 32;
const ASCII_LINE_FEED: u8 = 10;
const ASCII_CARRIAGE_RETURN: u8 = 13;
const ASCII_TAB: u8 = 9;
const ASCII_PLUS: u8 = 43;
const ASCII_MINUS: u8 = 45;
const ASCII_DOT: u8 = 46;
const ASCII_E_LOWER: u8 = 101;
const ASCII_E_UPPER: u8 = 69;
const ASCII_BACKSLASH: u8 = 92;
const ASCII_QUOTE: u8 = 34;
const ASCII_SLASH: u8 = 47;
const ASCII_B: u8 = 98;
const ASCII_BACKSPACE: u8 = 8;
const ASCII_F_LOWER: u8 = 102;
const ASCII_FORM_FEED: u8 = 12;
const ASCII_N: u8 = 110;
const ASCII_U: u8 = 117;
const ASCII_A_LOWER: u8 = 97;
const ASCII_A_UPPER: u8 = 65;
const ASCII_F_UPPER: u8 = 70;
const ASCII_R: u8 = 114;
const ASCII_T: u8 = 116;
const ASCII_LEFT_SQUARE_BRACKET: u8 = 91;
const ASCII_RIGHT_SQUARE_BRACKET: u8 = 93;
const ASCII_LEFT_CURLY_BRACKET: u8 = 123;
const ASCII_RIGHT_CURLY_BRACKET: u8 = 125;
const ASCII_COMMA: u8 = 44;
const ASCII_COLON: u8 = 58;

fn digit() -> Parse<i64> {
    parse::map(parse::u8_range(ASCII_ZERO, ASCII_NINE), fun(|x: u8| (x - ASCII_ZERO) as i64))
}

fn hex_digit() -> Parse<i64> {
    parse::or(
        parse::map(parse::u8_range(ASCII_ZERO, ASCII_NINE), fun(|d: u8| (d - ASCII_ZERO) as i64)),
        parse::or(
            parse::map(parse::u8_range(ASCII_A_UPPER, ASCII_F_UPPER), fun(|d: u8| (d - ASCII_A_UPPER) as i64 + 10)),
            parse::map(parse::u8_range(ASCII_A_LOWER, ASCII_F_LOWER), fun(|d: u8| (d - ASCII_A_LOWER) as i64 + 10)),
        ),
    )
}

fn i64() -> Parse<i64> {
    parse::skip_pre(
        parse::not_followed_by(parse::u8_eq(ASCII_ZERO)),
        parse::many1_fold(digit(), 0, fun(|(accum, d): (i64, i64)| accum.wrapping_mul(10).wrapping_add(d))),
    )
}

fn fractional_part() -> Parse<f64> {
    parse::skip_pre(
        parse::u8_eq(ASCII_DOT),
        parse::map(
            parse::many1_fold(
                digit(),
                (0.0, 0.1),
                fun(|((accum, place), d): ((f64, f64), i64)| (accum + d as f64 * place, place / 10.0)),
            ),
            fun(|(accum, _): (f64, f64)| accum),
        ),
    )
}

fn opt_sign() -> Parse<i64> {
    parse::or(
        parse::skip_pre(parse::u8_eq(ASCII_MINUS), parse::pure(-1)),
        parse::or(parse::skip_pre(parse::u8_eq(ASCII_PLUS), parse::pure(1)), parse::pure(1)),
    )
}

fn exponent_part() -> Parse<f64> {
    parse::skip_pre(
        parse::or(parse::u8_eq(ASCII_E_LOWER), parse::u8_eq(ASCII_E_UPPER)),
        parse::and_then(
            opt_sign(),
            fun(|sign: i64| {
                parse::and_then(i64(), fun(move |exp: i64| parse::pure(f64_pow(10.0, sign.wrapping_mul(exp)))))
            }),
        ),
    )
}

fn opt_minus() -> Parse<f64> {
    parse::or(parse::skip_pre(parse::u8_eq(ASCII_MINUS), parse::pure(-1.0)), parse::pure(1.0))
}

fn number() -> Parse<f64> {
    parse::and_then(
        opt_minus(),
        fun(|sign: f64| {
            parse::and_then(
                i64(),
                fun(move |i64_part: i64| {
                    parse::and_then(
                        parse::or(fractional_part(), parse::pure(0.0)),
                        fun(move |frac_part: f64| {
                            parse::and_then(
                                parse::or(exponent_part(), parse::pure(1.0)),
                                fun(move |exp_part: f64| {
                                    parse::pure(sign * (i64_part as f64 + frac_part) * exp_part)
                                }),
                            )
                        }),
                    )
                }),
            )
        }),
    )
}

fn space() -> Parse<()> {
    parse::skip_post(
        parse::pure(()),
        parse::or(
            parse::u8_eq(ASCII_SPACE),
            parse::or(
                parse::u8_eq(ASCII_LINE_FEED),
                parse::or(parse::u8_eq(ASCII_CARRIAGE_RETURN), parse::u8_eq(ASCII_TAB)),
            ),
        ),
    )
}

fn spaces() -> Parse<()> {
    parse::skip_many0(space())
}

fn spaced<A: Clone + 'static>(p: Parse<A>) -> Parse<A> {
    parse::between(spaces(), spaces(), p)
}

fn parse_ascii_escape() -> Parse<u8> {
    parse::skip_pre(
        parse::u8_eq(ASCII_BACKSLASH),
        parse::or(
            parse::skip_pre(parse::u8_eq(ASCII_QUOTE), parse::pure(ASCII_QUOTE)),
            parse::or(
                parse::skip_pre(parse::u8_eq(ASCII_BACKSLASH), parse::pure(ASCII_BACKSLASH)),
                // why does JSON let you escape a forward slash?
                parse::or(
                    parse::skip_pre(parse::u8_eq(ASCII_SLASH), parse::pure(ASCII_SLASH)),
                    parse::or(
                        parse::skip_pre(parse::u8_eq(ASCII_B), parse::pure(ASCII_BACKSPACE)),
                        parse::or(
                            parse::skip_pre(parse::u8_eq(ASCII_F_LOWER), parse::pure(ASCII_FORM_FEED)),
                            parse::or(
                                parse::skip_pre(parse::u8_eq(ASCII_N), parse::pure(ASCII_LINE_FEED)),
                                parse::or(parse::skip_pre(parse::u8_eq(ASCII_R), parse::pure(ASCII_CARRIAGE_RETURN)), parse::skip_pre(parse::u8_eq(ASCII_T), parse::pure(ASCII_TAB))),
                            ),
                        ),
                    ),
                ),
            ),
        ),
    )
}

fn parse_16_bit_unicode_escape() -> Parse<i64> {
    parse::skip_pre(
        parse::u8_eq(ASCII_BACKSLASH),
        parse::skip_pre(
            parse::u8_eq(ASCII_U),
            parse::and_then(
                hex_digit(),
                fun(|d1: i64| {
                    parse::and_then(
                        hex_digit(),
                        fun(move |d2: i64| {
                            parse::and_then(
                                hex_digit(),
                                fun(move |d3: i64| {
                                    parse::and_then(
                                        hex_digit(),
                                        fun(move |d4: i64| {
                                            parse::pure(d1 * 16 * 16 * 16 + d2 * 16 * 16 + d3 * 16 + d4)
                                        }),
                                    )
                                }),
                            )
                        }),
                    )
                }),
            ),
        ),
    )
}

fn parse_unicode_escape() -> Parse<i64> {
    parse::and_then(
        parse_16_bit_unicode_escape(),
        fun(|code_unit: i64| {
            // Check if this is the first code unit of a surrogate pair
            if 55296 <= code_unit && code_unit < 56320 {
                parse::and_then(
                    parse_16_bit_unicode_escape(),
                    fun(move |code_unit2: i64| {
                        if 56320 <= code_unit2 && code_unit2 < 57344 {
                            parse::pure(65536 + (code_unit - 55296) * 1024 + (code_unit2 - 56320))
                        } else {
                            parse::fail()
                        }
                    }),
                )
            } else {
                parse::pure(code_unit)
            }
        }),
    )
}

fn encode_utf8(s: Vec<u8>, x: i64) -> Vec<u8> {
    use array::push;
    if x < 128 {
        push(s, x as u8)
    } else if x < 2048 {
        push(push(s, (192 | (x >> 6)) as u8), (128 | (x & 63)) as u8)
    } else if x < 65536 {
        push(push(push(s, (224 | (x >> 12)) as u8), (128 | ((x >> 6) & 63)) as u8), (128 | (x & 63)) as u8)
    } else if x < 2097152 {
        let s = push(push(s, (240 | (x >> 18)) as u8), (128 | ((x >> 12) & 63)) as u8);
        push(push(s, (128 | ((x >> 6) & 63)) as u8), (128 | (x & 63)) as u8)
    } else if x < 67108864 {
        let s = push(push(s, (248 | (x >> 24)) as u8), (128 | ((x >> 18) & 63)) as u8);
        let s = push(push(s, (128 | ((x >> 12) & 63)) as u8), (128 | ((x >> 6) & 63)) as u8);
        push(s, (128 | (x & 63)) as u8)
    } else {
        let s = push(push(s, (252 | (x >> 30)) as u8), (128 | ((x >> 24) & 63)) as u8);
        let s = push(push(s, (128 | ((x >> 18) & 63)) as u8), (128 | ((x >> 12) & 63)) as u8);
        push(push(s, (128 | ((x >> 6) & 63)) as u8), (128 | (x & 63)) as u8)
    }
}

type Append = Fun<Vec<u8>, Vec<u8>>;

fn string() -> Parse<Vec<u8>> {
    parse::lazy(fun(|()| {
        parse::between(
            parse::u8_eq(ASCII_QUOTE),
            parse::u8_eq(ASCII_QUOTE),
            parse::many0_fold(
                parse::or(
                    parse::map(
                        parse::guard(
                            parse::u8(),
                            fun(|x: u8| x >= 20 && !(x == ASCII_QUOTE || x == ASCII_BACKSLASH)),
                        ),
                        fun(|x: u8| -> Append { fun(move |s| array::push(s, x)) }),
                    ),
                    parse::or(
                        parse::map(parse_ascii_escape(), fun(|x: u8| -> Append { fun(move |s| array::push(s, x)) })),
                        parse::map(
                            parse_unicode_escape(),
                            fun(|x: i64| -> Append { fun(move |s| encode_utf8(s, x)) }),
                        ),
                    ),
                ),
                Vec::new(),
                fun(|(s, f): (Vec<u8>, Append)| f(s)),
            ),
        )
    }))
}

#[derive(Clone)]
enum Value {
    Null,
    Bool(bool),
    Number(#[allow(dead_code)] f64),
    String(Vec<u8>),
    Array(Vec<Value>),
    Object(Vec<(Vec<u8>, Value)>),
}

fn null() -> Parse<()> {
    parse::lazy(fun(|()| parse::skip_pre(parse::lit(b"null".to_vec()), parse::pure(()))))
}

fn bool() -> Parse<bool> {
    parse::lazy(fun(|()| {
        parse::or(
            parse::skip_pre(parse::lit(b"true".to_vec()), parse::pure(true)),
            parse::skip_pre(parse::lit(b"false".to_vec()), parse::pure(false)),
        )
    }))
}

fn value() -> Parse<Value> {
    parse::lazy(fun(|()| {
        parse::or(
            parse::map(number(), fun(Value::Number)),
            parse::or(
                parse::map(string(), fun(Value::String)),
                parse::or(
                    parse::map(array(), fun(Value::Array)),
                    parse::or(
                        parse::map(object(), fun(Value::Object)),
                        parse::or(
                            parse::map(null(), fun(|()| Value::Null)),
                            parse::map(bool(), fun(Value::Bool)),
                        ),
                    ),
                ),
            ),
        )
    }))
}

fn array() -> Parse<Vec<Value>> {
    parse::between(
        parse::u8_eq(ASCII_LEFT_SQUARE_BRACKET),
        parse::u8_eq(ASCII_RIGHT_SQUARE_BRACKET),
        spaced(parse::sep0(value(), spaced(parse::u8_eq(ASCII_COMMA)))),
    )
}

fn object() -> Parse<Vec<(Vec<u8>, Value)>> {
    parse::between(
        parse::u8_eq(ASCII_LEFT_CURLY_BRACKET),
        parse::u8_eq(ASCII_RIGHT_CURLY_BRACKET),
        spaced(parse::sep0(
            parse::and_then(
                string(),
                fun(|k: Vec<u8>| {
                    parse::and_then(
                        spaced(parse::u8_eq(ASCII_COLON)),
                        fun(move |_| {
                            let k = k.clone();
                            parse::and_then(value(), fun(move |v: Value| parse::pure((k.clone(), v))))
                        }),
                    )
                }),
            ),
            spaced(parse::u8_eq(ASCII_COMMA)),
        )),
    )
}

fn parse_json(s: Input) -> Option<Value> {
    parse::parse_all(s, &spaced(value()))
}

// Morphic's `>>` on `I64` is a logical shift.
fn hash_combine(a: i64, b: i64) -> i64 {
    a ^ (b.wrapping_add(2654435769).wrapping_add(a << 6).wrapping_add(((a as u64) >> 2) as i64))
}

fn update_hash(x: i64) -> State<i64, ()> {
    state::modify(fun(move |h| hash_combine(h, x)))
}

fn hash_string(s: Vec<u8>) -> State<i64, ()> {
    state::seq(
        update_hash(array::len(&s)),
        state::for_each(iter::items(s), fun(|x: u8| update_hash(x as i64))),
    )
}

fn hash_value(val: Value) -> State<i64, ()> {
    match val {
        Value::Null => update_hash(0),
        Value::Bool(b) => update_hash(if b { 1 } else { 2 }),
        Value::Number(_) => update_hash(3), // TODO: consider the numerical value when computing the hash
        Value::String(s) => state::seq(update_hash(4), hash_string(s)),
        Value::Array(a) => state::seq(
            update_hash(5),
            state::seq(update_hash(array::len(&a)), state::for_each(iter::items(a), fun(hash_value))),
        ),
        Value::Object(o) => state::seq(
            update_hash(6),
            state::seq(
                update_hash(array::len(&o)),
                state::for_each(
                    iter::items(o),
                    fun(|(k, v): (Vec<u8>, Value)| state::seq(hash_string(k), hash_value(v))),
                ),
            ),
        ),
    }
}

fn read_input_rec(content: Vec<u8>) -> Vec<u8> {
    let mut content = content;
    loop {
        let line = io::input();
        if array::len(&line) == 0 {
            return content;
        }
        content = array::push(array::concat(content, &line), ASCII_LINE_FEED);
    }
}

fn read_input() -> Vec<u8> {
    read_input_rec(Vec::new())
}

fn main() {
    match string::string_to_nat(&io::input()) {
        Some(iters) => {
            let content: Input = Rc::new(read_input());
            match bench::repeat(iters, fun(move |()| parse_json(content.clone()))) {
                Some(None) => io::writeln(b"Invalid JSON"),
                Some(Some(json)) => {
                    let (hash, ()) = state::run(&hash_value(json), 0);
                    io::writeln(&string::i64_to_string(hash));
                }
                None => (),
            }
        }
        None => io::writeln(b"Please enter an iteration count"),
    }
}
