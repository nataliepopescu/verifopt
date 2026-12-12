#!/usr/bin/env bash
# py-spy run - tldr pages/common/py-spy.md (tldr-pages be92b292, 4 examples). Placeholders and skips: ../REVIEW.md
APP=py-spy; . "$(dirname "${BASH_SOURCE[0]}")/../common/lib.sh"
: "${BIN:?}"; reset_out
export PID="$(cat "$A/target.pid")" CWD=$O
# live views (top) need a terminal on stdin (TTYIN=1); views / recording run until stopped:
# SIGINT after 5 s (rule L)
TTYIN=1 TMO=5 SIG=INT ex 1 'x top --pid "$PID"'
TTYIN=1 ex 2 'x top -- python3 "$F/py_project/busy.py"'
TMO=5 SIG=INT ex 3 'x record --output "$O/profile.svg" --pid "$PID"'
ex 4 'x dump --pid "$PID"'
