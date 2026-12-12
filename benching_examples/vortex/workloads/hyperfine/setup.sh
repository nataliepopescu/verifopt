#!/usr/bin/env bash
# hyperfine setup - tldr pages/common/hyperfine.md (tldr-pages be92b292, 6 examples). Placeholders and skips: ../REVIEW.md
APP=hyperfine; . "$(dirname "${BASH_SOURCE[0]}")/../common/lib.sh"
prepare_app
copy_fixture c_project "$A/c"
