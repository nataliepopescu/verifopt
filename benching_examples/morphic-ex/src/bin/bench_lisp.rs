//! Port of samples/bench_lisp.mor (Morphic, da679c4).
//!
//! A small Lisp interpreter (tokenizer, parser, evaluator) running a
//! meta-circular evaluator. Environments are `hashmap::HashMap`s, whose hash
//! and equality functions are function values.

use std::rc::Rc;

use morphic_ex::bench_common::repeat;
use morphic_ex::core::io::{input, writeln};
use morphic_ex::core::string::{i64_to_string, string_to_nat};
use morphic_ex::core::{array, result, string};
use morphic_ex::hashmap::{self, HashMap};
use morphic_ex::{Fun, fun};

#[derive(Clone)]
enum Token {
    TOpenParen,
    TCloseParen,
    TDot,
    TCar,
    TCdr,
    TCons,
    TPlus,
    TTrue,
    TElse,
    TFalse,
    TEq,
    TPair,
    TLambda,
    TQuote,
    TIf,
    TCond,
    TLet,
    TSymbol(Vec<u8>),
    TNumber(i64),
}
use Token::*;

// `InvalidToken` and `InvalidSyntax` are never produced, as in Morphic.
#[allow(dead_code)]
#[derive(Clone)]
enum ParseError {
    UnexpectedToken,
    InvalidToken,
    UnexpectedEndOfInput,
    InvalidSyntax(Vec<u8>),
}
use ParseError::*;

#[derive(Clone)]
enum EvalError {
    UndefinedVariable(Vec<u8>),
    TypeError(Vec<u8>),
    InvalidArguments(Vec<u8>),
    InvalidExpression(Vec<u8>),
}
use EvalError::*;

fn tokenize(bytes: Vec<u8>) -> Vec<Token> {
    tokenize_rec(bytes, 0, Vec::new(), Vec::new())
}

fn parse_token(bytes: Vec<u8>) -> Token {
    if string::equal(&bytes, b"(") {
        TOpenParen
    } else if string::equal(&bytes, b")") {
        TCloseParen
    } else if string::equal(&bytes, b"car") {
        TCar
    } else if string::equal(&bytes, b"cdr") {
        TCdr
    } else if string::equal(&bytes, b"cons") {
        TCons
    } else if string::equal(&bytes, b"plus") {
        TPlus
    } else if string::equal(&bytes, b"true") {
        TTrue
    } else if string::equal(&bytes, b"else") {
        TElse
    } else if string::equal(&bytes, b"false") {
        TFalse
    } else if string::equal(&bytes, b"eq?") {
        TEq
    } else if string::equal(&bytes, b"pair?") {
        TPair
    } else if string::equal(&bytes, b"lambda") {
        TLambda
    } else if string::equal(&bytes, b"quote") {
        TQuote
    } else if string::equal(&bytes, b"if") {
        TIf
    } else if string::equal(&bytes, b"cond") {
        TCond
    } else if string::equal(&bytes, b"let") {
        TLet
    } else {
        match string_to_nat(&bytes) {
            Some(x) => TNumber(x),
            None => TSymbol(bytes),
        }
    }
}

fn skip_comment(input_: &[u8], i: i64) -> i64 {
    let mut i = i;
    loop {
        if i >= array::len(input_) {
            return i;
        } else if array::get(input_, i) == 10u8 {
            return i + 1;
        } else {
            i += 1;
        }
    }
}

