#!/usr/bin/env bash
# uv run - tldr pages/common/uv.md (tldr-pages be92b292, 8 examples). Placeholders and skips: ../REVIEW.md
APP=uv; . "$(dirname "${BASH_SOURCE[0]}")/../common/lib.sh"
: "${BIN:?}"; reset_out
. "$(dirname "${BASH_SOURCE[0]}")/../common/uv_env.sh"
CWD=$O/here ex 1 'x init'
CWD=$O ex 2 'x init "$O/directory"'
export CWD=$A/proj TMO=300
ex 3 'x add "six==1.17.0"'
ex 4 'x remove six'
ex 5 'x run busy.py'
ex 6 'x sync'
ex 7 'x lock'
ex 8 'x build'
