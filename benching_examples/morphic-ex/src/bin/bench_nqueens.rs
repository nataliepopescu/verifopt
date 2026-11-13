//! Port of samples/bench_nqueens.mor (Morphic, da679c4).
// based off https://github.com/koka-lang/koka/blob/b3122869ac74bfb6f432f7e76eeb723b1f69a491/test/bench/koka/nqueens.kk

use morphic_ex::bench_common::repeat;
use morphic_ex::core::array;
use morphic_ex::core::io::{input, writeln};
use morphic_ex::core::string::{equal, i64_to_string, string_to_nat};
use morphic_ex::{Fun, fun};

// Declared but unused in the Morphic source.
#[allow(dead_code)]
struct Solution(Vec<i64>);

#[allow(dead_code)]
struct Solutions(Vec<Solution>);

fn safe(queen: i64, diag: i64, xs: &[i64]) -> bool {
    if array::len(xs) == 0 {
        true
    } else {
        let (q, qs) = xs.split_last().unwrap();
        let q = *q;
        !(queen == q) && !(queen == q + diag) && !(queen == q - diag) && safe(queen, diag + 1, qs)
    }
}

fn append_safe(queen: i64, xs: &[i64], xss: Vec<Vec<i64>>) -> Vec<Vec<i64>> {
    let (mut queen, mut xss) = (queen, xss);
    loop {
        if queen <= 0 {
            return xss;
        }
        if safe(queen, 1, xs) {
            xss = array::push(xss, array::push(xs.to_vec(), queen));
        }
        queen -= 1;
    }
}

fn extend(queen: i64, acc: Vec<Vec<i64>>, xss: Vec<Vec<i64>>) -> Vec<Vec<i64>> {
    let (mut acc, mut xss) = (acc, xss);
    loop {
        match xss.pop() {
            None => return acc,
            Some(xs) => acc = append_safe(queen, &xs, acc),
        }
    }
}

fn find_solutions(n: i64, queen: i64) -> Vec<Vec<i64>> {
    if queen == 0 { vec![vec![]] } else { extend(n, Vec::new(), find_solutions(n, queen - 1)) }
}

fn nqueens(n: i64) -> i64 {
    array::len(&find_solutions(n, n))
}

fn main() {
    let iter_str = input();
    let benchmark_name = input();
    let test_fn: Fun<i64, i64> = if equal(&benchmark_name, b"nqueens-functional") {
        fun(nqueens)
    } else if equal(&benchmark_name, b"nqueens-iterative") {
        fun(nqueens2)
    } else {
        panic!("hello")
    };
    match (string_to_nat(&iter_str), string_to_nat(&input())) {
        (Some(iters), Some(n_queens)) => match repeat(iters, fun(move |()| test_fn(n_queens))) {
            Some(n) => writeln(&i64_to_string(n)),
            None => {}
        },
        (_, _) => writeln(b"Please enter two positive integers (an iteration count and the number of queens)"),
    }
}

fn nqueens2(n: i64) -> i64 {
    let initial = Vec::new(); // Empty board to start
    array::len(&find_solutions2(n, initial, Vec::new()))
}

// Helper to find all solutions recursively
fn find_solutions2(n: i64, current: Vec<i64>, solutions: Vec<Vec<i64>>) -> Vec<Vec<i64>> {
    if array::len(&current) == n {
        // Found a valid solution, add it to solutions
        array::push(solutions, current)
    } else {
        // Try placing queen in each column of next row
        try_placements(n, &current, solutions, 0)
    }
}

// Try placing queen in each column of current row
fn try_placements(n: i64, current: &[i64], solutions: Vec<Vec<i64>>, col: i64) -> Vec<Vec<i64>> {
    let (mut solutions, mut col) = (solutions, col);
    loop {
        if col >= n {
            return solutions;
        }
        let new_solutions = if is_safe(current, array::len(current), col) {
            find_solutions2(n, array::push(current.to_vec(), col), solutions)
        } else {
            solutions
        };
        solutions = new_solutions;
        col += 1;
    }
}

// Check if placing a queen at (row,col) is safe
fn is_safe(board: &[i64], row: i64, col: i64) -> bool {
    check_safe_rec(board, row, col, 0)
}

fn check_safe_rec(board: &[i64], row: i64, col: i64, i: i64) -> bool {
    let mut i = i;
    loop {
        if i >= row {
            return true;
        }
        let prev_col = array::get(board, i);
        let prev_row = i;

        // Check if queens attack each other
        if prev_col == col {
            // Same column
            return false;
        } else if prev_row + prev_col == row + col {
            // Same diagonal
            return false;
        } else if prev_row - prev_col == row - col {
            // Same diagonal
            return false;
        } else {
            i += 1;
        }
    }
}
