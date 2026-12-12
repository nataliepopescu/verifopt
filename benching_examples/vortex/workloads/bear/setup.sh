#!/usr/bin/env bash
# bear setup - tldr pages/common/bear.md (tldr-pages be92b292, 5 examples). Placeholders and skips: ../REVIEW.md
APP=bear; . "$(dirname "${BASH_SOURCE[0]}")/../common/lib.sh"
prepare_app
copy_fixture c_project "$A/c"
