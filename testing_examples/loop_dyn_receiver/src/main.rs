// The receiver of a dispatch inside a loop changes every iteration
// (Cat, Dog, Cat): the site must see both.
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

#[inline(never)]
fn other(sel: usize) -> usize {
    1 - sel
}

fn main() {
    let mut sel = 0;
    let mut sum = 0;
    for _ in 0..3 {
        sum += make(sel).speak(sum);
        sel = other(sel);
    }
    println!("{sum}");
}
