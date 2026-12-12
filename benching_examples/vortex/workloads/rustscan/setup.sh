#!/usr/bin/env bash
# rustscan setup - tldr pages/common/rustscan.md (tldr-pages be92b292, 8 examples). Placeholders and skips: ../REVIEW.md
APP=rustscan; . "$(dirname "${BASH_SOURCE[0]}")/../common/lib.sh"
prepare_app
start_http      # one open port on 127.0.0.1
