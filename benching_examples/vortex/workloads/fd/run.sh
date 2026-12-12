#!/usr/bin/env bash
# fd run - tldr pages/common/fd.md (tldr-pages be92b292, 8 examples). Placeholders and skips: ../REVIEW.md
APP=fd; . "$(dirname "${BASH_SOURCE[0]}")/../common/lib.sh"
: "${BIN:?}"; reset_out
export CWD=$F/tree
ex 1 'x "sort"'
ex 2 'x "sort" "$F/tree"'
ex 3 'x --extension txt'
ex 4 'x "sort" --type directory'
ex 5 'x "sort" --hidden --no-ignore'
ex 6 'x "sort" --exclude "*.c"'
ex 7 'x "sort" --exec ls'
ex 8 'x "sort" --max-depth 1'
