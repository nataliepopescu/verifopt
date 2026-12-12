#!/usr/bin/env bash
# watchman run - tldr pages/common/watchman.md (tldr-pages be92b292, 8 examples). Placeholders and skips: ../REVIEW.md
APP=watchman; . "$(dirname "${BASH_SOURCE[0]}")/../common/lib.sh"
: "${BIN:?}"; reset_out
. "$(dirname "${BASH_SOURCE[0]}")/../common/watchman_env.sh"
# per-app override: every call names the daemon's socket/state/log inside $A ($WMO)
export WMO="--sockname=$A/state/sock --statefile=$A/state/state --logfile=$A/state/log --pidfile=$A/state/pid"
export D=$F/tree
ex 1 'x $WMO watch-project "$D"'
# {{pattern}} is a filename glob here -> the generic glob *.c (per-app override)
ex 2 'x $WMO -- trigger "$D" vortex-trigger "*.c" -- ls'
ex 3 'x $WMO watch-list'
ex 4 'x $WMO watch-del "$D"'
ex 5 'x $WMO watch-del-all'
ex 6 'x $WMO trigger-list "$D"'
ex 7 'x $WMO trigger-del "$D" vortex-trigger'
ex 8 'x $WMO shutdown-server'
