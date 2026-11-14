// A dispatch inside a constant-bound loop: i = 0 gives a Cat, i = 1 a Dog.
// A single walk of the loop body saw only i = 0 (FSA {Cat}; an unguarded
// single rewrite then printed 2 instead of 3).
pub trait Animal {
    fn speak(&self, base: usize) -> usize;
}

pub struct Cat;
#[votrace::trace]
impl Animal for Cat {
    fn speak(&self, base: usize) -> usize {
        base + 1
    }
}

pub struct Dog;
#[votrace::trace]
impl Animal for Dog {
    fn speak(&self, base: usize) -> usize {
        base + 2
    }
}

#[inline(never)]
fn make(sel: usize) -> &'static dyn Animal {
    if sel == 0 { &Cat } else { &Dog }
}

fn main() {
    let mut sum = 0;
    for i in 0..2 {
        sum += make(i).speak(0);
    }
    println!("{sum}");
}
