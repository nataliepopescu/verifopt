#!/usr/bin/env bash
# zoxide run - tldr pages/common/zoxide.md (tldr-pages be92b292, 6 examples). Placeholders and skips: ../REVIEW.md
APP=zoxide; . "$(dirname "${BASH_SOURCE[0]}")/../common/lib.sh"
: "${BIN:?}"; reset_out
export CWD=$F/tree
# `string`, `string1 string2` are stand-ins (per-app override): -> sort / rust sort
ex 1 'x query sort'
ex 2 'x query rust sort'
# 3 SKIPPED: query --interactive - interactive picker (fzf)
ex 4 'x add "$F/tree"'
ex 5 'x remove "$F/tree"'
ex 6 'x init bash'
