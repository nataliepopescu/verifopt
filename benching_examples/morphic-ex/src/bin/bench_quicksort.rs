//! Port of samples/bench_quicksort.mor (Morphic, da679c4).

use morphic_ex::core::io::{input, output, writeln};
use morphic_ex::core::string::{i64_to_string, string_to_nat};
use morphic_ex::core::{array, iter};
use morphic_ex::{Fun, fun};

fn swap(arr: Vec<i64>, i: i64, j: i64) -> Vec<i64> {
    let temp = array::get(&arr, i);
    let arr_j = array::get(&arr, j);
    array::set(array::set(arr, i, arr_j), j, temp)
}

fn for_<A>(start: i64, stop: i64, init: A, func: Fun<(A, i64), A>) -> A {
    iter::foldl(iter::range(start, stop), init, func)
}

fn partition(arr: Vec<i64>, lo: i64, hi: i64) -> (i64, Vec<i64>) {
    let pivot = array::get(&arr, hi);
    for_(
        lo,
        hi + 1,
        (lo, arr),
        fun(move |((i, a), j): ((i64, Vec<i64>), i64)| {
            if j == hi {
                (i, swap(a, i, hi))
            } else if array::get(&a, j) < pivot {
                (i + 1, swap(a, i, j))
            } else {
                (i, a)
            }
        }),
    )
}

fn quicksort_help(arr: Vec<i64>, lo: i64, hi: i64) -> Vec<i64> {
    if lo >= hi {
        arr
    } else {
        let (sep, partitioned_arr) = partition(arr, lo, hi);
        quicksort_help(quicksort_help(partitioned_arr, lo, sep - 1), sep + 1, hi)
    }
}

fn quicksort(arr: Vec<i64>) -> Vec<i64> {
    let n = array::len(&arr);
    quicksort_help(arr, 0, n - 1)
}

fn copy_contents_from_start(dst: Vec<i64>, src: &[i64], start: i64) -> Vec<i64> {
    let (mut dst, mut start) = (dst, start);
    loop {
        if start >= array::len(src) {
            return dst;
        }
        dst = array::set(dst, start, array::get(src, start));
        start += 1;
    }
}

fn copy(dst: Vec<i64>, src: &[i64]) -> Vec<i64> {
    copy_contents_from_start(dst, src, 0)
}

fn clone(arr: &[i64]) -> Vec<i64> {
    copy(array::fill_with(array::len(arr), fun(|()| 0)), arr)
}

fn input_ints_help(ints: Vec<i64>) -> Vec<i64> {
    let mut ints = ints;
    loop {
        match string_to_nat(&input()) {
            Some(i64) => ints = array::push(ints, i64),
            None => return ints,
        }
    }
}

fn input_ints() -> Vec<i64> {
    input_ints_help(Vec::new())
}

fn feedforward_repeat<A>(iters: i64, init: A, op: Fun<A, A>) -> A {
    let (mut iters, mut init) = (iters, init);
    loop {
        if iters <= 0 {
            return init;
        }
        init = op(init);
        iters -= 1;
    }
}

fn main() {
    match string_to_nat(&input()) {
        Some(iters) => {
            let _length_ignored = input();
            let ints = input_ints();
            let ints2 = ints.clone();
            let sorted = feedforward_repeat(iters, clone(&ints), fun(move |buf| quicksort(copy(buf, &ints2))));
            output(b"The sorted version of\n  ");
            output(&array::str(&ints, fun(i64_to_string)));
            output(b"\nis\n  ");
            output(&array::str(&sorted, fun(i64_to_string)));
            output(b"\n");
        }
        None => writeln(
            b"Please enter an integer (expressing iteration count) followed by a sequence of line-separated integers (an array), followed by an empty line",
        ),
    }
}
