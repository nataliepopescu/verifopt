#!/usr/bin/env bash
# py-spy teardown - tldr pages/common/py-spy.md (tldr-pages be92b292, 4 examples). Placeholders and skips: ../REVIEW.md
APP=py-spy; . "$(dirname "${BASH_SOURCE[0]}")/../common/lib.sh"
stop_bg "$A/target.pid"
