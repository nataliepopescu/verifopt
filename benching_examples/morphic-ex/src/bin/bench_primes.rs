//! Port of samples/bench_primes.mor (Morphic, da679c4).

use morphic_ex::bench_common::repeat;
use morphic_ex::core::io::{input, output, writeln};
use morphic_ex::core::string::{i64_to_string, string_to_nat};
use morphic_ex::fun;

// Trial division is inefficient, but it's a simple test of the performance of basic arithmetic and
// control flow operations.
fn has_divisor_above(n: i64, i: i64) -> bool {
    let mut i = i;
    loop {
        if i.wrapping_mul(i) > n {
            return false;
        } else if (n / i).wrapping_mul(i) == n {
            return true;
        } else {
            i += 1;
        }
    }
}

fn is_prime(n: i64) -> bool {
    !has_divisor_above(n, 2)
}

fn count_primes_rec(n: i64, accum: i64) -> i64 {
    let (mut n, mut accum) = (n, accum);
    loop {
        if n <= 1 {
            return accum;
        } else if is_prime(n) {
            n -= 1;
            accum += 1;
        } else {
            n -= 1;
        }
    }
}

fn count_primes(n: i64) -> i64 {
    count_primes_rec(n, 0)
}

fn main() {
    match (string_to_nat(&input()), string_to_nat(&input())) {
        (Some(iters), Some(limit)) => {
            let result = repeat(iters, fun(move |()| count_primes(limit)));
            match result {
                Some(count) => {
                    output(b"There are ");
                    output(&i64_to_string(count));
                    output(b" primes <= ");
                    output(&i64_to_string(limit));
                    output(b"\n");
                }
                None => {}
            }
        }
        (_, _) => writeln(b"Please enter two positive integer (an iteration count and a limit)"),
    }
}
