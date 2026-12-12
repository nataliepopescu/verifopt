#!/usr/bin/env bash
# lsd run - tldr pages/common/lsd.md (tldr-pages be92b292, 8 examples). Placeholders and skips: ../REVIEW.md
APP=lsd; . "$(dirname "${BASH_SOURCE[0]}")/../common/lib.sh"
: "${BIN:?}"; reset_out
export CWD=$F/tree
ex 1 'x --oneline'
ex 2 'x --all'
ex 3 'x --classify'
ex 4 'x --long --human-readable --all'
ex 5 'x --long --sizesort'
ex 6 'x --long --timesort --reverse'
ex 7 'x --directory-only */'
ex 8 'x --tree --directory-only'
