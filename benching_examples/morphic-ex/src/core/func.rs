//! Port of `core/func.mor`.

use crate::{Fun, fun};

pub fn id<A>(x: A) -> A {
    x
}

pub fn compose<A: 'static, B: 'static, C: 'static>(f: Fun<A, B>, g: Fun<B, C>) -> Fun<A, C> {
    fun(move |x| g(f(x)))
}

pub fn constant<A: Clone + 'static, B: 'static>(x: A) -> Fun<B, A> {
    fun(move |_| x.clone())
}

pub fn iterate<A: 'static>(func: Fun<A, A>, n: i64) -> Fun<A, A> {
    if n <= 0 { fun(id) } else { compose(func.clone(), iterate(func, n - 1)) }
}
