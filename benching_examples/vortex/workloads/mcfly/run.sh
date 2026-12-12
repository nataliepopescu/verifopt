#!/usr/bin/env bash
# mcfly run - tldr pages/common/mcfly.md (tldr-pages be92b292, 6 examples). Placeholders and skips: ../REVIEW.md
APP=mcfly; . "$(dirname "${BASH_SOURCE[0]}")/../common/lib.sh"
: "${BIN:?}"; reset_out
export MCFLY_HISTORY=$HOME/.bash_history MCFLY_SESSION_ID=vortex
ex 1 'x init bash'
# 2 SKIPPED: search - interactive TUI picker, no non-interactive mode
ex 3 'x add "ls"'
ex 4 'x move "$F/tree" "$O/new_directory"'
# trains until interrupted (developer tool, endless training loop): SIGINT after 10 s (rule L)
TMO=10 SIG=INT ex 5 'x train'
ex 6 'x help init'
