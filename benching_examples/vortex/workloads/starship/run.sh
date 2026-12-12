#!/usr/bin/env bash
# starship run - tldr pages/common/starship.md (tldr-pages be92b292, 8 examples). Placeholders and skips: ../REVIEW.md
APP=starship; . "$(dirname "${BASH_SOURCE[0]}")/../common/lib.sh"
: "${BIN:?}"; reset_out
export CWD=$F/tree STARSHIP_SHELL=bash
ex 1 'x init bash'
ex 2 'x explain'
ex 3 'x print-config'
ex 4 'x module --list'
ex 5 'x config'                 # EDITOR=true (rule E)
ex 6 'x bug-report'             # opens a browser: stub that prints the URL (rule E)
ex 7 'x completions bash'
ex 8 'x init --help'
