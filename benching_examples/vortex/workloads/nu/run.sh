#!/usr/bin/env bash
# nu run - tldr pages/common/nu.md (tldr-pages be92b292, 4 examples). Placeholders and skips: ../REVIEW.md
APP=nu; . "$(dirname "${BASH_SOURCE[0]}")/../common/lib.sh"
: "${BIN:?}"; reset_out
export CWD=$F/tree
# interactive shell session: the user types `exit` after 2 s (rule K)
KEYS='exit\r' ex 1 'x'
ex 2 'x --commands "echo '"'"'nu is executed'"'"'"'
ex 3 'x "$F/nu/script.nu"'
ex 4 'x --log-level error "$F/nu/script.nu"'
