//! Port of samples/bench_words_trie.mor (Morphic, da679c4).

use std::rc::Rc;
use morphic_ex::bench_common::repeat;
use morphic_ex::core::io::{input, writeln};
use morphic_ex::core::string::{self, string_to_nat};
use morphic_ex::core::{array, iter, option};
use morphic_ex::fun;
use morphic_ex::trie;

fn read_words_rec(words: Vec<Vec<u8>>) -> Vec<Vec<u8>> {
    let mut words = words;
    loop {
        let line = input();
        if array::len(&line) == 0 {
            return words;
        }
        words = array::push(words, line);
    }
}

fn read_words() -> Vec<Vec<u8>> {
    read_words_rec(Vec::new())
}

fn count_words(tokens: &Rc<Vec<Vec<u8>>>, queries: &Rc<Vec<Vec<u8>>>) -> Vec<i64> {
    let counts = iter::foldl(
        iter::items(tokens.clone()),
        trie::nybbles_trie(),
        fun(|(trie, token): (trie::Trie<Vec<u8>, i64>, Vec<u8>)| {
            trie::update(trie, token, fun(|count: Option<i64>| Some(option::or_default(count, 0).wrapping_add(1))))
        }),
    );
    array::from_iter_with_capacity(
        iter::map(
            iter::items(queries.clone()),
            fun(move |query: Vec<u8>| option::or_default(trie::get(&counts, query), 0)),
        ),
        array::len(queries),
    )
}

fn main() {
    match string_to_nat(&input()) {
        Some(iters) => {
            let tokens = Rc::new(read_words());
            let queries = Rc::new(read_words());
            match repeat(iters, fun(move |()| count_words(&tokens, &queries))) {
                Some(query_counts) => iter::for_each(
                    iter::items(query_counts),
                    fun(|count: i64| writeln(&string::i64_to_string(count))),
                ),
                None => {}
            }
        }
        None => writeln(b"Please enter an iteration count"),
    }
}
