#!/usr/bin/env bash
# gleam run - tldr pages/common/gleam.md (tldr-pages be92b292, 8 examples). Placeholders and skips: ../REVIEW.md
APP=gleam; . "$(dirname "${BASH_SOURCE[0]}")/../common/lib.sh"
: "${BIN:?}"; reset_out
. "$(dirname "${BASH_SOURCE[0]}")/../common/gleam_env.sh"
CWD=$O ex 1 'x new vortex_app'
export CWD=$A/proj TMO=300
ex 2 'x run'
ex 3 'x build'
ex 4 'x run --target javascript --runtime nodejs'
ex 5 'x add "gleam_json@$GLEAM_JSON_VERSION"'
ex 6 'x test'
ex 7 'x format'
ex 8 'x check'
