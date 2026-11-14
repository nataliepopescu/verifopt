// The receiver is chosen by a loop-carried accumulator: 0 before the loop
// (would pick a Cat), 6 after it (picks a Dog). Only the Dog is called.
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
    let mut acc = 0usize;
    for x in 1..4 {
        acc += x;
    }
    let animal = make(acc % 4 / 2);
    println!("{}", animal.speak(acc));
}
