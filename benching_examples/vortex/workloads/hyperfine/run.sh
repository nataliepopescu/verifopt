#!/usr/bin/env bash
# hyperfine run - tldr pages/common/hyperfine.md (tldr-pages be92b292, 6 examples). Placeholders and skips: ../REVIEW.md
APP=hyperfine; . "$(dirname "${BASH_SOURCE[0]}")/../common/lib.sh"
: "${BIN:?}"; reset_out
export CWD=$A/c TMO=240
ex 1 "x 'make'"
ex 2 "x 'make target1' 'make target2'"
ex 3 "x --min-runs 7 'make'"
ex 4 "x --warmup 5 'make'"
ex 5 "x --prepare 'make clean' 'make'"
ex 6 "x --prepare 'make clean' --parameter-scan num_threads 1 10 'make --jobs {num_threads}'"