fn tokenize_rec(x: Vec<u8>, index: i64, acc: Vec<Token>, current_word: Vec<u8>) -> Vec<Token> {
    let finalize_tokens: Fun<(Vec<Token>, Vec<u8>), Vec<Token>> = fun(|(acc2, current_word2): (Vec<Token>, Vec<u8>)| {
        if array::len(&current_word2) > 0 { array::push(acc2, parse_token(current_word2)) } else { acc2 }
    });

    if index == array::len(&x) {
        finalize_tokens((acc, current_word))
    } else {
        let char = array::get(&x, index);
        let handle_special: Fun<(Token, i64), Vec<Token>> = {
            let (x, acc, current_word) = (x.clone(), acc.clone(), current_word.clone());
            fun(move |(token, next_index): (Token, i64)| {
                if array::len(&current_word) > 0 {
                    tokenize_rec(
                        x.clone(),
                        next_index,
                        array::push(array::push(acc.clone(), parse_token(current_word.clone())), token),
                        Vec::new(),
                    )
                } else {
                    tokenize_rec(x.clone(), next_index, array::push(acc.clone(), token), Vec::new())
                }
            })
        };

        let handle_whitespace: Fun<i64, Vec<Token>> = {
            let (x, acc, current_word) = (x.clone(), acc.clone(), current_word.clone());
            fun(move |next_index: i64| {
                if array::len(&current_word) > 0 {
                    tokenize_rec(
                        x.clone(),
                        next_index,
                        array::push(acc.clone(), parse_token(current_word.clone())),
                        Vec::new(),
                    )
                } else {
                    tokenize_rec(x.clone(), next_index, acc.clone(), Vec::new())
                }
            })
        };

        match char {
            32u8 => handle_whitespace(index + 1),                      // space
            9u8 => handle_whitespace(index + 1),                       // tab
            10u8 => handle_whitespace(index + 1),                      // newline
            59u8 => handle_whitespace(skip_comment(&x, index + 1)),    // comment

            46u8 => handle_special((TDot, index + 1)),                 // dot
            40u8 => handle_special((TOpenParen, index + 1)),           // open paren
            41u8 => handle_special((TCloseParen, index + 1)),          // close paren

            // Everything else gets added to current word
            _ => tokenize_rec(x, index + 1, acc, array::push(current_word, char)),
        }
    }
}

#[derive(Clone)]
enum SpecialForm {
    SCar,
    SCdr,
    SCons,
    SPlus,
    STrue,
    SElse,
    SFalse,
    SEq,
    SPair,
    SLambda,
    SQuote,
    SIf,
    SCond,
    SLet,
    SSymbol(Vec<u8>),
    SNumber(i64),
}
use SpecialForm::*;

fn special_form_equal(x: &SpecialForm, y: &SpecialForm) -> bool {
    match (x, y) {
        (SCar, SCar) => true,
        (SCdr, SCdr) => true,
        (SCons, SCons) => true,
        (SPlus, SPlus) => true,
        (STrue, STrue) => true,
        (SElse, SElse) => true,
        (SFalse, SFalse) => true,
        (SEq, SEq) => true,
        (SPair, SPair) => true,
        (SLambda, SLambda) => true,
        (SQuote, SQuote) => true,
        (SIf, SIf) => true,
        (SCond, SCond) => true,
        (SLet, SLet) => true,
        (SNumber(n1), SNumber(n2)) => n1 == n2,
        (SSymbol(s1), SSymbol(s2)) => string::equal(s1, s2),
        _ => false,
    }
}

#[derive(Clone)]
enum SExp {
    SExpCons(Rc<SExp>, Rc<SExp>),
    Paren(Vec<SExp>),
    Special(SpecialForm),
}
use SExp::*;

fn parse_form(token: Token) -> SpecialForm {
    match token {
        TSymbol(s) => SSymbol(s),
        TNumber(n) => SNumber(n),
        TCar => SCar,
        TCdr => SCdr,
        TCons => SCons,
        TPlus => SPlus,
        TTrue => STrue,
        TElse => SElse,
        TFalse => SFalse,
        TEq => SEq,
        TPair => SPair,
        TLambda => SLambda,
        TQuote => SQuote,
        TIf => SIf,
        TCond => SCond,
        TLet => SLet,
        _ => panic!("Invalid token for parsing"),
    }
}

