//! Port of samples/bench_unify.mor (Morphic, da679c4).
//!
//! `Terms` holds its array as `Rc<Vec<Term>>`: `State.get` returns the
//! state twice, which Morphic does by sharing the array (and updates it in
//! place once the copy read by `get_term` is dead). With a plain `Vec`
//! every `get_term` would copy the whole term array; with the `Rc`,
//! `set_term` / `new_term` take the `Vec` back out (`Rc::unwrap_or_clone`,
//! no copy when it is no longer shared) and update it in place.

use std::rc::Rc;

use morphic_ex::bench_common as bench;
use morphic_ex::core::iter::{self, Iter};
use morphic_ex::core::state::{self, State};
use morphic_ex::core::{array, io, string};
use morphic_ex::parse::{self, Parse};
use morphic_ex::{Fun, fun};

#[derive(Clone, Copy)]
struct VarId(i64);

fn var_id_eq(v1: VarId, v2: VarId) -> bool {
    let VarId(id1) = v1;
    let VarId(id2) = v2;
    id1 == id2
}

#[derive(Clone, Copy)]
struct HeadId(i64);

fn head_id_eq(h1: HeadId, h2: HeadId) -> bool {
    let HeadId(id1) = h1;
    let HeadId(id2) = h2;
    id1 == id2
}

#[derive(Clone)]
enum Term {
    Unknown,
    Equal(VarId),
    Term(HeadId, Vec<VarId>),
    Recursing,
}

#[derive(Clone)]
struct Terms(Rc<Vec<Term>>);

fn get_term(var: VarId) -> State<Terms, Term> {
    state::bind(
        state::get(),
        fun(move |terms: Terms| {
            let VarId(id) = var;
            let Terms(ts) = terms;
            state::pure(array::get(&ts, id))
        }),
    )
}

fn set_term(var: VarId, new: Term) -> State<Terms, ()> {
    state::modify(fun(move |terms: Terms| {
        let VarId(id) = var;
        let Terms(ts) = terms;
        let new_ts = array::set(Rc::unwrap_or_clone(ts), id, new.clone());
        Terms(Rc::new(new_ts))
    }))
}

fn follow(var: VarId) -> State<Terms, VarId> {
    state::bind(
        get_term(var),
        fun(move |term| match term {
            Term::Equal(v1) => state::bind(
                follow(v1),
                fun(move |v2| {
                    if var_id_eq(v1, v2) {
                        state::pure(v2)
                    } else {
                        state::bind(set_term(var, Term::Equal(v2)), fun(move |()| state::pure(v2)))
                    }
                }),
            ),
            _ => state::pure(var),
        }),
    )
}

fn for_each_checked<A: 'static, S: 'static>(it: Iter<A>, f: Fun<A, State<S, bool>>) -> State<S, bool> {
    match iter::next(&it) {
        Some((x, xs)) => state::bind(
            f(x),
            fun(move |b| if b { for_each_checked(xs.clone(), f.clone()) } else { state::pure(false) }),
        ),
        None => state::pure(true),
    }
}

fn unify(v1: VarId, v2: VarId) -> State<Terms, bool> {
    state::bind(
        follow(v1),
        fun(move |v1_fol| {
            state::bind(
                follow(v2),
                fun(move |v2_fol| {
                    if var_id_eq(v1_fol, v2_fol) {
                        state::pure(true)
                    } else {
                        state::bind(
                            get_term(v1_fol),
                            fun(move |t1: Term| {
                                state::bind(
                                    get_term(v2_fol),
                                    fun(move |t2: Term| match (t1.clone(), t2) {
                                        (Term::Equal(_), _) => {
                                            panic!("follow should never return a pointer to an Equal")
                                        }
                                        (_, Term::Equal(_)) => {
                                            panic!("follow should never return a pointer to an Equal")
                                        }
                                        (Term::Unknown, _) => state::bind(
                                            set_term(v1_fol, Term::Equal(v2_fol)),
                                            fun(|()| state::pure(true)),
                                        ),
                                        (_, Term::Unknown) => state::bind(
                                            set_term(v2_fol, Term::Equal(v1_fol)),
                                            fun(|()| state::pure(true)),
                                        ),
                                        (Term::Term(h1, args1), Term::Term(h2, args2)) => state::bind(
                                            set_term(v1_fol, Term::Recursing),
                                            fun(move |()| {
                                                let (args1, args2) = (args1.clone(), args2.clone());
                                                state::bind(
                                                    set_term(v2_fol, Term::Recursing),
                                                    fun(move |()| {
                                                        if !(head_id_eq(h1, h2) && array::len(&args1) == array::len(&args2)) {
                                                            state::pure(false)
                                                        } else {
                                                            let it = iter::zip(
                                                                iter::items(args1.clone()),
                                                                iter::items(args2.clone()),
                                                            );
                                                            let args2 = args2.clone();
                                                            state::bind(
                                                                for_each_checked(it, fun(|(a, b)| unify(a, b))),
                                                                fun(move |b| {
                                                                    if b {
                                                                        let args2 = args2.clone();
                                                                        state::bind(
                                                                            set_term(v1_fol, Term::Equal(v2_fol)),
                                                                            fun(move |()| {
                                                                                state::bind(
                                                                                    set_term(v2_fol, Term::Term(h2, args2.clone())),
                                                                                    fun(|()| state::pure(true)),
                                                                                )
                                                                            }),
                                                                        )
                                                                    } else {
                                                                        state::pure(false)
                                                                    }
                                                                }),
                                                            )
                                                        }
                                                    }),
                                                )
                                            }),
                                        ),
                                        // This implements the "occurs check":
                                        (Term::Recursing, _) => state::pure(false),
                                        (_, Term::Recursing) => state::pure(false),
                                    }),
                                )
                            }),
                        )
                    }
                }),
            )
        }),
    )
}

