#!/usr/bin/env bash
# delta run - tldr pages/common/delta.md (tldr-pages be92b292, 7 examples). Placeholders and skips: ../REVIEW.md
APP=delta; . "$(dirname "${BASH_SOURCE[0]}")/../common/lib.sh"
: "${BIN:?}"; reset_out
export D1=$F/diff/old.rs D2=$F/diff/new.rs
ex 1 'x "$D1" "$D2"'
ex 2 'x --line-numbers "$D1" "$D2"'
ex 3 'x --side-by-side "$D1" "$D2"'
ex 4 'x --no-gitconfig "$D1" "$D2"'
ex 5 'x --hyperlinks "$D1" "$D2"'
ex 6 'x --show-config'
ex 7 'x --list-languages'