fn parse_expr(tokens: &[Token], pos: i64) -> Result<(SExp, i64), ParseError> {
    if pos >= array::len(tokens) {
        Err(UnexpectedEndOfInput)
    } else {
        match array::get(tokens, pos) {
            TOpenParen => parse_list(tokens, Vec::new(), pos + 1),
            TCloseParen => Err(UnexpectedToken),
            token => Ok((Special(parse_form(token)), pos + 1)),
        }
    }
}

fn parse_list(tokens: &[Token], parsed: Vec<SExp>, pos: i64) -> Result<(SExp, i64), ParseError> {
    if pos >= array::len(tokens) {
        Err(UnexpectedEndOfInput)
    } else {
        match array::get(tokens, pos) {
            TCloseParen => Ok((Paren(parsed), pos + 1)),
            TDot => {
                if array::len(&parsed) == 0 {
                    Err(UnexpectedToken)
                } else {
                    // After dot, parse exactly one expression then expect closing paren
                    match parse_expr(tokens, pos + 1) {
                        Ok((expr, new_pos)) => {
                            if new_pos >= array::len(tokens) {
                                Err(UnexpectedEndOfInput)
                            } else {
                                match array::get(tokens, new_pos) {
                                    TCloseParen => Ok((
                                        SExpCons(Rc::new(array::get(&parsed, 0)), Rc::new(expr)),
                                        new_pos + 1,
                                    )),
                                    _ => Err(UnexpectedToken),
                                }
                            }
                        }
                        Err(e) => Err(e),
                    }
                }
            }
            _ => match parse_expr(tokens, pos) {
                Ok((expr, new_pos)) => parse_list(tokens, array::push(parsed, expr), new_pos),
                Err(e) => Err(e),
            },
        }
    }
}

// Unused in Morphic's sample too (debugging helper).
#[allow(dead_code)]
fn token_to_string(x: Token) -> Vec<u8> {
    match x {
        TOpenParen => b"(".to_vec(),
        TDot => b".".to_vec(),
        TCar => b"car".to_vec(),
        TCdr => b"cdr".to_vec(),
        TCons => b"cons".to_vec(),
        TPlus => b"plus".to_vec(),
        TTrue => b"true".to_vec(),
        TElse => b"else".to_vec(),
        TFalse => b"false".to_vec(),
        TEq => b"eq?".to_vec(),
        TPair => b"pair?".to_vec(),
        TLambda => b"lambda".to_vec(),
        TQuote => b"quote".to_vec(),
        TIf => b"if".to_vec(),
        TCond => b"cond".to_vec(),
        TLet => b"let".to_vec(),
        TCloseParen => b")".to_vec(),
        TSymbol(s) => s,
        TNumber(n) => i64_to_string(n),
    }
}

// Unused in Morphic's sample too (debugging helper).
#[allow(dead_code)]
fn tokens_to_string(x: &[Token]) -> Vec<u8> {
    array::str(x, fun(token_to_string))
}

fn sexp_to_string(x: &SExp) -> Vec<u8> {
    match x {
        SExpCons(left, right) => array::concat(
            array::concat(array::concat(b"(".to_vec(), &sexp_to_string(left)), b" . "),
            &array::concat(sexp_to_string(right), b")"),
        ),
        Paren(inside) => array::push(
            array::foldl(
                inside,
                b"(".to_vec(),
                fun(|(acc, expr): (Vec<u8>, SExp)| {
                    if array::len(&acc) == 1 {
                        array::concat(acc, &sexp_to_string(&expr))
                    } else {
                        array::concat(array::push(acc, array::get(b" ", 0)), &sexp_to_string(&expr))
                    }
                }),
            ),
            array::get(b")", 0),
        ),
        Special(form) => special_form_to_string(form),
    }
}

