//! Port of `core/state.mor`: a state computation is a function value
//! (`type State s r { State(s -> (s, r)) }`).

use crate::core::iter::{self, Iter};
use crate::{Fun, fun};

pub struct State<S, R>(pub Fun<S, (S, R)>);

impl<S, R> Clone for State<S, R> {
    fn clone(&self) -> Self {
        State(self.0.clone())
    }
}

pub fn get<S: Clone + 'static>() -> State<S, S> {
    State(fun(|s: S| (s.clone(), s)))
}

pub fn set<S: Clone + 'static>(s: S) -> State<S, ()> {
    State(fun(move |_| (s.clone(), ())))
}

pub fn modify<S: 'static>(f: Fun<S, S>) -> State<S, ()> {
    State(fun(move |s| (f(s), ())))
}

pub fn modify_ret<S, R>(f: Fun<S, (S, R)>) -> State<S, R> {
    State(f)
}

pub fn pure<S: 'static, R: Clone + 'static>(x: R) -> State<S, R> {
    State(fun(move |s| (s, x.clone())))
}

pub fn run<S, R>(body: &State<S, R>, init: S) -> (S, R) {
    (body.0)(init)
}

pub fn bind<S: 'static, A: 'static, B: 'static>(fst: State<S, A>, cont: Fun<A, State<S, B>>) -> State<S, B> {
    State(fun(move |s1| {
        let (s2, res) = run(&fst, s1);
        run(&cont(res), s2)
    }))
}

pub fn seq<S: 'static, A: 'static, B: 'static>(fst: State<S, A>, snd: State<S, B>) -> State<S, B> {
    bind(fst, fun(move |_| snd.clone()))
}

pub fn for_each<A: 'static, S: 'static>(it: Iter<A>, f: Fun<A, State<S, ()>>) -> State<S, ()> {
    State(fun(move |init| {
        let f = f.clone();
        let fin = iter::foldl(
            it.clone(),
            init,
            fun(move |(accum, x)| {
                let (new_accum, _) = run(&f(x), accum);
                new_accum
            }),
        );
        (fin, ())
    }))
}
