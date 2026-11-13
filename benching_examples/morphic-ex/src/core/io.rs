//! Morphic's `input` / `output` builtins and `core/io.mor`.

use std::io::{BufRead, Write};

/// `do input()`: one line of stdin without its newline (empty at EOF).
pub fn input() -> Vec<u8> {
    let mut line = Vec::new();
    std::io::stdin().lock().read_until(b'\n', &mut line).expect("failed reading stdin");
    if line.last() == Some(&b'\n') {
        line.pop();
    }
    line
}

/// `do output(s)`.
pub fn output(s: &[u8]) {
    std::io::stdout().lock().write_all(s).expect("failed writing stdout");
}

pub fn writeln(line: &[u8]) {
    output(line);
    output(b"\n");
}
