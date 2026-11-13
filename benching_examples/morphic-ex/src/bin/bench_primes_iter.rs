//! Port of samples/bench_primes_iter.mor (Morphic, da679c4).

use morphic_ex::bench_common::repeat;
use morphic_ex::core::io::{input, output, writeln};
use morphic_ex::core::iter::{self, Iter};
use morphic_ex::core::string::{i64_to_string, string_to_nat};
use morphic_ex::fun;

fn is_prime(n: i64) -> bool {
    !iter::any(
        iter::take_while(iter::ints(2), fun(move |i: i64| i.wrapping_mul(i) <= n)),
        fun(move |i: i64| (n / i).wrapping_mul(i) == n),
    )
}

fn primes_to(limit: i64) -> Iter<i64> {
    iter::filter(iter::range(2, limit + 1), fun(is_prime))
}

fn count_primes(limit: i64) -> i64 {
    iter::count(primes_to(limit))
}

fn main() {
    match (string_to_nat(&input()), string_to_nat(&input())) {
        (Some(iters), Some(limit)) => match repeat(iters, fun(move |()| count_primes(limit))) {
            Some(count) => {
                output(b"There are ");
                output(&i64_to_string(count));
                output(b" primes <= ");
                output(&i64_to_string(limit));
                output(b"\n");
            }
            None => {}
        },
        (_, _) => writeln(b"Please enter two positive integers (an iteration count and a limit)"),
    }
}
