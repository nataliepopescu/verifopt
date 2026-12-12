use shape_ci_vs_fsa::*;

fn main() {
    let c = Circle { r: 1.0 };
    let q = Square { side: 2.0 };
    let a = total(&c); // only Circle reaches `total`
    let b = report(&q); // Square is compiled and is a `dyn Shape`, but only here
    println!("{a} {b}");
}
