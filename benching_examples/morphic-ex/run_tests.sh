#!/usr/bin/env bash
# Runs each ported benchmark on the input Morphic's benchmark driver
# (crates/benchmark/src/main.rs) or sample tests use, with ITERS iterations
# (default 1; the driver writes "<iters>\n<input>"), and compares stdout with
# the expected output. Usage: run_tests.sh [BIN_DIR] [bench ...]
# BIN_DIR defaults to target/release. Inputs: data/ (data/fetch.sh).
set -u
HERE=$(cd "$(dirname "$0")" && pwd)
BIN=${1:-$HERE/target/release}; shift || true
D=$HERE/data
ITERS=${ITERS:-1}
TMP=$(mktemp -d); trap 'rm -rf "$TMP"' EXIT
pass=0; fail=0
run() { # name bin stdin-file expected-file
  local name=$1 bin=$2 in=$3 exp=$4
  if [ ${#SELECT[@]} -gt 0 ] && ! printf '%s\n' "${SELECT[@]}" | grep -qx "$bin"; then return; fi
  if [ ! -x "$BIN/$bin" ]; then echo "SKIP $name (no $BIN/$bin)"; return; fi
  timeout 600 "$BIN/$bin" < "$in" > "$TMP/out" 2> "$TMP/err"; local rc=$?
  if [ $rc = 0 ] && cmp -s "$TMP/out" "$exp"; then echo "ok   $name"; pass=$((pass+1))
  else echo "FAIL $name (exit $rc)"; diff <(head -c 2000 "$exp") <(head -c 2000 "$TMP/out") | head -8; head -3 "$TMP/err"; fail=$((fail+1)); fi
}
SELECT=("$@")
case_str() { # name bin input-text expected-text
  printf '%s\n%s' "$ITERS" "$3" > "$TMP/$1.in"; printf '%s' "$4" > "$TMP/$1.exp"; run "$1" "$2" "$TMP/$1.in" "$TMP/$1.exp"
}
case_files() { # name bin expected-file input-files... (each followed by "\n")
  local name=$1 bin=$2 exp=$3; shift 3
  { printf '%s\n' "$ITERS"; for f in "$@"; do cat "$f"; printf '\n'; done; } > "$TMP/$name.in"
  run "$name" "$bin" "$TMP/$name.in" "$exp"
}

case_str primes bench_primes $'100\n' $'There are 25 primes <= 100\n'
case_str primes_iter bench_primes_iter $'100000\n' $'There are 9592 primes <= 100000\n'
case_str primes_sieve bench_primes_sieve $'10000\n' "$(cat "$D/primes_10000.txt")"$'\n'
# quicksort: the driver's shape (count, then one non-negative i64 per line);
# expected is Rust's {:?} of the input and of it sorted
awk 'BEGIN { srand(7); n = 10000; print n; for (i = 0; i < n; i++) printf "%d\n", int(rand() * 9007199254740991) }' > "$TMP/qs.nums"
{ printf '%s\n' "$ITERS"; cat "$TMP/qs.nums"; } > "$TMP/quicksort.in"
fmt() { awk 'BEGIN { ORS = "" ; print "[" } NR > 1 { if (NR > 2) print ", "; print $0 } END { print "]" }'; }
{ printf 'The sorted version of\n  '; fmt < "$TMP/qs.nums"; printf '\nis\n  '; { head -1 "$TMP/qs.nums"; tail -n +2 "$TMP/qs.nums" | sort -n; } | fmt; printf '\n'; } > "$TMP/quicksort.exp"
run quicksort bench_quicksort "$TMP/quicksort.in" "$TMP/quicksort.exp"
case_files parse_json bench_parse_json <(printf -- '-7199371743916571250\n') "$D/citm_catalog.json"
{ cat "$D/calc_values.txt"; printf '\n'; } > "$TMP/calc.exp"
case_files calc bench_calc "$TMP/calc.exp" "$D/calc_exprs.txt"
case_files unify_short bench_unify "$D/unify_solutions_short.txt" "$D/unify_problems_short.txt"
case_files unify bench_unify "$D/unify_solutions.txt" "$D/unify_problems.txt"
case_files words_trie_tiny bench_words_trie "$D/word_count_answers_tiny.txt" "$D/word_count_doc_tiny.txt" "$D/word_count_queries_tiny.txt"
case_files words_trie bench_words_trie "$D/udhr_query_counts.txt" "$D/udhr.txt" "$D/udhr_queries.txt"
{ printf '%s\n' "$ITERS"; cat "$D/shakespeare.txt"; } > "$TMP/text_stats.in"; printf '317\n' > "$TMP/text_stats.exp"
run text_stats bench_text_stats "$TMP/text_stats.in" "$TMP/text_stats.exp"
{ printf '%s\n' "$ITERS"; cat "$D/lisp-interpreter.lisp"; } > "$TMP/lisp.in"
printf '%s\n' '((O . ()) . ((O . (O . ())) . ((O . (O . (O . ()))) . ((O . (O . (O . (O . ())))) . ((O . (O . (O . (O . (O . ()))))) . ())))))' > "$TMP/lisp.exp"
run lisp bench_lisp "$TMP/lisp.in" "$TMP/lisp.exp"
case_str cfold bench_cfold $'16\n' $'192457\n'
case_str deriv bench_deriv $'8\n' $'598592\n'
case_str nqueens_functional bench_nqueens $'nqueens-functional\n12\n' $'14200\n'
case_str nqueens_iterative bench_nqueens $'nqueens-iterative\n12\n' $'14200\n'
case_str rbtree bench_rbtree $'rbtree\n420000' $'42000\n'
case_str rbtree_ck bench_rbtree $'rbtree-ck\n420000' $'42000\n'
# sudoku reads nothing and has no expected output in Morphic's tests: the
# number of solutions of its built-in 4x4 puzzle (checked by hand: 1).
printf '' > "$TMP/sudoku.in"; printf '1\n' > "$TMP/sudoku.exp"
run sudoku bench_sudoku "$TMP/sudoku.in" "$TMP/sudoku.exp"
echo "passed $pass, failed $fail"
[ $fail = 0 ]
