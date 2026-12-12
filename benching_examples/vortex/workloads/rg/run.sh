#!/usr/bin/env bash
# rg run - tldr pages/common/rg.md (tldr-pages be92b292, 8 examples). Placeholders and skips: ../REVIEW.md
APP=rg; . "$(dirname "${BASH_SOURCE[0]}")/../common/lib.sh"
: "${BIN:?}"; reset_out
export CWD=$F/tree
ex 1 'x sort'
ex 2 'x sort "$F/tree/docs/process.txt"'
ex 3 'x --fixed-strings -- "sort("'
ex 4 'x --hidden --no-ignore sort'
ex 5 'x sort --glob "*.c"'
ex 6 'x --files | x --passthru sort'
ex 7 'x --files-with-matches sort'
ex 8 'x --invert-match sort'
