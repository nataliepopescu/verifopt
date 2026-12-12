#!/usr/bin/env bash
# git-cliff setup - tldr pages/common/git-cliff.md (tldr-pages be92b292, 5 examples). Placeholders and skips: ../REVIEW.md
APP=git-cliff; . "$(dirname "${BASH_SOURCE[0]}")/../common/lib.sh"
prepare_app
copy_fixture tree "$A/repo"