fn new_term(term: Term) -> State<Terms, VarId> {
    state::modify_ret(fun(move |terms: Terms| {
        let Terms(ts) = terms;
        let ts = Rc::unwrap_or_clone(ts);
        let new_id = VarId(array::len(&ts));
        let new_ts = array::push(ts, term.clone());
        (Terms(Rc::new(new_ts)), new_id)
    }))
}

#[derive(Clone)]
enum Expr {
    EVar(VarId),
    EHead(HeadId, Vec<Expr>),
}

#[derive(Clone)]
struct Problem(i64, VarId, Vec<(VarId, Expr)>);

fn for_each_accum<A: 'static, B: Clone + 'static, S: 'static>(
    it: Iter<A>,
    init: B,
    f: Fun<(B, A), State<S, B>>,
) -> State<S, B> {
    match iter::next(&it) {
        Some((x, xs)) => state::bind(
            f((init, x)),
            fun(move |new_init| for_each_accum(xs.clone(), new_init, f.clone())),
        ),
        None => state::pure(init),
    }
}

fn get_expr(var: VarId) -> State<Terms, Expr> {
    state::bind(
        follow(var),
        fun(|var_fol| {
            state::bind(
                get_term(var_fol),
                fun(move |term| match term {
                    Term::Equal(_) => panic!("follow should never return a pointer to an Equal"),
                    Term::Recursing => panic!("Recursing should not occur in a valid solution"),
                    Term::Unknown => state::pure(Expr::EVar(var_fol)),
                    Term::Term(h, args) => state::bind(
                        for_each_accum(
                            iter::items(args),
                            Vec::new(),
                            fun(|(acc, arg): (Vec<Expr>, VarId)| {
                                state::bind(get_expr(arg), fun(move |expr| state::pure(array::push(acc.clone(), expr))))
                            }),
                        ),
                        fun(move |exprs| state::pure(Expr::EHead(h, exprs))),
                    ),
                }),
            )
        }),
    )
}

fn mk_expr(expr: Expr) -> State<Terms, VarId> {
    match expr {
        Expr::EVar(v) => state::pure(v),
        Expr::EHead(h, args) => state::bind(
            for_each_accum(
                iter::items(args),
                Vec::new(),
                fun(|(acc, arg): (Vec<VarId>, Expr)| {
                    state::bind(mk_expr(arg), fun(move |var| state::pure(array::push(acc.clone(), var))))
                }),
            ),
            fun(move |vars| new_term(Term::Term(h, vars))),
        ),
    }
}

fn solve(problem: Problem) -> Option<Expr> {
    let Problem(num_vars, root_var, constraints) = problem;
    let go = state::bind(
        for_each_checked(
            iter::items(constraints),
            fun(|(var, expr): (VarId, Expr)| state::bind(mk_expr(expr), fun(move |var2| unify(var, var2)))),
        ),
        fun(move |b| {
            if b {
                state::bind(get_expr(root_var), fun(|expr| state::pure(Some(expr))))
            } else {
                state::pure(None)
            }
        }),
    );
    let init_terms = array::fill_with(num_vars, fun(|()| Term::Unknown));
    let (_, result) = state::run(&go, Terms(Rc::new(init_terms)));
    result
}

