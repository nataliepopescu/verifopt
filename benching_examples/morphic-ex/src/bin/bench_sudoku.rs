//! Port of samples/bench_sudoku.mor (Morphic, da679c4).

use morphic_ex::core::iter::{self, Iter};
use morphic_ex::core::{array, io, string};
use morphic_ex::{Fun, fun};

// Basic functions

/// `mod` (a Rust keyword).
fn mod_(a: i64, b: i64) -> i64 {
    a.wrapping_sub(a / b * b)
}

fn rc_bp(r: i64, c: i64) -> (i64, i64) {
    (r / 2 * 2 + c / 2, mod_(r, 2) * 2 + mod_(c, 2))
}

fn bp_rc(r: i64, c: i64) -> (i64, i64) {
    rc_bp(r, c)
}

fn assert(cond: bool, msg: &str) {
    if !cond {
        panic!("{msg}")
    }
}

/// `for` (a Rust keyword).
fn for_<A: 'static>(init_state: A, start: i64, end: i64, body: Fun<(A, i64), A>) -> A {
    iter::foldl(iter::range(start, end), init_state, body)
}

// Rule type

#[derive(Clone, Copy)]
struct Rule(i64);

enum RuleType {
    Rc,
    Rn,
    Cn,
    Bn,
}

const IS_SET: i64 = 1 << 4;

fn new_rule() -> Rule {
    Rule(IS_SET - 1) // 0b1111 (4 ones)
}

fn new_single(x: i64) -> Rule {
    Rule((1 << x) | IS_SET)
}

fn check_set(rule: Rule) -> bool {
    let Rule(r) = rule;
    (r & IS_SET) == IS_SET
}

fn count_options(rule: Rule) -> i64 {
    let Rule(r) = rule;
    (r & i64_bit_not(IS_SET)).count_ones() as i64
}

fn iter_options(rule: Rule) -> Iter<i64> {
    let Rule(r) = rule;
    iter::filter(iter::range(0, 4), fun(move |x: i64| (r & (1 << x)) != 0))
}

fn i64_bit_not(x: i64) -> i64 {
    x ^ -1
}

fn set_false(rule: Rule, x: i64) -> Rule {
    let Rule(r) = rule;
    Rule(r & i64_bit_not(1 << x))
}

// Sudoku type

#[derive(Clone)]
struct Sudoku(Vec<Rule>);

fn id_to_type(id: i64) -> RuleType {
    match id / 16 {
        0 => RuleType::Rc,
        1 => RuleType::Rn,
        2 => RuleType::Cn,
        3 => RuleType::Bn,
        _ => panic!("invalid rule_id"),
    }
}

fn rule_to_id(t: RuleType, a: i64, b: i64) -> i64 {
    (match t {
        RuleType::Rc => 0,
        RuleType::Rn => 16,
        RuleType::Cn => 16 * 2,
        RuleType::Bn => 16 * 3,
    }) + 4 * a
        + b
}

fn rule_to_rcn(idx: i64, x: i64) -> (i64, i64, i64) {
    let t = id_to_type(idx);
    let a = mod_(idx, 16) / 4;
    let b = mod_(idx, 4);
    match t {
        RuleType::Rc => (a, b, x),
        RuleType::Rn => (a, x, b),
        RuleType::Cn => (x, a, b),
        RuleType::Bn => {
            let (r, c) = bp_rc(a, x);
            (r, c, b)
        }
    }
}

fn set_pencilmark_false(rules: Vec<Rule>, r: i64, c: i64, n: i64) -> Vec<Rule> {
    let (b, p) = rc_bp(r, c);
    let rules = array::update(rules, rule_to_id(RuleType::Rc, r, c), fun(move |rule| set_false(rule, n)));
    let rules = array::update(rules, rule_to_id(RuleType::Rn, r, n), fun(move |rule| set_false(rule, c)));
    let rules = array::update(rules, rule_to_id(RuleType::Cn, c, n), fun(move |rule| set_false(rule, r)));
    array::update(rules, rule_to_id(RuleType::Bn, b, n), fun(move |rule| set_false(rule, p)))
}

