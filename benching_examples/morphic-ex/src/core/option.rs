//! Port of `core/option.mor` (Morphic's `Option` is Rust's).

use crate::Fun;

pub fn is_some<A>(opt: &Option<A>) -> bool {
    match opt {
        Some(_) => true,
        None => false,
    }
}

pub fn is_none<A>(opt: &Option<A>) -> bool {
    match opt {
        Some(_) => false,
        None => true,
    }
}

pub fn or_default<A>(opt: Option<A>, def: A) -> A {
    match opt {
        Some(x) => x,
        None => def,
    }
}

pub fn map<A, B>(opt: Option<A>, f: Fun<A, B>) -> Option<B> {
    match opt {
        Some(x) => Some(f(x)),
        None => None,
    }
}

pub fn and_then<A, B>(opt: Option<A>, f: Fun<A, Option<B>>) -> Option<B> {
    match opt {
        Some(x) => f(x),
        None => None,
    }
}

pub fn or_else<A>(opt: Option<A>, f: Fun<(), Option<A>>) -> Option<A> {
    match opt {
        Some(x) => Some(x),
        None => f(()),
    }
}

fn identity<A>(x: A) -> A {
    x
}

pub fn flatten<A: 'static>(opt: Option<Option<A>>) -> Option<A> {
    and_then(opt, crate::fun(identity))
}

pub fn both<A, B>(fst: Option<A>, snd: Option<B>) -> Option<(A, B)> {
    match (fst, snd) {
        (Some(x), Some(y)) => Some((x, y)),
        _ => None,
    }
}

pub fn either<A>(fst: Option<A>, snd: Option<A>) -> Option<A> {
    match (fst, snd) {
        (Some(x), _) => Some(x),
        (_, Some(y)) => Some(y),
        (None, None) => None,
    }
}

pub fn unwrap<A>(opt: Option<A>) -> A {
    match opt {
        Some(x) => x,
        None => panic!("Cannot call 'Option.unwrap' on a 'None' value"),
    }
}

pub fn str<A>(opt: Option<A>, f: Fun<A, Vec<u8>>) -> Vec<u8> {
    match opt {
        Some(x) => {
            let mut s = b"Some(".to_vec();
            s.extend(f(x));
            s.extend(b")");
            s
        }
        None => b"None".to_vec(),
    }
}
