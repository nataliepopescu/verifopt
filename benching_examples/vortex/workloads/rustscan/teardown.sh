#!/usr/bin/env bash
# rustscan teardown - tldr pages/common/rustscan.md (tldr-pages be92b292, 8 examples). Placeholders and skips: ../REVIEW.md
APP=rustscan; . "$(dirname "${BASH_SOURCE[0]}")/../common/lib.sh"
stop_http
