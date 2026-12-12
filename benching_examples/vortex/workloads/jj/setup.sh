#!/usr/bin/env bash
# jj setup - tldr pages/common/jj.md (tldr-pages be92b292, 8 examples). Placeholders and skips: ../REVIEW.md
APP=jj; . "$(dirname "${BASH_SOURCE[0]}")/../common/lib.sh"
: "${BIN:?}"
prepare_app
. "$(dirname "${BASH_SOURCE[0]}")/../common/jj_env.sh"
printf '[ui]\npaginate = "never"\neditor = "true"\n' >"$JJ_CONFIG"
copy_fixture tree "$A/repo"
( cd "$A/repo" && "$BIN" git init --colocate >/dev/null 2>&1 || "$BIN" git init >/dev/null )
