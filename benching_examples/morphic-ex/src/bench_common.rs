//! Port of `samples/lib/bench_common.mor`.

use crate::Fun;

/// Runs `body` `count` times and returns the last result (`None` if
/// `count < 1`).
pub fn repeat<A>(count: i64, body: Fun<(), A>) -> Option<A> {
    if count < 1 {
        return None;
    }
    let mut count = count;
    loop {
        let result = body(());
        if count == 1 {
            return Some(result);
        }
        count -= 1;
    }
}
