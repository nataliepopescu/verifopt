//! Port of samples/lib/parse.mor (Morphic, da679c4).
//!
//! A parser is a function value from (position, input) to an optional
//! (new position, result). The input string is shared as an [`Input`]
//! (`Rc<Vec<u8>>`): every combinator passes it on to the parsers it calls,
//! and Morphic shares immutable arrays without copying, so an `Rc` keeps
//! that O(1) where a `Vec<u8>` argument would be copied at every step (a
//! borrowed `&[u8]` can't be the argument of a `'static` `Fun` without
//! making every parser generic over a lifetime).
//!
//! Morphic's top-level parser constants become functions in the ports, so
//! each use builds the parser afresh. Results are `Clone` because `pure(x)`
//! returns `x` every time it runs.

use std::rc::Rc;

use crate::core::{array, option};
use crate::{Fun, fun};

/// The input string, shared by every parser of one parse.
pub type Input = Rc<Vec<u8>>;

pub struct Parse<A>(pub Fun<(i64, Input), Option<(i64, A)>>);

impl<A> Clone for Parse<A> {
    fn clone(&self) -> Self {
        Parse(self.0.clone())
    }
}

pub fn parse_from<A>(i: i64, s: Input, p: &Parse<A>) -> Option<(i64, A)> {
    let Parse(f) = p;
    f((i, s))
}

pub fn parse_prefix<A>(s: Input, p: &Parse<A>) -> Option<(i64, A)> {
    parse_from(0, s, p)
}

pub fn parse_all<A: 'static>(s: Input, p: &Parse<A>) -> Option<A> {
    let len = array::len(&s);
    option::and_then(parse_prefix(s, p), fun(move |(i, x)| if i == len { Some(x) } else { None }))
}

pub fn pure<A: Clone + 'static>(x: A) -> Parse<A> {
    Parse(fun(move |(i, _s)| Some((i, x.clone()))))
}

pub fn fail<A: 'static>() -> Parse<A> {
    Parse(fun(|(_, _)| None))
}

pub fn lazy<A: 'static>(f: Fun<(), Parse<A>>) -> Parse<A> {
    Parse(fun(move |(i, s)| parse_from(i, s, &f(()))))
}

pub fn map<A: 'static, B: 'static>(p: Parse<A>, f: Fun<A, B>) -> Parse<B> {
    Parse(fun(move |(i, s)| {
        let f = f.clone();
        option::map(parse_from(i, s, &p), fun(move |(j, x)| (j, f(x))))
    }))
}

pub fn and_then<A: 'static, B: 'static>(p: Parse<A>, f: Fun<A, Parse<B>>) -> Parse<B> {
    Parse(fun(move |(i, s): (i64, Input)| {
        let (f, s2) = (f.clone(), s.clone());
        option::and_then(parse_from(i, s, &p), fun(move |(j, x)| parse_from(j, s2.clone(), &f(x))))
    }))
}

pub fn skip_pre<A: 'static, B: 'static>(p: Parse<A>, q: Parse<B>) -> Parse<B> {
    Parse(fun(move |(i, s): (i64, Input)| {
        let (q, s2) = (q.clone(), s.clone());
        option::and_then(parse_from(i, s, &p), fun(move |(j, _)| parse_from(j, s2.clone(), &q)))
    }))
}

pub fn skip_post<A: Clone + 'static, B: 'static>(p: Parse<A>, q: Parse<B>) -> Parse<A> {
    Parse(fun(move |(i, s): (i64, Input)| {
        let (q, s2) = (q.clone(), s.clone());
        option::and_then(
            parse_from(i, s, &p),
            fun(move |(j, x): (i64, A)| {
                option::map(parse_from(j, s2.clone(), &q), fun(move |(k, _)| (k, x.clone())))
            }),
        )
    }))
}

pub fn or<A: 'static>(p: Parse<A>, q: Parse<A>) -> Parse<A> {
    Parse(fun(move |(i, s): (i64, Input)| {
        let (q, s2) = (q.clone(), s.clone());
        option::or_else(parse_from(i, s, &p), fun(move |()| parse_from(i, s2.clone(), &q)))
    }))
}

pub fn many0_fold<A: Clone + 'static, B: Clone + 'static>(
    p: Parse<A>,
    init: B,
    combine: Fun<(B, A), B>,
) -> Parse<B> {
    and_then(
        optional(p.clone()),
        fun(move |opt_x| match opt_x {
            None => pure(init.clone()),
            Some(x) => many0_fold(p.clone(), combine((init.clone(), x)), combine.clone()),
        }),
    )
}

pub fn many0<A: Clone + 'static>(p: Parse<A>) -> Parse<Vec<A>> {
    // lazy to ensure a fresh array is allocated each time
    lazy(fun(move |()| many0_fold(p.clone(), Vec::new(), fun(|(arr, x)| array::push(arr, x)))))
}

