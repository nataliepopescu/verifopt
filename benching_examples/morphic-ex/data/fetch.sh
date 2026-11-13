#!/usr/bin/env bash
# Fetches Morphic's benchmark inputs and expected outputs (samples/sample-input,
# samples/expected-output at commit da679c4) into this directory.
set -eu
cd "$(dirname "$0")"
REV=da679c4c
BASE=https://raw.githubusercontent.com/morphic-lang/morphic
for f in sample-input/calc_exprs.txt sample-input/citm_catalog.json sample-input/lisp-interpreter.lisp \
         sample-input/shakespeare.txt sample-input/udhr.txt sample-input/udhr_queries.txt \
         sample-input/unify_problems.txt sample-input/unify_problems_short.txt \
         sample-input/word_count_doc_tiny.txt sample-input/word_count_queries_tiny.txt \
         expected-output/calc_values.txt expected-output/primes_10000.txt \
         expected-output/udhr_query_counts.txt expected-output/unify_solutions.txt \
         expected-output/unify_solutions_short.txt expected-output/word_count_answers_tiny.txt; do
  [ -f "$(basename "$f")" ] || curl -fsSL "$BASE/$REV/samples/$f" -o "$(basename "$f")"
done
