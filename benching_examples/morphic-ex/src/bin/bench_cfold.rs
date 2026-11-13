//! Port of samples/bench_cfold.mor (Morphic, da679c4).
// based off https://github.com/koka-lang/koka/blob/b3122869ac74bfb6f432f7e76eeb723b1f69a491/test/bench/koka/cfold.kk

use std::rc::Rc;

use morphic_ex::bench_common::repeat;
use morphic_ex::core::io::{input, writeln};
use morphic_ex::core::math::cmp_max;
use morphic_ex::core::string::{i64_to_string, string_to_nat};
use morphic_ex::fun;

enum Expr {
    Var(#[allow(dead_code)] i64), // never read, as in the source
    Val(i64),
    Add(Rc<Expr>, Rc<Expr>),
    Mul(Rc<Expr>, Rc<Expr>),
}

use Expr::*;

fn mk_expr(n: i64, v: i64) -> Rc<Expr> {
    if n == 0 {
        if v == 0 { Rc::new(Var(1)) } else { Rc::new(Val(v)) }
    } else {
        Rc::new(Add(mk_expr(n - 1, v.wrapping_add(1)), mk_expr(n - 1, cmp_max(v.wrapping_sub(1), 0))))
    }
}

fn append_add(e0: Rc<Expr>, e3: Rc<Expr>) -> Rc<Expr> {
    match &*e0 {
        Add(e1, e2) => Rc::new(Add(e1.clone(), append_add(e2.clone(), e3))),
        _ => Rc::new(Add(e0, e3)),
    }
}

fn append_mul(e0: Rc<Expr>, e3: Rc<Expr>) -> Rc<Expr> {
    match &*e0 {
        Mul(e1, e2) => Rc::new(Mul(e1.clone(), append_mul(e2.clone(), e3))),
        _ => Rc::new(Mul(e0, e3)),
    }
}

fn reassoc(e: Rc<Expr>) -> Rc<Expr> {
    match &*e {
        Add(e1, e2) => append_add(reassoc(e1.clone()), reassoc(e2.clone())),
        Mul(e1, e2) => append_mul(reassoc(e1.clone()), reassoc(e2.clone())),
        _ => e,
    }
}

fn cfold(e: Rc<Expr>) -> Rc<Expr> {
    match &*e {
        Add(e1, e2) => {
            let e1_ = cfold(e1.clone());
            let e2_ = cfold(e2.clone());
            match &*e1_ {
                Val(a) => match &*e2_ {
                    Val(b) => Rc::new(Val(a.wrapping_add(*b))),
                    Add(f, g) => match (&**f, &**g) {
                        (_, Val(b)) => Rc::new(Add(Rc::new(Val(a.wrapping_add(*b))), f.clone())),
                        (Val(b), _) => Rc::new(Add(Rc::new(Val(a.wrapping_add(*b))), g.clone())),
                        _ => Rc::new(Add(e1_.clone(), e2_.clone())),
                    },
                    _ => Rc::new(Add(e1_.clone(), e2_.clone())),
                },
                _ => Rc::new(Add(e1_.clone(), e2_.clone())),
            }
        }
        Mul(e1, e2) => {
            let e1_ = cfold(e1.clone());
            let e2_ = cfold(e2.clone());
            match &*e1_ {
                Val(a) => match &*e2_ {
                    Val(b) => Rc::new(Val(a.wrapping_mul(*b))),
                    Mul(f, g) => match (&**f, &**g) {
                        (_, Val(b)) => Rc::new(Mul(Rc::new(Val(a.wrapping_mul(*b))), f.clone())),
                        (Val(b), _) => Rc::new(Mul(Rc::new(Val(a.wrapping_mul(*b))), g.clone())),
                        _ => Rc::new(Mul(e1_.clone(), e2_.clone())),
                    },
                    _ => Rc::new(Mul(e1_.clone(), e2_.clone())),
                },
                _ => Rc::new(Mul(e1_.clone(), e2_.clone())),
            }
        }
        _ => e,
    }
}

fn eval(e: &Expr) -> i64 {
    match e {
        Var(_) => 0,
        Val(v) => *v,
        Add(l, r) => eval(l).wrapping_add(eval(r)),
        Mul(l, r) => eval(l).wrapping_mul(eval(r)),
    }
}

fn test_cfold(x: i64) -> i64 {
    let e = mk_expr(x, 1);
    let v1 = eval(&e);
    let v2 = eval(&cfold(reassoc(e)));
    if v1 == v2 { v2 } else { 0 }
}

fn main() {
    match (string_to_nat(&input()), string_to_nat(&input())) {
        (Some(iters), Some(depth)) => match repeat(iters, fun(move |()| test_cfold(depth))) {
            Some(n) => writeln(&i64_to_string(n)),
            None => {}
        },
        (_, _) => writeln(b"Please enter two positive integers (an iteration count and a depth)"),
    }
}
