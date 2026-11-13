//! Port of `core/result.mor` (Morphic's `Result` is Rust's).

use crate::core::array;
use crate::{Fun, fun};

pub fn is_ok<A, E>(res: &Result<A, E>) -> bool {
    matches!(res, Ok(_))
}

pub fn is_error<A, E>(res: &Result<A, E>) -> bool {
    matches!(res, Err(_))
}

pub fn or_default<A, E>(res: Result<A, E>, def: A) -> A {
    match res {
        Ok(x) => x,
        Err(_) => def,
    }
}

pub fn map<A, B, E>(res: Result<A, E>, f: Fun<A, B>) -> Result<B, E> {
    match res {
        Ok(x) => Ok(f(x)),
        Err(err) => Err(err),
    }
}

pub fn and_then<A, B, E>(res: Result<A, E>, f: Fun<A, Result<B, E>>) -> Result<B, E> {
    match res {
        Ok(x) => f(x),
        Err(err) => Err(err),
    }
}

pub fn or_else<A, E>(res: Result<A, E>, f: Fun<(), Result<A, E>>) -> Result<A, E> {
    match res {
        Ok(x) => Ok(x),
        Err(_) => f(()),
    }
}

fn identity<A>(x: A) -> A {
    x
}

pub fn flatten<A: 'static, E: 'static>(res: Result<Result<A, E>, E>) -> Result<A, E> {
    and_then(res, fun(identity))
}

pub fn both<A, B, E>(fst: Result<A, E>, snd: Result<B, E>) -> Result<(A, B), E> {
    match (fst, snd) {
        (Ok(x), Ok(y)) => Ok((x, y)),
        (Err(err), _) => Err(err),
        (_, Err(err)) => Err(err),
    }
}

pub fn either<A, E>(fst: Result<A, E>, snd: Result<A, E>) -> Result<A, E> {
    match (fst, snd) {
        (Ok(x), _) => Ok(x),
        (_, Ok(y)) => Ok(y),
        (Err(err1), Err(_)) => Err(err1),
    }
}

pub fn unwrap<A, E>(res: Result<A, E>) -> A {
    match res {
        Ok(x) => x,
        Err(_) => panic!("Cannot call 'Result.unwrap' on an 'Err' value"),
    }
}

pub fn str<A, E>(res: Result<A, E>, f: Fun<A, Vec<u8>>, err_f: Fun<E, Vec<u8>>) -> Vec<u8> {
    match res {
        Ok(x) => array::concat(array::concat(b"Ok(".to_vec(), &f(x)), b")"),
        Err(err) => array::concat(array::concat(b"Err(".to_vec(), &err_f(err)), b")"),
    }
}

pub fn ok_or<A, E>(opt: Option<A>, err: E) -> Result<A, E> {
    match opt {
        Some(x) => Ok(x),
        None => Err(err),
    }
}

pub fn all_ok<A: Clone + 'static, E: Clone + 'static>(results: &[Result<A, E>]) -> Result<Vec<A>, E> {
    array::foldl(
        results,
        Ok(Vec::new()),
        fun(|(acc, x): (Result<Vec<A>, E>, Result<A, E>)| match (acc, x) {
            (Ok(vals), Ok(val)) => Ok(array::concat(vals, &[val])),
            (Err(err), _) => Err(err),
            (_, Err(err)) => Err(err),
        }),
    )
}
