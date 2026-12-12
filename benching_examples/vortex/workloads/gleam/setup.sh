#!/usr/bin/env bash
# gleam setup - tldr pages/common/gleam.md (tldr-pages be92b292, 8 examples). Placeholders and skips: ../REVIEW.md
APP=gleam; . "$(dirname "${BASH_SOURCE[0]}")/../common/lib.sh"
: "${BIN:?}"
prepare_app
. "$(dirname "${BASH_SOURCE[0]}")/../common/gleam_env.sh"
# the project examples 2-8 work on: `gleam new` + exact dependency pins
( cd "$A" && "$BIN" new proj >/dev/null )
sed -i -E "s/^gleam_stdlib = .*/gleam_stdlib = \"== $GLEAM_STDLIB_VERSION\"/; s/^gleeunit = .*/gleeunit = \"== $GLEEUNIT_VERSION\"/" "$A/proj/gleam.toml"
