//! Port of `core/iter.mor`: a lazy iterator is a function value returning
//! the next element and the rest (`type Iter a { Iter(() -> Option (a, Iter a)) }`).

use std::rc::Rc;

use crate::{Fun, fun};

pub struct Iter<A>(pub Fun<(), Option<(A, Iter<A>)>>);

impl<A> Clone for Iter<A> {
    fn clone(&self) -> Self {
        Iter(self.0.clone())
    }
}

// Creating iterators:

pub fn empty<A: 'static>() -> Iter<A> {
    Iter(fun(|()| None))
}

pub fn once<A: Clone + 'static>(x: A) -> Iter<A> {
    Iter(fun(move |()| Some((x.clone(), empty()))))
}

pub fn forever<A: Clone + 'static>(x: A) -> Iter<A> {
    Iter(fun(move |()| Some((x.clone(), forever(x.clone())))))
}

pub fn range(lo: i64, hi: i64) -> Iter<i64> {
    Iter(fun(move |()| if lo < hi { Some((lo, range(lo + 1, hi))) } else { None }))
}

pub fn ints(lo: i64) -> Iter<i64> {
    Iter(fun(move |()| Some((lo, ints(lo + 1)))))
}

/// Takes the array as a `Vec` or as a shared `Rc<Vec>`: Morphic shares
/// arrays, so a caller that keeps using its array passes an `Rc` clone
/// instead of copying it.
pub fn items<A: Clone + 'static>(arr: impl Into<Rc<Vec<A>>>) -> Iter<A> {
    let arr: Rc<Vec<A>> = arr.into();
    let len = arr.len() as i64;
    map(range(0, len), fun(move |idx: i64| arr[idx as usize].clone()))
}

// Transforming iterators:

pub fn cons_lazy<A: 'static>(x: Fun<(), A>, xs: Fun<(), Iter<A>>) -> Iter<A> {
    Iter(fun(move |()| Some((x(()), xs(())))))
}

pub fn chain_lazy<A: 'static>(fst: Iter<A>, snd: Fun<(), Iter<A>>) -> Iter<A> {
    Iter(fun(move |()| match next(&fst) {
        Some((x, xs)) => Some((x, chain_lazy(xs, snd.clone()))),
        None => next(&snd(())),
    }))
}

pub fn chain<A: 'static>(fst: Iter<A>, snd: Iter<A>) -> Iter<A> {
    chain_lazy(fst, fun(move |()| snd.clone()))
}

pub fn map<A: 'static, B: 'static>(it: Iter<A>, f: Fun<A, B>) -> Iter<B> {
    Iter(fun(move |()| match next(&it) {
        Some((x, xs)) => Some((f(x), map(xs, f.clone()))),
        None => None,
    }))
}

pub fn flatten<A: 'static>(it: Iter<Iter<A>>) -> Iter<A> {
    Iter(fun(move |()| match next(&it) {
        Some((x, xs)) => next(&chain_lazy(x, fun(move |()| flatten(xs.clone())))),
        None => None,
    }))
}

pub fn flat_map<A: 'static, B: 'static>(it: Iter<A>, f: Fun<A, Iter<B>>) -> Iter<B> {
    flatten(map(it, f))
}

pub fn filter<A: Clone + 'static>(it: Iter<A>, f: Fun<A, bool>) -> Iter<A> {
    Iter(fun(move |()| match next(&it) {
        Some((x, xs)) => {
            if f(x.clone()) {
                Some((x, filter(xs, f.clone())))
            } else {
                next(&filter(xs, f.clone()))
            }
        }
        None => None,
    }))
}

pub fn take<A: 'static>(it: Iter<A>, count: i64) -> Iter<A> {
    if count > 0 {
        Iter(fun(move |()| match next(&it) {
            Some((x, xs)) => Some((x, take(xs, count - 1))),
            None => None,
        }))
    } else {
        empty()
    }
}

pub fn take_while<A: Clone + 'static>(it: Iter<A>, f: Fun<A, bool>) -> Iter<A> {
    Iter(fun(move |()| match next(&it) {
        Some((x, xs)) => {
            if f(x.clone()) {
                Some((x, take_while(xs, f.clone())))
            } else {
                None
            }
        }
        None => None,
    }))
}