fn set_pencilmark(old: Vec<Rule>, r: i64, c: i64, n: i64) -> Vec<Rule> {
    let (b, p) = rc_bp(r, c);
    // RC
    let rules = for_(
        old,
        0,
        4,
        fun(move |(rules, n2): (Vec<Rule>, i64)| {
            if n == n2 {
                array::set(rules, rule_to_id(RuleType::Rc, r, c), new_single(n))
            } else {
                set_pencilmark_false(rules, r, c, n2)
            }
        }),
    );
    // RN
    let rules = for_(
        rules,
        0,
        4,
        fun(move |(rules, c2): (Vec<Rule>, i64)| {
            if c == c2 {
                array::set(rules, rule_to_id(RuleType::Rn, r, n), new_single(c))
            } else {
                set_pencilmark_false(rules, r, c2, n)
            }
        }),
    );
    // CN
    let rules = for_(
        rules,
        0,
        4,
        fun(move |(rules, r2): (Vec<Rule>, i64)| {
            if r == r2 {
                array::set(rules, rule_to_id(RuleType::Cn, c, n), new_single(r))
            } else {
                set_pencilmark_false(rules, r2, c, n)
            }
        }),
    );
    // BN
    for_(
        rules,
        0,
        4,
        fun(move |(rules, p2): (Vec<Rule>, i64)| {
            if p == p2 {
                array::set(rules, rule_to_id(RuleType::Bn, b, n), new_single(p))
            } else {
                let (r2, c2) = bp_rc(b, p2);
                set_pencilmark_false(rules, r2, c2, n)
            }
        }),
    )
}

fn new_sudoku(givens: &[u8]) -> Sudoku {
    assert(array::len(givens) == 4 * 4, "input wrong size");
    let old = array::from_iter(iter::take(iter::forever(new_rule()), 4 * 4 * 4));
    Sudoku(iter::foldl(
        iter::enumerate(iter::items(givens.to_vec())),
        old,
        fun(|(rules, (i, given)): (Vec<Rule>, (i64, u8))| match string::digit_to_nat(given) {
            Some(n) => {
                assert(n != 0, "given cannot be 0");
                let r = i / 4;
                let c = mod_(i, 4);
                set_pencilmark(rules, r, c, n - 1)
            }
            None => rules,
        }),
    ))
}

fn solve_rec(sudoku: Sudoku) -> Iter<Sudoku> {
    let Sudoku(rules) = sudoku;
    let rule_idx = iter::foldl(
        iter::filter(
            iter::enumerate(iter::items(rules.clone())),
            fun(|(_, rule): (i64, Rule)| !check_set(rule)),
        ),
        (5, None),
        fun(|((min, min_opt), (idx, rule)): ((i64, Option<i64>), (i64, Rule))| {
            let count = count_options(rule);
            if count < min { (count, Some(idx)) } else { (min, min_opt) }
        }),
    );
    match rule_idx {
        (0, _) => iter::empty(),
        (_, None) => iter::once(Sudoku(rules)),
        (_, Some(idx)) => {
            let rule = array::get(&rules, idx);
            iter::flat_map(
                iter::map(
                    iter_options(rule),
                    fun(move |x: i64| {
                        let (r, c, n) = rule_to_rcn(idx, x);
                        Sudoku(set_pencilmark(rules.clone(), r, c, n))
                    }),
                ),
                fun(solve_rec),
            )
        }
    }
}

fn solve(sudoku: Sudoku) -> Vec<Sudoku> {
    // profile point goes here
    array::from_iter(solve_rec(sudoku))
}

fn main() {
    let givens = b".1..3..14..2..4.";
    let sudoku = new_sudoku(givens);
    let solutions = solve(sudoku);
    io::writeln(&string::i64_to_string(array::len(&solutions)))
}
