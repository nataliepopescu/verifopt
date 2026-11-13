//! Port of samples/bench_deriv.mor (Morphic, da679c4).
// based off https://github.com/koka-lang/koka/blob/b3122869ac74bfb6f432f7e76eeb723b1f69a491/test/bench/koka/deriv.kk

use std::rc::Rc;

use morphic_ex::bench_common::repeat;
use morphic_ex::core::io::{input, writeln};
use morphic_ex::core::string::{equal, i64_to_string, string_to_nat};
use morphic_ex::{Fun, fun};

enum Expr {
    Val(i64),
    Var(Vec<u8>),
    Add(Rc<Expr>, Rc<Expr>),
    Mul(Rc<Expr>, Rc<Expr>),
    Pow(Rc<Expr>, Rc<Expr>),
    Ln(Rc<Expr>),
}

use Expr::*;

fn val(n: i64) -> Rc<Expr> {
    Rc::new(Val(n))
}

fn pow_rec(accum: i64, a: i64, b: i64) -> i64 {
    let (mut accum, mut b) = (accum, b);
    loop {
        if b == 0 {
            return accum;
        }
        accum = a.wrapping_mul(accum);
        b = b.wrapping_sub(1);
    }
}

fn pown(a: i64, b: i64) -> i64 {
    pow_rec(1, a, b)
}

fn add(n0: Rc<Expr>, m0: Rc<Expr>) -> Rc<Expr> {
    match (&*n0, &*m0) {
        (Val(n), Val(m)) => val(n.wrapping_add(*m)),
        (Val(0), _) => m0,
        (_, Val(0)) => n0,
        (_, Val(n)) => add(val(*n), n0),
        (Val(n), Add(vm, f)) if matches!(**vm, Val(_)) => {
            let Val(m) = **vm else { unreachable!() };
            add(val(n.wrapping_add(m)), f.clone())
        }
        (_, Add(vn, g)) if matches!(**vn, Val(_)) => {
            let Val(n) = **vn else { unreachable!() };
            add(val(n), add(n0.clone(), g.clone()))
        }
        (Add(f, g), _) => add(f.clone(), add(g.clone(), m0)),
        (_, _) => Rc::new(Add(n0, m0)),
    }
}

fn mul(n0: Rc<Expr>, m0: Rc<Expr>) -> Rc<Expr> {
    match (&*n0, &*m0) {
        (Val(n), Val(m)) => val(n.wrapping_mul(*m)),
        (Val(0), _) => val(0),
        (_, Val(0)) => val(0),
        (Val(1), _) => m0,
        (_, Val(1)) => n0,
        (_, Val(n)) => mul(val(*n), n0),
        (Val(n), Mul(vm, f)) if matches!(**vm, Val(_)) => {
            let Val(m) = **vm else { unreachable!() };
            mul(val(n.wrapping_mul(m)), f.clone())
        }
        (_, Mul(vn, g)) if matches!(**vn, Val(_)) => {
            let Val(n) = **vn else { unreachable!() };
            mul(val(n), mul(n0.clone(), g.clone()))
        }
        (Mul(f, g), _) => mul(f.clone(), mul(g.clone(), m0)),
        (_, _) => Rc::new(Mul(n0, m0)),
    }
}

fn powr(m0: Rc<Expr>, n0: Rc<Expr>) -> Rc<Expr> {
    match (&*m0, &*n0) {
        (Val(m), Val(n)) => val(pown(*m, *n)),
        (_, Val(0)) => val(1),
        (_, Val(1)) => m0,
        (Val(0), _) => val(0),
        (_, _) => Rc::new(Pow(m0, n0)),
    }
}

fn ln(n: Rc<Expr>) -> Rc<Expr> {
    match &*n {
        Val(1) => val(0),
        _ => Rc::new(Ln(n)),
    }
}

fn d(x: &[u8], e: &Rc<Expr>) -> Rc<Expr> {
    match &**e {
        Val(_) => val(0),
        Var(y) => {
            if equal(x, y) { val(1) } else { val(0) }
        }
        Add(f, g) => add(d(x, f), d(x, g)),
        Mul(f, g) => add(mul(f.clone(), d(x, g)), mul(g.clone(), d(x, f))),
        Pow(f, g) => mul(
            powr(f.clone(), g.clone()),
            add(mul(mul(g.clone(), d(x, f)), powr(f.clone(), val(-1))), mul(ln(f.clone()), d(x, g))),
        ),
        Ln(f) => mul(d(x, f), powr(f.clone(), val(-1))),
    }
}

fn count(e: &Expr) -> i64 {
    match e {
        Val(_) => 1,
        Var(_) => 1,
        Add(f, g) => count(f).wrapping_add(count(g)),
        Mul(f, g) => count(f).wrapping_add(count(g)),
        Pow(f, g) => count(f).wrapping_add(count(g)),
        Ln(f) => count(f),
    }
}

fn endopow<A>(n: i64, f: Fun<A, A>, e: A) -> A {
    let (mut n, mut e) = (n, e);
    loop {
        if n == 0 {
            return e;
        }
        e = f(e);
        n = n.wrapping_sub(1);
    }
}

fn deriv(f: Rc<Expr>) -> Rc<Expr> {
    d(b"x", &f)
}

fn run_deriv(i: i64) -> i64 {
    let x = Rc::new(Var(b"x".to_vec()));
    let f = powr(x.clone(), x);
    let e = endopow(i, fun(deriv), f);
    count(&e)
}

fn main() {
    match (string_to_nat(&input()), string_to_nat(&input())) {
        (Some(iters), Some(derivs)) => match repeat(iters, fun(move |()| run_deriv(derivs))) {
            Some(n) => writeln(&i64_to_string(n)),
            None => {}
        },
        (_, _) => writeln(b"Please enter two positive integers (an iteration count and a derivative number)"),
    }
}
