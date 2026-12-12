#!/usr/bin/env bash
# jj run - tldr pages/common/jj.md (tldr-pages be92b292, 8 examples). Placeholders and skips: ../REVIEW.md
APP=jj; . "$(dirname "${BASH_SOURCE[0]}")/../common/lib.sh"
: "${BIN:?}"; reset_out
. "$(dirname "${BASH_SOURCE[0]}")/../common/jj_env.sh"
export CWD=$A/repo
ex 1 'x describe --message "vortex message" --revision "main|feature"'
ex 2 'x new main'
ex 3 'x new main feature'
ex 4 'x edit main'
ex 5 'x undo'
# {{subcommand}} after --ignore-working-copy / --at-operation -> log (per-app override)
ex 6 'x --ignore-working-copy log'
ex 7 'x --at-operation @- log'
ex 8 'x help describe'
