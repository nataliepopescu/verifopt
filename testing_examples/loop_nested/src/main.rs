// Nested loops: the Dog is only chosen in the last inner iteration of the
// last outer one.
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
    let mut chosen = make(0);
    for i in 0..2 {
        for j in 0..2 {
            if i == 1 && j == 1 {
                chosen = make(1);
            }
        }
    }
    println!("{}", chosen.speak(0));
}
