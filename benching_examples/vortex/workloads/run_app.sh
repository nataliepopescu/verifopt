#!/usr/bin/env bash
# run_app.sh APP: setup.sh, run.sh, teardown.sh of one app, in that order.
# Environment: WORK (fixtures.sh WORK must have run), BIN (the program), WRAP (optional prefix).
# Prints the app's status file ("N RC" per example) at the end.
set -u
APP=${1:?usage: run_app.sh APP}
D=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/$APP
: "${WORK:?}" "${BIN:?}"
bash "$D/setup.sh" || echo "[$APP] setup.sh failed (rc $?)" >&2
bash "$D/run.sh"
[ -f "$D/teardown.sh" ] && bash "$D/teardown.sh"
echo "[$APP] status: $(tr '\n' ' ' <"$WORK/$APP.status" 2>/dev/null)"
