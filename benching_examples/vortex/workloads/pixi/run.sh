#!/usr/bin/env bash
# pixi run - tldr pages/common/pixi.md (tldr-pages be92b292, 7 examples). Placeholders and skips: ../REVIEW.md
APP=pixi; . "$(dirname "${BASH_SOURCE[0]}")/../common/lib.sh"
: "${BIN:?}"; reset_out
CWD=$O ex 1 'x init "$O/project"'
export CWD=$A/proj TMO=300
ex 2 'x add "zlib==1.3.1" "bzip2==1.0.8"'
# interactive shell session: the user types `exit` after 2 s (rule K)
KEYS='exit\r' ex 3 'x shell'
ex 4 'x run hello'
ex 5 'x task list'
ex 6 'x clean'
ex 7 'x init --help'
