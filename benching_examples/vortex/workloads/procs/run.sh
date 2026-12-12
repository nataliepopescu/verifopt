#!/usr/bin/env bash
# procs run - tldr pages/common/procs.md (tldr-pages be92b292, 6 examples). Placeholders and skips: ../REVIEW.md
APP=procs; . "$(dirname "${BASH_SOURCE[0]}")/../common/lib.sh"
: "${BIN:?}"; reset_out
ex 1 'x'
ex 2 'x --tree'
ex 3 'x zsh'
ex 4 'x --sorta cpu'
ex 5 'x --or PID 41 firefox'
ex 6 'x --and 41 zsh'
