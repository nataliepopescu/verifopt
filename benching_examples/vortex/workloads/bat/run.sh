#!/usr/bin/env bash
# bat run - tldr pages/common/bat.md (tldr-pages be92b292, 8 examples). Placeholders and skips: ../REVIEW.md
APP=bat; . "$(dirname "${BASH_SOURCE[0]}")/../common/lib.sh"
: "${BIN:?}"; reset_out
export CWD=$F/tree
ex 1 'x "$F/tree/rust/iter/mod.rs" "$F/tree/linux/lib/sort.c"'
ex 2 'x "$F/tree/rust/iter/mod.rs" "$F/tree/linux/lib/sort.c" >"$O/target_file"'
ex 3 'x --style plain --pager never "$F/tree/docs/process.txt"'
ex 4 'x --highlight-line 10 "$F/tree/docs/process.txt"'
ex 5 'x --show-all "$F/tree/docs/process.txt"'
ex 6 'x --number "$F/tree/docs/process.txt"'
ex 7 'x --language json "$F/json/data.json"'
ex 8 'x --list-languages'
