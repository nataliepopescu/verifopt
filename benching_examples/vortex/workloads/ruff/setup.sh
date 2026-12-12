#!/usr/bin/env bash
# ruff setup - tldr pages/common/ruff.md -> ruff-check.md, ruff-format.md (tldr-pages be92b292, 10 examples). Placeholders and skips: ../REVIEW.md
APP=ruff; . "$(dirname "${BASH_SOURCE[0]}")/../common/lib.sh"
prepare_app
copy_fixture py_project "$A/proj"
