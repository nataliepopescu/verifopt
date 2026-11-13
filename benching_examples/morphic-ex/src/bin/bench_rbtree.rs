//! Port of samples/bench_rbtree.mor (Morphic, da679c4).
// based off https://github.com/koka-lang/koka/blob/b3122869ac74bfb6f432f7e76eeb723b1f69a491/test/bench/koka/rbtree-ck.kk

use std::rc::Rc;

use morphic_ex::bench_common::repeat;
use morphic_ex::core::array;
use morphic_ex::core::io::{input, writeln};
use morphic_ex::core::string::{equal, i64_to_string, string_to_nat};
use morphic_ex::{Fun, fun};

#[derive(Clone, Copy, PartialEq)]
enum Color {
    Red,
    Black,
}

#[derive(Clone)]
enum Tree {
    Leaf,
    Node(Color, Rc<Tree>, i64, bool, Rc<Tree>),
}

use Color::*;
use Tree::*;

fn fold<A>(t: &Tree, b: A, f: Fun<(i64, bool, A), A>) -> A {
    match t {
        Leaf => b,
        Node(_, l, k, v, r) => {
            let inner = fold(l, b, f.clone());
            fold(r, f((*k, *v, inner)), f)
        }
    }
}

fn node(c: Color, l: Rc<Tree>, k: i64, v: bool, r: Rc<Tree>) -> Rc<Tree> {
    Rc::new(Node(c, l, k, v, r))
}

fn balance1(kv: i64, vv: bool, t: Rc<Tree>, s: Tree) -> Tree {
    match &s {
        Leaf => Leaf,
        Node(_, l0, ky, vy, r2) if matches!(**l0, Node(Red, ..)) => {
            let Node(_, l, kx, vx, r1) = &**l0 else { unreachable!() };
            Node(Red, node(Black, l.clone(), *kx, *vx, r1.clone()), *ky, *vy, node(Black, r2.clone(), kv, vv, t))
        }
        Node(_, l1, ky, vy, r0) if matches!(**r0, Node(Red, ..)) => {
            let Node(_, l2, kx, vx, r) = &**r0 else { unreachable!() };
            Node(Red, node(Black, l1.clone(), *ky, *vy, l2.clone()), *kx, *vx, node(Black, r.clone(), kv, vv, t))
        }
        Node(_, l, ky, vy, r) => Node(Black, node(Red, l.clone(), *ky, *vy, r.clone()), kv, vv, t),
    }
}

fn balance2(t: Rc<Tree>, kv: i64, vv: bool, s: Tree) -> Tree {
    match &s {
        Leaf => Leaf,
        Node(_, l0, ky, vy, r2) if matches!(**l0, Node(Red, ..)) => {
            let Node(_, l, kx1, vx1, r1) = &**l0 else { unreachable!() };
            Node(Red, node(Black, t, kv, vv, l.clone()), *kx1, *vx1, node(Black, r1.clone(), *ky, *vy, r2.clone()))
        }
        Node(_, l1, ky, vy, r0) if matches!(**r0, Node(Red, ..)) => {
            let Node(_, l2, kx2, vx2, r2) = &**r0 else { unreachable!() };
            Node(Red, node(Black, t, kv, vv, l1.clone()), *ky, *vy, node(Black, l2.clone(), *kx2, *vx2, r2.clone()))
        }
        Node(_, l, ky, vy, r) => Node(Black, t, kv, vv, node(Red, l.clone(), *ky, *vy, r.clone())),
    }
}

fn is_red(t: &Tree) -> bool {
    match t {
        Node(Red, _, _, _, _) => true,
        _ => false,
    }
}

