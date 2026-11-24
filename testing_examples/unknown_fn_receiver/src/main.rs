// Morphic parse_json's soundness bug, reduced. `apply`'s `f(x)` is one
// dispatch site shared by every caller. `main` calls it with closure `inc`,
// and through `run`'s `dyn Fn` receiver - `inc2` or, through an opaque
// `black_box`, `outer` - `outer` calls it with closure `scale`. The receiver
// at `run`'s call is a known closure plus an unknown `dyn Fn`: CHA lists no
// closures, so `outer` was never interpreted and `apply`'s set missed
// `scale` (a K=1 rewrite then called `inc` for it). Fixed two ways: the
// unknown part gets RTA's closures (#55), and `apply`'s caller `outer` -
// reached only through the unknown receiver - makes its set incomplete
// (caller completeness).
#[inline(never)]
fn apply(f: &dyn Fn(usize) -> usize, x: usize) -> usize {
    f(x)
}

#[inline(never)]
fn run(g: &dyn Fn(usize) -> usize, x: usize) -> usize {
    g(x)
}

fn main() {
    let k = std::env::args().count();
    let inc = |x: usize| x + 1;
    let r1 = apply(&inc, k);

    let inc2 = move |x: usize| x + 2 + k;
    let outer = move |x: usize| apply(&|y: usize| y * 100 + k, x);
    let opaque: Box<dyn Fn(usize) -> usize> = std::hint::black_box(Box::new(outer));
    let r2 = if k > 5 { run(&inc2, k) } else { run(&*opaque, k) };

    votrace::hit(&format!("r1={r1} r2={r2}"));
}
