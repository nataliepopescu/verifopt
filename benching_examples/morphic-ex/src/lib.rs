//! Rust ports of the Morphic benchmarks
//! (https://github.com/morphic-lang/morphic, `samples/`, commit da679c4; MIT,
//! see LICENSE-MORPHIC) and the parts of Morphic's library they use.
//!
//! Each `src/bin/bench_<name>.rs` is a port of `samples/bench_<name>.mor`;
//! the modules here port `samples/lib/` (`core/*.mor`, `parse.mor`,
//! `trie.mor`, `hashmap.mor`, `bench_common.mor`, `test.mor`). The ports
//! keep Morphic's structure - the same functions, data types and
//! higher-order calls - so that function values stay function values:
//!
//! - A function value (`a -> b`, a lambda, a named function passed as an
//!   argument, a closure held in a data type) is a [`Fun`]:
//!   `Rc<dyn Fn(A) -> B>`, made with [`fun`]. Morphic's lambda-set
//!   specialization turns these into static calls; here they are dynamic
//!   calls. `() -> a` is `Fun<(), A>`, `(a, b) -> c` is `Fun<(A, B), C>`,
//!   `proc a -> ()` is `Fun<A, ()>`.
//! - `I64` is `i64`, `U8` `u8`, `F64` `f64`, `Bool` `bool`. Integer
//!   arithmetic wraps, as in Morphic (`wrapping_*` where it can overflow).
//! - `Array a` is `Vec<A>`, passed by value where Morphic updates it (Morphic
//!   updates arrays in place when the old value is dead, as moving a `Vec`
//!   does) and by reference where it only reads it; a value Morphic keeps
//!   using after passing it on is cloned. `Array U8` strings are `Vec<u8>`.
//! - Recursive data types use `Rc` for their recursive fields (Morphic
//!   values are immutable and shared).
//! - A tail-recursive loop may be a Rust loop; other recursion stays
//!   recursion.
//! - `do input()` is [`core::io::input`] (one line, without its newline),
//!   `do output(s)` is [`core::io::output`].

use std::rc::Rc;

pub mod bench_common;
pub mod core;
pub mod hashmap;
pub mod parse;
pub mod test;
pub mod trie;

/// A Morphic function value.
pub type Fun<A, B> = Rc<dyn Fn(A) -> B>;

/// Makes a [`Fun`] from a closure or a named function.
pub fn fun<A, B>(f: impl Fn(A) -> B + 'static) -> Fun<A, B> {
    Rc::new(f)
}
