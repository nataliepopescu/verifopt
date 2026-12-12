#!/usr/bin/env bash
# uv setup - tldr pages/common/uv.md (tldr-pages be92b292, 8 examples). Placeholders and skips: ../REVIEW.md
APP=uv; . "$(dirname "${BASH_SOURCE[0]}")/../common/lib.sh"
prepare_app
copy_fixture py_project "$A/proj"
