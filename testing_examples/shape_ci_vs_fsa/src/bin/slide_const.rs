use shape_ci_vs_fsa::*;

#[inline(never)]
fn foo() -> f64 {
    let input = 3;
    let c = Circle { r: 1.0 };
    let r = Square { side: 2.0 };
    let s: &dyn Shape = if input == 1 { &r } else { &c }; // never taken
    total(s)
}

fn main() {
    println!("{}", foo());
}
