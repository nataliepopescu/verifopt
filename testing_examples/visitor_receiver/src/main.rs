// Double dispatch with a receiver of several types: `a.visit(&V)` runs
// Cat::visit or Dog::visit, and each passes `self` on to the visitor.
// Cat::visit's `self` can only be a Cat (the dispatch went through Cat's
// vtable), so `on_cat`'s `a.work()` reaches only Cat::work and `on_dog`'s
// only Dog::work - each a single-target site.
pub trait Visitor {
    fn on_cat(&self, a: &dyn Animal) -> usize;
    fn on_dog(&self, a: &dyn Animal) -> usize;
}

pub trait Animal {
    fn work(&self) -> usize;
    fn visit(&self, v: &dyn Visitor) -> usize;
}

pub struct Cat;
#[votrace::trace]
impl Animal for Cat {
    fn work(&self) -> usize {
        1
    }
    fn visit(&self, v: &dyn Visitor) -> usize {
        v.on_cat(self)
    }
}

pub struct Dog;
#[votrace::trace]
impl Animal for Dog {
    fn work(&self) -> usize {
        20
    }
    fn visit(&self, v: &dyn Visitor) -> usize {
        v.on_dog(self)
    }
}

pub struct V;
#[votrace::trace]
impl Visitor for V {
    fn on_cat(&self, a: &dyn Animal) -> usize {
        a.work()
    }
    fn on_dog(&self, a: &dyn Animal) -> usize {
        a.work() + 300
    }
}

#[inline(never)]
fn make(sel: usize) -> &'static dyn Animal {
    if sel == 0 { &Cat } else { &Dog }
}

fn main() {
    let n = std::env::args().count();
    let sum = make(n % 2).visit(&V) + make((n + 1) % 2).visit(&V);
    println!("{sum}");
}
