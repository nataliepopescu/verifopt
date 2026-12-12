#!/usr/bin/env bash
# hurl teardown - tldr pages/common/hurl.md (tldr-pages be92b292, 6 examples). Placeholders and skips: ../REVIEW.md
APP=hurl; . "$(dirname "${BASH_SOURCE[0]}")/../common/lib.sh"
stop_http
