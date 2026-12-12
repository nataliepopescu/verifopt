#!/usr/bin/env bash
# bear run - tldr pages/common/bear.md (tldr-pages be92b292, 5 examples). Placeholders and skips: ../REVIEW.md
APP=bear; . "$(dirname "${BASH_SOURCE[0]}")/../common/lib.sh"
: "${BIN:?}"; reset_out
rm -f "$A/c/compile_commands.json"
export CWD=$A/c
# {{make}} -> `make -B` (per-app override: an up-to-date tree compiles nothing to record)
ex 1 'x -- make -B'
ex 2 'x --output "$O/compile_commands.json" -- make -B'
ex 3 'x --append -- make -B'
ex 4 'x --verbose -- make -B'
ex 5 'x --force-preload -- make -B'
