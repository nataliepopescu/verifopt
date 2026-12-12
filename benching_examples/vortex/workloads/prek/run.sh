#!/usr/bin/env bash
# prek run - tldr pages/common/prek.md (tldr-pages be92b292, 5 examples). Placeholders and skips: ../REVIEW.md
APP=prek; . "$(dirname "${BASH_SOURCE[0]}")/../common/lib.sh"
: "${BIN:?}"; reset_out
export CWD=$A/repo
ex 1 'x install'
ex 2 'x run'
ex 3 'x run --all-files'
ex 4 'x cache clean'
ex 5 'x auto-update'
