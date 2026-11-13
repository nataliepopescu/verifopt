//! Port of samples/bench_calc.mor (Morphic, da679c4).

use std::rc::Rc;

use morphic_ex::bench_common as bench;
use morphic_ex::core::iter::{self, Iter};
use morphic_ex::core::{array, io, option, string};
use morphic_ex::parse::{self, Parse};
use morphic_ex::{Fun, fun};

#[derive(Clone)]
enum Expr {
    Const(i64),
    Add(Rc<Expr>, Rc<Expr>),
    Sub(Rc<Expr>, Rc<Expr>),
    Mul(Rc<Expr>, Rc<Expr>),
    Div(Rc<Expr>, Rc<Expr>),
}

fn eval(e: &Expr) -> i64 {
    match e {
        Expr::Const(x) => *x,
        Expr::Add(x, y) => eval(x).wrapping_add(eval(y)),
        Expr::Sub(x, y) => eval(x).wrapping_sub(eval(y)),
        Expr::Mul(x, y) => eval(x).wrapping_mul(eval(y)),
        Expr::Div(x, y) => eval(x).wrapping_div(eval(y)),
    }
}

const ASCII_ZERO: u8 = 48;
const ASCII_NINE: u8 = 57;
const ASCII_SPACE: u8 = 32;
const ASCII_NEWLINE: u8 = 10;
const ASCII_TAB: u8 = 9;
const ASCII_ASTERISK: u8 = 42;
const ASCII_SLASH: u8 = 47;
const ASCII_PLUS: u8 = 43;
const ASCII_MINUS: u8 = 45;
const ASCII_OPEN_PAREN: u8 = 40;
const ASCII_CLOSE_PAREN: u8 = 41;

fn digit() -> Parse<i64> {
    parse::map(parse::u8_range(ASCII_ZERO, ASCII_NINE), fun(|x: u8| (x - ASCII_ZERO) as i64))
}

fn i64() -> Parse<i64> {
    parse::many1_fold(digit(), 0, fun(|(x, y): (i64, i64)| x.wrapping_mul(10).wrapping_add(y)))
}

fn space() -> Parse<()> {
    parse::map(
        parse::or(
            parse::u8_eq(ASCII_SPACE),
            parse::or(parse::u8_eq(ASCII_NEWLINE), parse::u8_eq(ASCII_TAB)),
        ),
        fun(|_| ()),
    )
}

fn spaces() -> Parse<()> {
    parse::skip_many0(space())
}

fn spaced<A: Clone + 'static>(p: Parse<A>) -> Parse<A> {
    parse::skip_pre(spaces(), parse::skip_post(p, spaces()))
}

fn atomic_expr() -> Parse<Expr> {
    parse::or(
        parse::map(i64(), fun(Expr::Const)),
        parse::lazy(fun(|()| {
            parse::skip_pre(
                parse::u8_eq(ASCII_OPEN_PAREN),
                parse::skip_post(spaced(expr()), parse::u8_eq(ASCII_CLOSE_PAREN)),
            )
        })),
    )
}

type BinOp = Fun<(Expr, Expr), Expr>;

fn operator_chain(elem: Parse<Expr>, operator: Parse<BinOp>) -> Parse<Expr> {
    parse::and_then(
        elem.clone(),
        fun(move |lhs| {
            let elem = elem.clone();
            parse::many0_fold(
                parse::and_then(
                    spaced(operator.clone()),
                    fun(move |op: BinOp| {
                        parse::and_then(elem.clone(), fun(move |rhs| parse::pure((op.clone(), rhs))))
                    }),
                ),
                lhs,
                fun(|(accum, (op, rhs)): (Expr, (BinOp, Expr))| op((accum, rhs))),
            )
        }),
    )
}

fn mul_level_operator() -> Parse<BinOp> {
    parse::or(
        parse::map(
            parse::u8_eq(ASCII_ASTERISK),
            fun(|_| -> BinOp { fun(|(x, y): (Expr, Expr)| Expr::Mul(Rc::new(x), Rc::new(y))) }),
        ),
        parse::map(
            parse::u8_eq(ASCII_SLASH),
            fun(|_| -> BinOp { fun(|(x, y): (Expr, Expr)| Expr::Div(Rc::new(x), Rc::new(y))) }),
        ),
    )
}

fn mul_level_expr() -> Parse<Expr> {
    operator_chain(atomic_expr(), mul_level_operator())
}

fn add_level_operator() -> Parse<BinOp> {
    parse::or(
        parse::map(
            parse::u8_eq(ASCII_PLUS),
            fun(|_| -> BinOp { fun(|(x, y): (Expr, Expr)| Expr::Add(Rc::new(x), Rc::new(y))) }),
        ),
        parse::map(
            parse::u8_eq(ASCII_MINUS),
            fun(|_| -> BinOp { fun(|(x, y): (Expr, Expr)| Expr::Sub(Rc::new(x), Rc::new(y))) }),
        ),
    )
}

fn add_level_expr() -> Parse<Expr> {
    operator_chain(mul_level_expr(), add_level_operator())
}

fn expr() -> Parse<Expr> {
    spaced(add_level_expr())
}

fn eval_exprs(inputs: Iter<Vec<u8>>) -> Vec<i64> {
    array::from_iter(iter::map(
        inputs,
        fun(|str: Vec<u8>| eval(&option::unwrap(parse::parse_all(Rc::new(str), &expr())))),
    ))
}

fn read_input_rec(exprs: Vec<Vec<u8>>) -> Vec<Vec<u8>> {
    let mut exprs = exprs;
    loop {
        let line = io::input();
        if array::len(&line) == 0 {
            return exprs;
        }
        exprs = array::push(exprs, line);
    }
}

fn read_input() -> Vec<Vec<u8>> {
    read_input_rec(Vec::new())
}

fn main() {
    match string::string_to_nat(&io::input()) {
        Some(iters) => {
            let exprs = Rc::new(read_input());
            match bench::repeat(iters, fun(move |()| eval_exprs(iter::items(exprs.clone())))) {
                Some(results) => iter::for_each(
                    iter::items(results),
                    fun(|result| io::writeln(&string::i64_to_string(result))),
                ),
                None => (),
            }
        }
        None => io::writeln(b"Please enter an iteration count"),
    }
}
