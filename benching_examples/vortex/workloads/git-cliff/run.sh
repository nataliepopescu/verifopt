#!/usr/bin/env bash
# git-cliff run - tldr pages/common/git-cliff.md (tldr-pages be92b292, 5 examples). Placeholders and skips: ../REVIEW.md
APP=git-cliff; . "$(dirname "${BASH_SOURCE[0]}")/../common/lib.sh"
: "${BIN:?}"; reset_out
# `git cliff` = git running git-cliff: the binary is called directly
export CWD=$A/repo
rm -f "$A/repo/cliff.toml"
ex 1 'x >"$O/CHANGELOG.md"'
ex 2 'x --latest'
# the description's prerequisite (check out a tag) is done with git, then undone
ex 3 'git checkout -q v0.2.0 && { x --current; r=$?; git checkout -q main; exit $r; }'
ex 4 'x --unreleased'
ex 5 'x --init'
