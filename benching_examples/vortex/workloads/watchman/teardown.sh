#!/usr/bin/env bash
# watchman teardown - tldr pages/common/watchman.md (tldr-pages be92b292, 8 examples). Placeholders and skips: ../REVIEW.md
APP=watchman; . "$(dirname "${BASH_SOURCE[0]}")/../common/lib.sh"
. "$(dirname "${BASH_SOURCE[0]}")/../common/watchman_env.sh"
[ -n "${BIN:-}" ] && "$BIN" --sockname="$A/state/sock" --no-spawn shutdown-server >/dev/null 2>&1
[ -f "$A/state/pid" ] && kill "$(cat "$A/state/pid")" 2>/dev/null
exit 0
