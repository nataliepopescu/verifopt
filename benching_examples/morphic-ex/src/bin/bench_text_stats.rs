//! Port of samples/bench_text_stats.mor (Morphic, da679c4).

use morphic_ex::bench_common::repeat;
use morphic_ex::core::io::{input, writeln};
use morphic_ex::core::string::{self, i64_to_string, string_to_nat};
use morphic_ex::core::{array, iter};
use morphic_ex::fun;

/// Morphic's `type String { String(Array U8) }` (shadows std's `String`).
#[derive(Clone)]
struct String(Vec<u8>);

// Split on non-letters.
fn get_words(x: String) -> Vec<String> {
    let String(bytes) = x;
    get_words_rec(&bytes, 0, Vec::new(), Vec::new())
}

fn get_words_rec(x: &[u8], index: i64, acc: Vec<String>, current_word: Vec<u8>) -> Vec<String> {
    let (mut index, mut acc, mut current_word) = (index, acc, current_word);
    loop {
        if index == array::len(x) {
            return if array::len(&current_word) > 0 { array::push(acc, String(current_word)) } else { acc };
        }
        let char = array::get(x, index);
        if (65..=90).contains(&char) || (97..=122).contains(&char) {
            // Character is A-Z or a-z, add to current word
            current_word = array::push(current_word, char);
        } else if array::len(&current_word) > 0 {
            // Non-letter character, start new word if current_word has content
            acc = array::push(acc, String(current_word));
            current_word = Vec::new();
        } else {
            current_word = Vec::new();
        }
        index += 1;
    }
}

fn start_text() -> Vec<u8> {
    string::concat(
        b"*** START OF THE PROJECT GUTENBERG EBOOK THE COMPLETE WORKS OF WILLIAM SHAKESPEARE ***".to_vec(),
        b"\r",
    )
}

fn end_text() -> Vec<u8> {
    string::concat(
        b"*** END OF THE PROJECT GUTENBERG EBOOK THE COMPLETE WORKS OF WILLIAM SHAKESPEARE ***".to_vec(),
        b"\r",
    )
}

fn read_preamble() {
    loop {
        let next_line = input();
        if string::equal(&next_line, &start_text()) {
            return;
        }
    }
}

fn read_text() -> String {
    read_preamble();
    String(read_text_rec(Vec::new()))
}

fn read_text_rec(acc: Vec<u8>) -> Vec<u8> {
    let mut acc = acc;
    loop {
        let next_line = input();
        if string::equal(&next_line, &end_text()) {
            return acc;
        }
        acc = string::concat(string::concat(acc, b"\n"), &next_line);
    }
}

fn compute_stats(words: &[String]) -> Vec<String> {
    let x_romeo_upper = b"ROMEO".to_vec();
    let x_romeo = b"Romeo".to_vec();
    let romeo_foldl_fn = fun(move |(count, String(word)): (i64, String)| {
        if string::equal(&word, &x_romeo_upper) || string::equal(&word, &x_romeo) {
            count.wrapping_add(1)
        } else {
            count
        }
    });
    let romeo_count = array::foldl(words, 0, romeo_foldl_fn);
    vec![String(i64_to_string(romeo_count))]
}

fn main() {
    match string_to_nat(&input()) {
        Some(iters) => {
            let text = read_text();
            let words = get_words(text);
            match repeat(iters, fun(move |()| compute_stats(&words))) {
                Some(data) => iter::for_each(iter::items(data), fun(|String(count)| writeln(&count))),
                None => {}
            }
        }
        None => writeln(b"Please enter an iteration count"),
    }
}
