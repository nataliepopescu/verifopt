//! Port of `core/array.mor`. Morphic's builtin `get`, `len`, `push`,
//! `extract` and `reserve` are the `Vec` operations; recursion over indices
//! is loops.

use crate::core::iter::{self, Iter};
use crate::{Fun, fun};

pub fn get<A: Clone>(arr: &[A], i: i64) -> A {
    arr[i as usize].clone()
}

pub fn len<A>(arr: &[A]) -> i64 {
    arr.len() as i64
}

pub fn push<A>(mut arr: Vec<A>, x: A) -> Vec<A> {
    arr.push(x);
    arr
}

pub fn set<A>(mut arr: Vec<A>, i: i64, val: A) -> Vec<A> {
    arr[i as usize] = val;
    arr
}

pub fn update<A: Clone>(mut arr: Vec<A>, i: i64, f: Fun<A, A>) -> Vec<A> {
    let x = arr[i as usize].clone();
    arr[i as usize] = f(x);
    arr
}

pub fn try_get<A: Clone>(arr: &[A], i: i64) -> Option<A> {
    if i >= 0 && i < len(arr) { Some(get(arr, i)) } else { None }
}

pub fn concat<A: Clone>(mut a: Vec<A>, b: &[A]) -> Vec<A> {
    a.extend_from_slice(b);
    a
}

pub fn find_index<A: Clone>(arr: &[A], p: Fun<A, bool>) -> Option<i64> {
    (0..len(arr)).find(|&i| p(get(arr, i)))
}

pub fn all<A: Clone>(arr: &[A], f: Fun<A, bool>) -> bool {
    (0..len(arr)).all(|i| f(get(arr, i)))
}

pub fn foldl<A: Clone, B>(arr: &[A], accum: B, f: Fun<(B, A), B>) -> B {
    let mut accum = accum;
    for i in 0..len(arr) {
        accum = f((accum, get(arr, i)));
    }
    accum
}

pub fn is_empty<A>(arr: &[A]) -> bool {
    len(arr) == 0
}

pub fn map<A: Clone, B>(arr: &[A], f: Fun<A, B>) -> Vec<B> {
    (0..len(arr)).map(|i| f(get(arr, i))).collect()
}

pub fn slice<A: Clone>(arr: &[A], start: i64, end: i64) -> Vec<A> {
    if start < 0 || end < 0 || start >= len(arr) || end > len(arr) || end <= start {
        Vec::new()
    } else {
        arr[start as usize..end as usize].to_vec()
    }
}

pub fn zip<A: Clone, B: Clone>(a: &[A], b: &[B]) -> Vec<(A, B)> {
    let n = if len(a) < len(b) { len(a) } else { len(b) };
    (0..n).map(|i| (get(a, i), get(b, i))).collect()
}

pub fn push_front<A: Clone>(val: A, arr: &[A]) -> Vec<A> {
    concat(vec![val], arr)
}

pub fn equal<A: Clone>(arr1: &[A], arr2: &[A], eq: Fun<(A, A), bool>) -> bool {
    len(arr1) == len(arr2) && (0..len(arr1)).all(|i| eq((get(arr1, i), get(arr2, i))))
}

pub fn fill_with<A>(count: i64, mk_val: Fun<(), A>) -> Vec<A> {
    let mut arr = Vec::with_capacity(count.max(0) as usize);
    for _ in 0..count {
        arr.push(mk_val(()));
    }
    arr
}

pub fn fill<A: Clone + 'static>(count: i64, val: A) -> Vec<A> {
    fill_with(count, fun(move |()| val.clone()))
}

pub fn from_iter_with_capacity<A: 'static>(it: Iter<A>, capacity: i64) -> Vec<A> {
    iter::foldl(it, Vec::with_capacity(capacity.max(0) as usize), fun(|(arr, x)| push(arr, x)))
}

pub fn from_iter<A: 'static>(it: Iter<A>) -> Vec<A> {
    from_iter_with_capacity(it, 0)
}

pub fn reverse<A: Clone>(arr: &[A]) -> Vec<A> {
    (0..len(arr)).rev().map(|i| get(arr, i)).collect()
}

pub fn str<A: Clone + 'static>(arr: &[A], s: Fun<A, Vec<u8>>) -> Vec<u8> {
    let n = len(arr) - 1;
    let s2 = s.clone();
    let out = iter::foldl(
        iter::take(iter::items(arr.to_vec()), n),
        b"[".to_vec(),
        fun(move |(accum, item): (Vec<u8>, A)| concat(concat(accum, &s2(item)), b", ")),
    );
    concat(concat(out, &s(get(arr, n))), b"]")
}
