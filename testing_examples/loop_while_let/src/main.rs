// `while let Some(k) = it.next()` over a counter yielding 0, 1, 2: a single
// walk only saw k = 0 (a Cat).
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

struct Counter {
    n: usize,
}

impl Iterator for Counter {
    type Item = usize;
    fn next(&mut self) -> Option<usize> {
        if self.n < 3 {
            self.n += 1;
            Some(self.n - 1)
        } else {
            None
        }
    }
}

fn main() {
    let mut it = Counter { n: 0 };
    let mut sum = 0;
    while let Some(k) = it.next() {
        sum += make(k % 2).speak(0);
    }
    println!("{sum}");
}
