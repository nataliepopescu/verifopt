#!/usr/bin/env bash
# mdbook setup - tldr pages/linux/mdbook.md (tldr-pages be92b292, 5 examples). Placeholders and skips: ../REVIEW.md
APP=mdbook; . "$(dirname "${BASH_SOURCE[0]}")/../common/lib.sh"
prepare_app
copy_fixture book "$A/book"