pub fn skip_many0<A: Clone + 'static>(p: Parse<A>) -> Parse<()> {
    lazy(fun(move |()| many0_fold(p.clone(), (), fun(|(_, _)| ()))))
}

pub fn many1_fold<A: Clone + 'static, B: Clone + 'static>(
    p: Parse<A>,
    init: B,
    combine: Fun<(B, A), B>,
) -> Parse<B> {
    and_then(
        p.clone(),
        fun(move |x| many0_fold(p.clone(), combine((init.clone(), x)), combine.clone())),
    )
}

pub fn many1<A: Clone + 'static>(p: Parse<A>) -> Parse<Vec<A>> {
    // lazy to ensure a fresh array is allocated each time
    lazy(fun(move |()| many1_fold(p.clone(), Vec::new(), fun(|(arr, x)| array::push(arr, x)))))
}

pub fn skip_many1<A: Clone + 'static>(p: Parse<A>) -> Parse<()> {
    lazy(fun(move |()| many1_fold(p.clone(), (), fun(|(_, _)| ()))))
}

pub fn sep0_fold<A: Clone + 'static, S: 'static, B: Clone + 'static>(
    p: Parse<A>,
    sep: Parse<S>,
    init: B,
    combine: Fun<(B, A), B>,
) -> Parse<B> {
    and_then(
        optional(p.clone()),
        fun(move |opt_x| match opt_x {
            None => pure(init.clone()),
            Some(x) => {
                many0_fold(skip_pre(sep.clone(), p.clone()), combine((init.clone(), x)), combine.clone())
            }
        }),
    )
}

pub fn sep0<A: Clone + 'static, S: 'static>(p: Parse<A>, sep: Parse<S>) -> Parse<Vec<A>> {
    // lazy to ensure a fresh array is allocated each time
    lazy(fun(move |()| sep0_fold(p.clone(), sep.clone(), Vec::new(), fun(|(arr, x)| array::push(arr, x)))))
}

pub fn sep1_fold<A: Clone + 'static, S: 'static, B: Clone + 'static>(
    p: Parse<A>,
    sep: Parse<S>,
    init: B,
    combine: Fun<(B, A), B>,
) -> Parse<B> {
    and_then(
        p.clone(),
        fun(move |x| many0_fold(skip_pre(sep.clone(), p.clone()), combine((init.clone(), x)), combine.clone())),
    )
}

pub fn sep1<A: Clone + 'static, S: 'static>(p: Parse<A>, sep: Parse<S>) -> Parse<Vec<A>> {
    // lazy to ensure a fresh array is allocated each time
    lazy(fun(move |()| sep1_fold(p.clone(), sep.clone(), Vec::new(), fun(|(arr, x)| array::push(arr, x)))))
}

pub fn optional<A: Clone + 'static>(p: Parse<A>) -> Parse<Option<A>> {
    or(map(p, fun(|x| Some(x))), lazy(fun(|()| pure(None))))
}

pub fn lookahead<A: 'static>(p: Parse<A>) -> Parse<A> {
    Parse(fun(move |(i, s)| option::map(parse_from(i, s, &p), fun(move |(_j, x)| (i, x)))))
}

pub fn not_followed_by<A: 'static>(p: Parse<A>) -> Parse<()> {
    Parse(fun(move |(i, s)| match parse_from(i, s, &p) {
        Some(_) => None,
        None => Some((i, ())),
    }))
}

pub fn between<A: 'static, B: 'static, C: Clone + 'static>(open: Parse<A>, close: Parse<B>, p: Parse<C>) -> Parse<C> {
    skip_pre(open, skip_post(p, close))
}

pub fn guard<A: Clone + 'static>(p: Parse<A>, f: Fun<A, bool>) -> Parse<A> {
    and_then(p, fun(move |x: A| if f(x.clone()) { pure(x) } else { fail() }))
}

pub fn u8() -> Parse<u8> {
    Parse(fun(|(i, s): (i64, Input)| if i < array::len(&s) { Some((i + 1, array::get(&s, i))) } else { None }))
}

pub fn u8_eq(b: u8) -> Parse<u8> {
    guard(u8(), fun(move |x| x == b))
}

pub fn u8_ne(b: u8) -> Parse<u8> {
    guard(u8(), fun(move |x| !(x == b)))
}

pub fn u8_range(lo: u8, hi: u8) -> Parse<u8> {
    guard(u8(), fun(move |x| lo <= x && x <= hi))
}

fn lit_from(s: Vec<u8>, i: i64) -> Parse<Vec<u8>> {
    lazy(fun(move |()| {
        if i == array::len(&s) {
            pure(s.clone())
        } else {
            skip_pre(u8_eq(array::get(&s, i)), lit_from(s.clone(), i + 1))
        }
    }))
}

pub fn lit(s: Vec<u8>) -> Parse<Vec<u8>> {
    lit_from(s, 0)
}
