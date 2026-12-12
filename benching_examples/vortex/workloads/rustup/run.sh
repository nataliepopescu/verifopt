#!/usr/bin/env bash
# rustup run - tldr pages/common/rustup.md (tldr-pages be92b292, 7 examples). Placeholders and skips: ../REVIEW.md
APP=rustup; . "$(dirname "${BASH_SOURCE[0]}")/../common/lib.sh"
: "${BIN:?}"; reset_out
. "$(dirname "${BASH_SOURCE[0]}")/../common/rustup_env.sh"
export CWD=$A/proj N=$RUSTUP_TOOLCHAIN_PIN
TMO=900 ex 1 'x install "$N"'
ex 2 'x default "$N"'
ex 3 'x override set "$N"'
TMO=300 ex 4 'x update'
ex 5 'x show'
TMO=300 ex 6 'x run "$N" cargo build'
ex 7 'x doc'                    # opens a browser: stub (rule E)
