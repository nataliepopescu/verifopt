#!/usr/bin/env bash
# dust run - tldr pages/common/dust.md (tldr-pages be92b292, 7 examples). Placeholders and skips: ../REVIEW.md
APP=dust; . "$(dirname "${BASH_SOURCE[0]}")/../common/lib.sh"
: "${BIN:?}"; reset_out
export CWD=$F/tree
ex 1 'x'
ex 2 'x "$F/tree/rust" "$F/tree/linux"'
ex 3 'x --number-of-lines 30'
ex 4 'x --depth 3'
ex 5 'x --reverse'
ex 6 'x --ignore-directory "$F/tree/docs/process.txt"'
ex 7 'x --no-percent-bars'