fn special_form_to_string(x: &SpecialForm) -> Vec<u8> {
    match x {
        SCar => b"'car".to_vec(),
        SCdr => b"'cdr".to_vec(),
        SCons => b"'cons".to_vec(),
        SPlus => b"'plus".to_vec(),
        STrue => b"'true".to_vec(),
        SElse => b"'else".to_vec(),
        SFalse => b"'false".to_vec(),
        SEq => b"'eq?".to_vec(),
        SPair => b"'pair?".to_vec(),
        SLambda => b"'lambda".to_vec(),
        SQuote => b"'quote".to_vec(),
        SIf => b"'if".to_vec(),
        SCond => b"'cond".to_vec(),
        SLet => b"'let".to_vec(),
        SNumber(n) => i64_to_string(*n),
        SSymbol(s) => s.clone(),
    }
}

fn value_to_string(x: Value) -> Vec<u8> {
    match x {
        VNull => b"null?".to_vec(),
        VCar => b"car".to_vec(),
        VCdr => b"cdr".to_vec(),
        VCons => b"cons".to_vec(),
        VPlus => b"plus".to_vec(),
        VEq => b"eq?".to_vec(),
        VPair => b"pair?".to_vec(),
        VSymbol(special) => special_form_to_string(&special),

        VLambda(_, params, body) => array::concat(
            array::concat(array::concat(b"(lambda (".to_vec(), &string::join(&params, b" ")), b") "),
            &array::concat(sexp_to_string(&body), b")"),
        ),
        VTrue => b"true".to_vec(),
        VFalse => b"false".to_vec(),
        VNumber(n) => i64_to_string(n),
        VListNil => b"()".to_vec(),
        VList(left, right) => array::concat(
            array::concat(array::concat(b"(".to_vec(), &value_to_string((*left).clone())), b" . "),
            &array::concat(value_to_string((*right).clone()), b")"),
        ),
    }
}

type Env = HashMap<Vec<u8>, Value>;

// Unused in Morphic's sample too (only in commented-out debug output).
#[allow(dead_code)]
fn env_to_string(env: &Env) -> Vec<u8> {
    hashmap::to_string(env, fun(|k| k), fun(value_to_string))
}

#[derive(Clone)]
enum Value {
    VSymbol(SpecialForm),
    VLambda(Rc<Env>, Vec<Vec<u8>>, Rc<SExp>),
    // Never produced, as in Morphic (`null?` isn't a token or a binding).
    #[allow(dead_code)]
    VNull,
    VCar,
    VCdr,
    VCons,
    VEq,
    VPair,
    VPlus,
    VTrue,
    VFalse,
    VNumber(i64),
    VListNil,
    VList(Rc<Value>, Rc<Value>),
}
use Value::*;

fn quote(x: &SExp) -> Value {
    match x {
        Special(form) => VSymbol(form.clone()),
        SExpCons(left, right) => VList(Rc::new(quote(left)), Rc::new(quote(right))),

        Paren(exprs) => array::foldl(
            &array::reverse(exprs),
            VListNil,
            fun(|(acc, expr): (Value, SExp)| VList(Rc::new(quote(&expr)), Rc::new(acc))),
        ),
    }
}

fn eval_cond(env: &Env, cond_clauses: &[SExp]) -> Result<Value, EvalError> {
    if array::len(cond_clauses) == 0 {
        Ok(VListNil)
    } else {
        match array::get(cond_clauses, 0) {
            Paren(clause) => {
                if array::len(&clause) >= 2 {
                    match eval(env, &array::get(&clause, 0)) {
                        Ok(VTrue) => eval(env, &array::get(&clause, 1)),
                        Ok(VFalse) => eval_cond(env, &array::slice(cond_clauses, 1, array::len(cond_clauses))),
                        Ok(_) => Err(TypeError(b"Cond test must evaluate to boolean".to_vec())),
                        Err(e) => Err(e),
                    }
                } else {
                    Err(TypeError(b"Cond clause must have test and expression".to_vec()))
                }
            }
            _ => Err(TypeError(b"Cond clause must be a list".to_vec())),
        }
    }
}

