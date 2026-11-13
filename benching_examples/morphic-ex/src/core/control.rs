//! Port of `core/control.mor`.

use crate::Fun;

pub fn do_while<A>(cond: Fun<A, bool>, f: Fun<(), A>) {
    while cond(f(())) {}
}

pub fn while_<A>(init: A, cond: Fun<A, bool>, f: Fun<(), A>) {
    if cond(init) {
        do_while(cond, f)
    }
}

pub fn forever(f: Fun<(), ()>) -> ! {
    loop {
        f(());
    }
}