fn solve_problems(problems: Iter<Problem>) -> Vec<Option<Expr>> {
    array::from_iter(iter::map(problems, fun(solve)))
}

const ASCII_QUESTION: u8 = 63;
const ASCII_EXCALAM: u8 = 33;
const ASCII_OPEN_PAREN: u8 = 40;
const ASCII_CLOSE_PAREN: u8 = 41;
const ASCII_TILDE: u8 = 126;
const ASCII_ZERO: u8 = 48;
const ASCII_NINE: u8 = 57;
const ASCII_SEMICOLON: u8 = 59;
const ASCII_COMMA: u8 = 44;

fn parse_digit() -> Parse<i64> {
    parse::map(parse::u8_range(ASCII_ZERO, ASCII_NINE), fun(|x: u8| (x - ASCII_ZERO) as i64))
}

fn parse_i64() -> Parse<i64> {
    parse::many1_fold(parse_digit(), 0, fun(|(x, y): (i64, i64)| x.wrapping_mul(10).wrapping_add(y)))
}

fn parse_var() -> Parse<VarId> {
    parse::skip_pre(parse::u8_eq(ASCII_QUESTION), parse::map(parse_i64(), fun(VarId)))
}

fn parse_head() -> Parse<HeadId> {
    parse::skip_pre(parse::u8_eq(ASCII_EXCALAM), parse::map(parse_i64(), fun(HeadId)))
}

fn parse_expr() -> Parse<Expr> {
    parse::lazy(fun(|()| {
        parse::or(
            parse::map(parse_var(), fun(Expr::EVar)),
            parse::and_then(
                parse_head(),
                fun(|head: HeadId| {
                    parse::between(
                        parse::u8_eq(ASCII_OPEN_PAREN),
                        parse::u8_eq(ASCII_CLOSE_PAREN),
                        parse::and_then(
                            parse::many0(parse_expr()),
                            fun(move |args| parse::pure(Expr::EHead(head, args))),
                        ),
                    )
                }),
            ),
        )
    }))
}

fn parse_command() -> Parse<(VarId, Expr)> {
    parse::and_then(
        parse_var(),
        fun(|var: VarId| {
            parse::skip_pre(
                parse::u8_eq(ASCII_TILDE),
                parse::and_then(parse_expr(), fun(move |expr| parse::pure((var, expr)))),
            )
        }),
    )
}

fn parse_problem() -> Parse<Problem> {
    parse::and_then(
        parse_i64(),
        fun(|num_vars: i64| {
            parse::skip_pre(
                parse::u8_eq(ASCII_SEMICOLON),
                parse::and_then(
                    parse_var(),
                    fun(move |root_var: VarId| {
                        parse::skip_pre(
                            parse::u8_eq(ASCII_SEMICOLON),
                            parse::and_then(
                                parse::sep0(parse_command(), parse::u8_eq(ASCII_COMMA)),
                                fun(move |constraints| parse::pure(Problem(num_vars, root_var, constraints))),
                            ),
                        )
                    }),
                ),
            )
        }),
    )
}

fn read_problems_rec(problems: Vec<Problem>) -> Vec<Problem> {
    let mut problems = problems;
    loop {
        let line = io::input();
        if array::len(&line) == 0 {
            return problems;
        }
        match parse::parse_all(Rc::new(line), &parse_problem()) {
            Some(problem) => problems = array::push(problems, problem),
            None => panic!("parse error"),
        }
    }
}

fn read_problems() -> Vec<Problem> {
    read_problems_rec(Vec::new())
}

fn output_expr(expr: Expr) {
    match expr {
        Expr::EVar(VarId(id)) => {
            io::output(b"?");
            io::output(&string::i64_to_string(id));
        }
        Expr::EHead(HeadId(id), args) => {
            io::output(b"!");
            io::output(&string::i64_to_string(id));
            io::output(b"(");
            iter::for_each(iter::items(args), fun(output_expr));
            io::output(b")");
        }
    }
}

fn main() {
    match string::string_to_nat(&io::input()) {
        Some(iters) => {
            let problems = Rc::new(read_problems());
            let opt_results =
                bench::repeat(iters, fun(move |()| solve_problems(iter::items(problems.clone()))));
            match opt_results {
                Some(results) => iter::for_each(
                    iter::items(results),
                    fun(|opt| match opt {
                        Some(expr) => {
                            output_expr(expr);
                            io::output(b"\n");
                        }
                        None => io::output(b"unsat\n"),
                    }),
                ),
                None => (),
            }
        }
        None => io::writeln(b"Please enter an iteration count"),
    }
}
