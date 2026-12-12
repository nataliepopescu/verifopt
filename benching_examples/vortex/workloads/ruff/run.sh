#!/usr/bin/env bash
# ruff run - tldr pages/common/ruff.md -> ruff-check.md, ruff-format.md (tldr-pages be92b292, 10 examples). Placeholders and skips: ../REVIEW.md
APP=ruff; . "$(dirname "${BASH_SOURCE[0]}")/../common/lib.sh"
: "${BIN:?}"; reset_out
# ruff.md's two examples are `tldr ruff check` / `tldr ruff format`: the examples of those
# two pages run instead (rule R), check.md as 1-7, format.md as 8-10.
export CWD=$A/proj
export P1=src/vortex_demo/spdxcheck.py P2=src/vortex_demo/checkkconfigsymbols.py
ex 1 'x check "$P1" "$P2"'
ex 2 'x check --fix'
TMO=5 SIG=INT ex 3 '(sleep 2; touch "$P1") & x check --watch'
ex 4 'x check --select ALL'
ex 5 'x check --extend-select E501,F401'
ex 6 'x check --ignore E501,F401'
ex 7 'x check --select F401 --add-noqa'
ex 8 'x format "$P1" "$P2"'
ex 9 'x format --check'
ex 10 'x format --diff'