pub fn zip<A: 'static, B: 'static>(it1: Iter<A>, it2: Iter<B>) -> Iter<(A, B)> {
    Iter(fun(move |()| match (next(&it1), next(&it2)) {
        (Some((x, xs)), Some((y, ys))) => Some(((x, y), zip(xs, ys))),
        _ => None,
    }))
}

pub fn enumerate<A: 'static>(it: Iter<A>) -> Iter<(i64, A)> {
    zip(ints(0), it)
}

// Consuming iterators:

pub fn next<A>(it: &Iter<A>) -> Option<(A, Iter<A>)> {
    (it.0)(())
}

pub fn foldl<A, B>(it: Iter<A>, init: B, combine: Fun<(B, A), B>) -> B {
    let (mut it, mut acc) = (it, init);
    loop {
        match next(&it) {
            Some((x, xs)) => {
                acc = combine((acc, x));
                it = xs;
            }
            None => return acc,
        }
    }
}

pub fn foldr<A, B>(it: Iter<A>, init: B, combine: Fun<(A, B), B>) -> B {
    match next(&it) {
        Some((x, xs)) => combine((x, foldr(xs, init, combine.clone()))),
        None => init,
    }
}

pub fn sum(it: Iter<i64>) -> i64 {
    foldl(it, 0, fun(|(x, y): (i64, i64)| x.wrapping_add(y)))
}

pub fn count<A: 'static>(it: Iter<A>) -> i64 {
    sum(map(it, fun(|_| 1)))
}

pub fn any<A: Clone>(it: Iter<A>, f: Fun<A, bool>) -> bool {
    let mut it = it;
    loop {
        match next(&it) {
            Some((x, xs)) => {
                if f(x) {
                    return true;
                }
                it = xs;
            }
            None => return false,
        }
    }
}

pub fn all<A: Clone>(it: Iter<A>, f: Fun<A, bool>) -> bool {
    let mut it = it;
    loop {
        match next(&it) {
            Some((x, xs)) => {
                if !f(x) {
                    return false;
                }
                it = xs;
            }
            None => return true,
        }
    }
}

pub fn equal<A>(it1: Iter<A>, it2: Iter<A>, eq: Fun<(A, A), bool>) -> bool {
    let (mut it1, mut it2) = (it1, it2);
    loop {
        match (next(&it1), next(&it2)) {
            (None, None) => return true,
            (Some((x, xs)), Some((y, ys))) => {
                if !eq((x, y)) {
                    return false;
                }
                it1 = xs;
                it2 = ys;
            }
            (_, _) => return false,
        }
    }
}

pub fn find<A: Clone>(it: Iter<A>, f: Fun<A, bool>) -> Option<A> {
    let mut it = it;
    loop {
        match next(&it) {
            Some((x, xs)) => {
                if f(x.clone()) {
                    return Some(x);
                }
                it = xs;
            }
            None => return None,
        }
    }
}

pub fn find_map<A, B>(it: Iter<A>, f: Fun<A, Option<B>>) -> Option<B> {
    let mut it = it;
    loop {
        match next(&it) {
            Some((x, xs)) => match f(x) {
                Some(y) => return Some(y),
                None => it = xs,
            },
            None => return None,
        }
    }
}

pub fn join<A: 'static>(it: Iter<Iter<A>>, sep: Iter<A>) -> Iter<A> {
    Iter(fun(move |()| match next(&it) {
        Some((x, xs)) => {
            let sep = sep.clone();
            next(&chain_lazy(
                x,
                fun(move |()| {
                    let (xs, sep2) = (xs.clone(), sep.clone());
                    chain_lazy(sep.clone(), fun(move |()| join(xs.clone(), sep2.clone())))
                }),
            ))
        }
        None => None,
    }))
}

pub fn find_index<A: 'static>(it: Iter<A>, f: Fun<A, bool>) -> Option<i64> {
    find_map(enumerate(it), fun(move |(idx, x): (i64, A)| if f(x) { Some(idx) } else { None }))
}

pub fn for_each<A>(it: Iter<A>, f: Fun<A, ()>) {
    let mut it = it;
    while let Some((x, xs)) = next(&it) {
        f(x);
        it = xs;
    }
}
