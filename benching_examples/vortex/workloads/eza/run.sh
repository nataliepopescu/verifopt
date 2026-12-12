#!/usr/bin/env bash
# eza run - tldr pages/common/eza.md (tldr-pages be92b292, 8 examples). Placeholders and skips: ../REVIEW.md
APP=eza; . "$(dirname "${BASH_SOURCE[0]}")/../common/lib.sh"
: "${BIN:?}"; reset_out
export CWD=$F/tree
ex 1 'x --oneline'
ex 2 'x --all'
ex 3 'x --all --long'
ex 4 'x --reverse --sort size'
ex 5 'x --long --tree --level 3'
ex 6 'x --long --sort modified'
ex 7 'x --long --header --icons --git'
ex 8 'x --git-ignore'