fn ins(t: &Tree, kx: i64, vx: bool) -> Tree {
    match t {
        Leaf => Node(Red, Rc::new(Leaf), kx, vx, Rc::new(Leaf)),
        Node(Red, a, ky, vy, b) => {
            if kx < *ky {
                Node(Red, Rc::new(ins(a, kx, vx)), *ky, *vy, b.clone())
            } else if kx == *ky {
                Node(Red, a.clone(), kx, vx, b.clone())
            } else {
                Node(Red, a.clone(), *ky, *vy, Rc::new(ins(b, kx, vx)))
            }
        }
        Node(Black, a, ky, vy, b) => {
            if kx < *ky {
                if is_red(a) {
                    balance1(*ky, *vy, b.clone(), ins(a, kx, vx))
                } else {
                    Node(Black, Rc::new(ins(a, kx, vx)), *ky, *vy, b.clone())
                }
            } else if kx == *ky {
                Node(Black, a.clone(), kx, vx, b.clone())
            } else if is_red(b) {
                balance2(a.clone(), *ky, *vy, ins(b, kx, vx))
            } else {
                Node(Black, a.clone(), *ky, *vy, Rc::new(ins(b, kx, vx)))
            }
        }
    }
}

fn set_black(t: Tree) -> Tree {
    match t {
        Node(_, l, k, v, r) => Node(Black, l, k, v, r),
        _ => t,
    }
}

fn insert(t: &Tree, k: i64, v: bool) -> Tree {
    if is_red(t) { set_black(ins(t, k, v)) } else { ins(t, k, v) }
}

fn r#mod(a: i64, b: i64) -> i64 {
    a.wrapping_sub(b.wrapping_mul(a / b))
}

fn make_tree_rbtree_aux(n: i64, t: Tree) -> Tree {
    let (mut n, mut t) = (n, t);
    loop {
        if n <= 0 {
            return t;
        }
        let n1 = n - 1;
        t = insert(&t, n1, r#mod(n1, 10) == 0);
        n = n1;
    }
}

fn make_tree_rbtree(n: i64) -> Tree {
    make_tree_rbtree_aux(n, Leaf)
}

fn test_rbtree(n: i64) -> i64 {
    let t = make_tree_rbtree(n);
    let v = fold(&t, 0, fun(|(_k, v, r): (i64, bool, i64)| if v { r + 1 } else { r }));
    v
}

fn make_tree_rbtreeck_aux(freq: i64, n: i64, t: Tree, acc: Vec<Tree>) -> Vec<Tree> {
    let (mut n, mut t, mut acc) = (n, t, acc);
    loop {
        if n <= 0 {
            return array::push(acc, t);
        }
        let t_ = insert(&t, n, r#mod(n, 10) == 0);
        acc = if r#mod(n, freq) == 0 { array::push(acc, t_.clone()) } else { acc };
        t = t_;
        n -= 1;
    }
}

fn make_tree_rbtreeck(freq: i64, n: i64) -> Vec<Tree> {
    make_tree_rbtreeck_aux(freq, n, Leaf, Vec::new())
}

fn test_rbtreeck(n: i64) -> i64 {
    let trees = make_tree_rbtreeck(5, n);
    let v = fold(
        &array::get(&trees, array::len(&trees) - 1),
        0,
        fun(|(_k, v, r): (i64, bool, i64)| if v { r + 1 } else { r }),
    );
    v
}

// there are two benchmarks in this file, rbtree, and rbtree-ck, this file runs them both
fn main() {
    let iter_str = input();

    let benchmark_name = input();
    let tree_fn: Fun<i64, i64> = if equal(&benchmark_name, b"rbtree") {
        fun(test_rbtree)
    } else if equal(&benchmark_name, b"rbtree-ck") {
        fun(test_rbtreeck)
    } else {
        fun(|_x| 0)
    };

    match (string_to_nat(&iter_str), string_to_nat(&input())) {
        (Some(iters), Some(size)) => match repeat(iters, fun(move |()| tree_fn(size))) {
            Some(n) => writeln(&i64_to_string(n)),
            None => {}
        },
        (_, _) => writeln(b"Please enter two positive integers (an iteration count and a tree size)"),
    }
}
