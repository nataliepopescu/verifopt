//! Port of samples/bench_primes_sieve.mor (Morphic, da679c4).

use morphic_ex::bench_common::repeat;
use morphic_ex::core::io::{input, writeln};
use morphic_ex::core::string::{i64_to_string, string_to_nat};
use morphic_ex::core::{array, iter};
use morphic_ex::fun;

#[derive(Clone, Copy)]
enum Primality {
    Prime,
    Composite,
}

use Primality::*;

fn sieve(limit: i64) -> Vec<Primality> {
    let init_arr = array::set(array::set(array::fill(limit, Prime), 0, Composite), 1, Composite);
    iter::foldl(
        iter::range(2, limit),
        init_arr,
        fun(move |(arr, n): (Vec<Primality>, i64)| match array::get(&arr, n) {
            Prime => iter::foldl(
                iter::take_while(
                    iter::map(iter::ints(2), fun(move |i: i64| i.wrapping_mul(n))),
                    fun(move |i: i64| i < limit),
                ),
                arr,
                fun(|(new, i): (Vec<Primality>, i64)| array::set(new, i, Composite)),
            ),
            Composite => arr,
        }),
    )
}

fn main() {
    match (string_to_nat(&input()), string_to_nat(&input())) {
        (Some(iters), Some(limit)) => match repeat(iters, fun(move |()| sieve(limit))) {
            Some(primes) => iter::for_each(
                iter::enumerate(iter::items(primes)),
                fun(|(i, status): (i64, Primality)| match status {
                    Prime => writeln(&i64_to_string(i)),
                    Composite => {}
                }),
            ),
            None => {}
        },
        (_, _) => writeln(b"Please enter two positive integers (an iteration count and a limit)"),
    }
}