fn eval_let(env: &Env, bindings_: &[SExp], body: &SExp) -> Result<Value, EvalError> {
    match array::get(bindings_, 0) {
        Paren(bindings) => {
            let process_binding: Fun<(Result<Env, EvalError>, SExp), Result<Env, EvalError>> =
                fun(|(acc, binding): (Result<Env, EvalError>, SExp)| match acc {
                    Err(e) => Err(e),
                    Ok(current_env) => match binding {
                        Paren(pair) => {
                            if array::len(&pair) == 2 {
                                match array::get(&pair, 0) {
                                    Special(SSymbol(name)) => match eval(&current_env, &array::get(&pair, 1)) {
                                        Ok(value) => Ok(hashmap::insert(current_env, name, value)),
                                        Err(e) => Err(e),
                                    },
                                    _ => Err(TypeError(b"Let binding name must be a symbol".to_vec())),
                                }
                            } else {
                                Err(TypeError(b"Let binding must be a pair".to_vec()))
                            }
                        }
                        _ => Err(TypeError(b"Let binding must be a list".to_vec())),
                    },
                });
            match array::foldl(&bindings, Ok(env.clone()), process_binding) {
                Ok(new_env) => eval(&new_env, body),
                Err(e) => Err(e),
            }
        }
        _ => Err(TypeError(b"Let bindings must be a list".to_vec())),
    }
}

fn eval(env: &Env, expr: &SExp) -> Result<Value, EvalError> {
    // (Morphic's commented-out debug output is left out.)
    match expr {
        SExpCons(_, _) => Err(InvalidExpression(b"SCons not valid for eval".to_vec())),
        Special(form) => match form {
            SCar => Ok(VCar),
            SCdr => Ok(VCdr),
            SCons => Ok(VCons),
            SPlus => Ok(VPlus),
            STrue => Ok(VTrue),
            SElse => Ok(VTrue),
            SFalse => Ok(VFalse),
            SEq => Ok(VEq),
            SPair => Ok(VPair),
            SLambda => Err(TypeError(b"lambda cannot be used as a value".to_vec())),
            SQuote => Err(TypeError(b"quote cannot be used as a value".to_vec())),
            SIf => Err(TypeError(b"if cannot be used as a value".to_vec())),
            SCond => Err(TypeError(b"cond cannot be used as a value".to_vec())),
            SLet => Err(TypeError(b"let cannot be used as a value".to_vec())),

            SNumber(n) => Ok(VNumber(*n)),
            SSymbol(name) => match hashmap::get(env, name.clone()) {
                Some(value) => Ok(value),
                None => Err(UndefinedVariable(name.clone())),
            },
        },
        Paren(items) => {
            if array::len(items) == 0 {
                Ok(VListNil)
            } else {
                let first = array::get(items, 0);
                match first {
                    Special(SLambda) => {
                        if array::len(items) >= 3 {
                            match array::get(items, 1) {
                                Paren(params) => {
                                    let param_names = array::map(
                                        &params,
                                        fun(|param: SExp| match param {
                                            Special(SSymbol(name)) => Ok(name),
                                            _ => Err(TypeError(b"Lambda parameters must be symbols".to_vec())),
                                        }),
                                    );
                                    match result::all_ok(&param_names) {
                                        Ok(names) => Ok(VLambda(Rc::new(env.clone()), names, Rc::new(array::get(items, 2)))),
                                        Err(e) => Err(e),
                                    }
                                }
                                _ => Err(TypeError(b"Lambda parameters must be a list".to_vec())),
                            }
                        } else {
                            Err(InvalidArguments(b"Lambda requires 3 arguments".to_vec()))
                        }
                    }

                    Special(SQuote) => {
                        if array::len(items) >= 2 {
                            match array::get(items, 1) {
                                Special(form) => Ok(VSymbol(form)),
                                Paren(_) => Ok(quote(&array::get(items, 1))),
                                _ => Err(TypeError(b"Quote expects symbol or list".to_vec())),
                            }
                        } else {
                            Err(InvalidArguments(b"Quote requires 1 argument".to_vec()))
                        }
                    }

                    Special(SIf) => {
                        if array::len(items) >= 4 {
                            match eval(env, &array::get(items, 1)) {
                                Ok(VTrue) => eval(env, &array::get(items, 2)),
                                Ok(VFalse) => eval(env, &array::get(items, 3)),
                                Ok(_) => Err(TypeError(b"If condition must evaluate to boolean".to_vec())),
                                Err(e) => Err(e),
                            }
                        } else {
                            Err(InvalidArguments(b"If requires 3 arguments".to_vec()))
                        }
                    }

                    Special(SCond) => {
                        if array::len(items) >= 2 {
                            let clauses = array::slice(items, 1, array::len(items));
                            eval_cond(env, &clauses)
                        } else {
                            Err(InvalidArguments(b"Cond requires at least 1 clause".to_vec()))
                        }
                    }

                    Special(SLet) => {
                        if array::len(items) >= 3 {
                            eval_let(env, &[array::get(items, 1)], &array::get(items, 2))
                        } else {
                            Err(InvalidArguments(b"Let requires at least 2 arguments".to_vec()))
                        }
                    }
                    _ => {
                        let head = eval(env, &array::get(items, 0));
                        let args = array::slice(items, 1, array::len(items));
                        let env2 = env.clone();
                        let evaluated_args = array::map(&args, fun(move |arg: SExp| eval(&env2, &arg)));
                        match result::all_ok(&evaluated_args) {
                            Ok(arg_values) => match head {
                                Ok(fn_) => eval_fn(env, fn_, &arg_values),
                                Err(e) => Err(e),
                            },
                            Err(e) => Err(e),
                        }
                    }
                }
            }
        }
    }
}

