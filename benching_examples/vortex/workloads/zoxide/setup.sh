#!/usr/bin/env bash
# zoxide setup - tldr pages/common/zoxide.md (tldr-pages be92b292, 6 examples). Placeholders and skips: ../REVIEW.md
APP=zoxide; . "$(dirname "${BASH_SOURCE[0]}")/../common/lib.sh"
: "${BIN:?}"
prepare_app
# database: every directory of the tree, visited once (deterministic order)
find "$F/tree" -path "$F/tree/.git" -prune -o -type d -print | sort | while read -r d; do "$BIN" add "$d"; done
