#!/usr/bin/env bash
# rustup setup - tldr pages/common/rustup.md (tldr-pages be92b292, 7 examples). Placeholders and skips: ../REVIEW.md
APP=rustup; . "$(dirname "${BASH_SOURCE[0]}")/../common/lib.sh"
: "${BIN:?}"
prepare_app
. "$(dirname "${BASH_SOURCE[0]}")/../common/rustup_env.sh"
mkdir -p "$RUSTUP_HOME" "$CARGO_HOME"
"$BIN" set profile minimal
"$BIN" set auto-self-update disable
copy_fixture rust_project "$A/proj"
