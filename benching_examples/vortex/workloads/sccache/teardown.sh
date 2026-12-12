#!/usr/bin/env bash
# sccache teardown - tldr pages/common/sccache.md (tldr-pages be92b292, 4 examples). Placeholders and skips: ../REVIEW.md
APP=sccache; . "$(dirname "${BASH_SOURCE[0]}")/../common/lib.sh"
. "$(dirname "${BASH_SOURCE[0]}")/../common/sccache_env.sh"
[ -n "${BIN:-}" ] && "$BIN" --stop-server >/dev/null 2>&1
exit 0
