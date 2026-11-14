// An array filled by a constant-bound loop in another function: the
// function must return (its loop exit must not be pruned) and the
// array holds Cats and Dogs.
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
fn fill() -> [&'static dyn Animal; 4] {
    let mut objs = [make(0); 4];
    for i in 0..4 {
        objs[i] = make(i % 2);
    }
    objs
}

fn main() {
    let objs = fill();
    let mut sum = 0;
    for a in objs.iter() {
        sum += a.speak(0);
    }
    println!("{sum}");
}
