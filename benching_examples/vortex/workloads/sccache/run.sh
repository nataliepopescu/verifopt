#!/usr/bin/env bash
# sccache run - tldr pages/common/sccache.md (tldr-pages be92b292, 4 examples). Placeholders and skips: ../REVIEW.md
APP=sccache; . "$(dirname "${BASH_SOURCE[0]}")/../common/lib.sh"
: "${BIN:?}"; reset_out
. "$(dirname "${BASH_SOURCE[0]}")/../common/sccache_env.sh"
export CWD=$O
ex 1 'x --show-stats'
ex 2 'x gcc "$F/c_project/main.c"'
# foreground server: runs until stopped -> stopped by SIGINT after 5 s (rule L)
TMO=5 SIG=INT ex 3 'x --stop-server; SCCACHE_LOG=trace SCCACHE_START_SERVER=1 SCCACHE_NO_DAEMON=1 x'
ex 4 'x --dist-status'
