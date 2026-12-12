#!/usr/bin/env bash
# sk run - tldr pages/common/sk.md (tldr-pages be92b292, 4 examples). Placeholders and skips: ../REVIEW.md
APP=sk; . "$(dirname "${BASH_SOURCE[0]}")/../common/lib.sh"
: "${BIN:?}"; reset_out
export CWD=$F/tree
# interactive finder -> its non-interactive equivalent, filter mode (--filter QUERY; rule I):
# no query = '' (every line); --query Q = --filter Q; default input (no pipe) = sk's default
# command (`find .`), piped in since stdin is not a terminal
ex 1 'find "$F/tree" -type f | x --filter ""'
ex 2 'ps aux | x --filter ""'
ex 3 'find . | x --filter "sort"'
ex 4 'find "$F/tree" -type f | x --multi --filter "" >"$O/file"'