fn eval_fn(_env: &Env, fn_: Value, args: &[Value]) -> Result<Value, EvalError> {
    // (Morphic's commented-out debug output is left out.)
    match fn_ {
        VEq => {
            if array::len(args) == 2 {
                // Morphic repeats the (VTrue, VTrue) and (VFalse, VFalse) arms
                // here; the unreachable copies are left out.
                match (array::get(args, 0), array::get(args, 1)) {
                    (VNumber(n1), VNumber(n2)) => {
                        if n1 == n2 {
                            Ok(VTrue)
                        } else {
                            Ok(VFalse)
                        }
                    }
                    (VTrue, VTrue) => Ok(VTrue),
                    (VFalse, VFalse) => Ok(VTrue),
                    (VListNil, VListNil) => Ok(VTrue),
                    (VNull, VNull) => Ok(VTrue),
                    (VCar, VCar) => Ok(VTrue),
                    (VCdr, VCdr) => Ok(VTrue),
                    (VCons, VCons) => Ok(VTrue),
                    (VEq, VEq) => Ok(VTrue),
                    (VPair, VPair) => Ok(VTrue),
                    (VPlus, VPlus) => Ok(VTrue),
                    (VSymbol(s1), VSymbol(s2)) => {
                        if special_form_equal(&s1, &s2) {
                            Ok(VTrue)
                        } else {
                            Ok(VFalse)
                        }
                    }
                    _ => Ok(VFalse),
                }
            } else {
                Err(InvalidArguments(b"eq? requires exactly two arguments".to_vec()))
            }
        }
        VPair => {
            if array::len(args) == 1 {
                match array::get(args, 0) {
                    VList(_, _) => Ok(VTrue),
                    _ => Ok(VFalse),
                }
            } else {
                Err(InvalidArguments(b"pair? requires exactly one argument".to_vec()))
            }
        }
        VCar => {
            if array::len(args) == 1 {
                match array::get(args, 0) {
                    VListNil => Err(TypeError(b"Cannot take car of empty list".to_vec())),
                    VList(left, _) => Ok((*left).clone()),
                    _ => Err(TypeError(b"car requires a list argument".to_vec())),
                }
            } else {
                Err(InvalidArguments(b"car requires exactly one argument".to_vec()))
            }
        }
        VCdr => {
            if array::len(args) == 1 {
                match array::get(args, 0) {
                    VListNil => Err(TypeError(b"Cannot take cdr of empty list".to_vec())),
                    VList(_, right) => Ok((*right).clone()),
                    _ => Err(TypeError(b"cdr requires a list argument".to_vec())),
                }
            } else {
                Err(InvalidArguments(b"cdr requires exactly one argument".to_vec()))
            }
        }
        VCons => {
            if array::len(args) == 2 {
                Ok(VList(Rc::new(array::get(args, 0)), Rc::new(array::get(args, 1))))
            } else {
                Err(InvalidArguments(b"cons requires exactly two arguments".to_vec()))
            }
        }
        VPlus => match array::all(args, fun(|val: Value| matches!(val, VNumber(_)))) {
            true => Ok(VNumber(array::foldl(
                args,
                0,
                fun(|(acc, val): (i64, Value)| match val {
                    VNumber(n) => acc.wrapping_add(n),
                    _ => acc,
                }),
            ))),
            false => Err(TypeError(b"plus requires numeric arguments".to_vec())),
        },
        VNull => {
            if array::len(args) == 1 {
                match array::get(args, 0) {
                    VList(_, _) => Ok(VFalse),
                    VListNil => Ok(VTrue),
                    _ => Ok(VFalse),
                }
            } else {
                Err(InvalidArguments(b"null? requires exactly one argument".to_vec()))
            }
        }
        VLambda(closure_env, params, body) => {
            if array::len(args) == array::len(&params) {
                let zip_pairs = array::zip(&params, args);
                let new_env = array::foldl(
                    &zip_pairs,
                    (*closure_env).clone(),
                    fun(|(env2, pair): (Env, (Vec<u8>, Value))| match pair {
                        (name, value) => hashmap::insert(env2, name, value),
                    }),
                );
                eval(&new_env, &body)
            } else {
                Err(InvalidArguments(b"Wrong number of arguments".to_vec()))
            }
        }
        _ => Err(TypeError(array::concat(
            b"First item in application must be a function, got ".to_vec(),
            &value_to_string(fn_),
        ))),
    }
}

