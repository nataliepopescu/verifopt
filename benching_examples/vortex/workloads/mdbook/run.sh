#!/usr/bin/env bash
# mdbook run - tldr pages/linux/mdbook.md (tldr-pages be92b292, 5 examples). Placeholders and skips: ../REVIEW.md
APP=mdbook; . "$(dirname "${BASH_SOURCE[0]}")/../common/lib.sh"
: "${BIN:?}"; reset_out
# 1: "the current directory" = a fresh empty directory; prompts get EOF -> defaults (rule K)
CWD=$O/here ex 1 'x init'
ex 2 'x init "$O/directory"'
export CWD=$A/book
ex 3 'x clean'
# long-running (serve on 127.0.0.1:3000, watch): a chapter is touched after 3 s so the
# rebuild-on-change path runs, then SIGINT at 8 s (rule L)
TMO=8 SIG=INT ex 4 '(sleep 3; touch src/chapter_1.md) & x serve'
TMO=8 SIG=INT ex 5 '(sleep 3; touch src/chapter_1.md) & x watch'
