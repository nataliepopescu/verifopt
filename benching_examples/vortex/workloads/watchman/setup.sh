#!/usr/bin/env bash
# watchman setup - tldr pages/common/watchman.md (tldr-pages be92b292, 8 examples). Placeholders and skips: ../REVIEW.md
APP=watchman; . "$(dirname "${BASH_SOURCE[0]}")/../common/lib.sh"
prepare_app
. "$(dirname "${BASH_SOURCE[0]}")/../common/watchman_env.sh"
mkdir -p "$A/state"
printf '{"min_acceptable_nice_value": 19}\n' >"$WATCHMAN_CONFIG_FILE"