fn read_lines(count: i64, acc: Vec<u8>) -> Vec<u8> {
    let (mut count, mut acc) = (count, acc);
    while count > 0 {
        let line = input();
        acc = array::concat(acc, &array::concat(line, b"\n"));
        count -= 1;
    }
    acc
}

fn run_program(inn: &[u8]) -> Vec<u8> {
    let tokens = tokenize(inn.to_vec());
    let parsed = parse_expr(&tokens, 0);
    match parsed {
        Err(e) => match e {
            UnexpectedToken => b"Parse error: Unexpected token".to_vec(),
            InvalidToken => b"Parse error: Invalid token".to_vec(),
            UnexpectedEndOfInput => b"Parse error: Unexpected end of input".to_vec(),
            InvalidSyntax(msg) => array::concat(b"Parse error: Invalid syntax - ".to_vec(), &msg),
        },
        Ok((expr, _)) => {
            let evaled = eval(&hashmap::string_hashmap(), &expr);
            match evaled {
                Err(e) => match e {
                    UndefinedVariable(name) => array::concat(b"Undefined variable: ".to_vec(), &name),
                    TypeError(msg) => array::concat(b"Type error: ".to_vec(), &msg),
                    InvalidArguments(msg) => array::concat(b"Invalid arguments: ".to_vec(), &msg),
                    InvalidExpression(msg) => array::concat(b"Invalid expression: ".to_vec(), &msg),
                },
                Ok(value) => value_to_string(value),
            }
        }
    }
}

fn main() {
    match string_to_nat(&input()) {
        Some(iters) => {
            let inn = read_lines(1000, Vec::new());
            match repeat(iters, fun(move |()| run_program(&inn))) {
                Some(data) => writeln(&data),
                None => (),
            }
        }
        None => writeln(b"Please enter an iteration count"),
    }
}
