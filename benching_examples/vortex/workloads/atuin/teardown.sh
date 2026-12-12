#!/usr/bin/env bash
# atuin teardown - tldr pages/common/atuin.md (tldr-pages be92b292, 6 examples). Placeholders and skips: ../REVIEW.md
APP=atuin; . "$(dirname "${BASH_SOURCE[0]}")/../common/lib.sh"
# atuin >= 18.1x: `atuin server start` runs atuin-server as a child process, which outlives
# stop_bg (it kills only the started pid): stop the children first (Dec 10, vortex pipeline)
[ -f "$A/server.pid" ] && pkill -P "$(cat "$A/server.pid")" 2>/dev/null
stop_bg "$A/server.pid"
