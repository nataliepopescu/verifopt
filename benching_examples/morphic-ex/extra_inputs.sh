#!/usr/bin/env bash
# Extra inputs for the Morphic ports, beyond the one each timed case uses
# (run_tests.sh), so the performance oracle learns targets from several runs
# per program instead of one. Each input is a stdin file in Morphic's driver
# format ("<iterations>\n<input>", one iteration), written to
# extra_inputs/<bench>/<name>.in; they exercise other sizes, shapes and code
# paths (small and edge-case sizes, sorted / reversed / duplicate data, other
# JSON shapes, other expressions, problems, documents and programs). There are
# no expected outputs: an oracle build's output is compared with the plain
# build's on the same input (extra_check.sh). Usage: extra_inputs.sh
set -u
HERE=$(cd "$(dirname "$0")" && pwd); D=$HERE/data; O=$HERE/extra_inputs
rm -rf "$O"; mkdir -p "$O"
put() { # bench name content (the "1\n" iteration line is added)
  mkdir -p "$O/$1"; printf '1\n%s' "$3" > "$O/$1/$2.in"
}
putf() { # bench name files... (each followed by "\n", as run_tests.sh's case_files)
  local b=$1 n=$2; shift 2; mkdir -p "$O/$b"
  { printf '1\n'; for f in "$@"; do cat "$f"; printf '\n'; done; } > "$O/$b/$n.in"
}
T=$(mktemp -d); trap 'rm -rf "$T"' EXIT

# primes / primes_iter / primes_sieve: other limits, edge cases included
for n in 0 1 2 10 1000 50000; do put primes n$n "$n"$'\n'; done
for n in 2 10 1000 20000; do put primes_iter n$n "$n"$'\n'; done
for n in 2 3 100 5000; do put primes_sieve n$n "$n"$'\n'; done

# quicksort: count, then one non-negative i64 per line
qs() { printf '%s\n' "$#"; for x in "$@"; do printf '%s\n' "$x"; done; }
put quicksort one "$(qs 42)"$'\n'
put quicksort sorted "$(qs $(seq 1 1000))"$'\n'
put quicksort reversed "$(qs $(seq 1000 -1 1))"$'\n'
put quicksort equal "$(qs $(yes 7 | head -1000))"$'\n'
put quicksort small_random "$(qs $(awk 'BEGIN { srand(11); for (i = 0; i < 50; i++) printf "%d ", int(rand() * 1000) }'))"$'\n'

# parse_json: other JSON shapes (values, nesting, escapes, numbers), and a
# truncated document (the parser's failure path)
put parse_json scalars '[true, false, null, 0, -1, 3.25, 1e10, -2.5E-3, "x"]'$'\n'
put parse_json strings '{"a": "plain", "b": "esc \" \\ / \b \f \n \r \t", "c": "é中", "d": ""}'$'\n'
put parse_json nested '{"x": [[1, [2, [3, [4, {"y": [5, {"z": []}]}]]]], {}], "w": {"v": {"u": {}}}}'$'\n'
put parse_json numbers "[$(seq -s, -50 50)]"$'\n'
put parse_json truncated '{"a": [1, 2, {"b": "c"'$'\n'
head -c 4000 "$D/citm_catalog.json" > "$T/citm_head.json"; printf '"}}}}]}' >> "$T/citm_head.json"
putf parse_json citm_head "$T/citm_head.json"

# calc: other expressions (single values, deep nesting, long chains, slices
# of the timed file)
put calc simple $'1\n42\n(7)\n2 + 3 * 4\n'
put calc nested "$(printf '%.0s(' $(seq 40))1$(printf '%.0s)' $(seq 40))"$'\n'"((((1 + 2) * (3 - 4)) * 5) - ((6) * (7 + 8)))"$'\n'
put calc long_chain "$(seq -s ' + ' 1 500)"$'\n'"$(seq -s ' * ' 1 20)"$'\n'"$(seq -s ' - ' 1 300)"$'\n'
head -50 "$D/calc_exprs.txt" > "$T/calc_head.txt"; putf calc head50 "$T/calc_head.txt"
tail -50 "$D/calc_exprs.txt" > "$T/calc_tail.txt"; putf calc tail50 "$T/calc_tail.txt"

# unify: other slices of the problem set
putf unify short "$D/unify_problems_short.txt"
head -10 "$D/unify_problems.txt" > "$T/u1.txt"; putf unify head10 "$T/u1.txt"
sed -n '400,460p' "$D/unify_problems.txt" > "$T/u2.txt"; putf unify mid60 "$T/u2.txt"
tail -100 "$D/unify_problems.txt" > "$T/u3.txt"; putf unify tail100 "$T/u3.txt"

# words_trie: a document and queries (two files, as the timed cases): small
# documents, queries absent from the document, repeated words
putf words_trie tiny_doc_udhr_queries "$D/word_count_doc_tiny.txt" "$D/udhr_queries.txt"
head -200 "$D/udhr.txt" > "$T/udhr200.txt"; putf words_trie udhr200 "$T/udhr200.txt" "$D/word_count_queries_tiny.txt"
yes "same word again" | head -500 > "$T/rep.txt"; printf 'same\nword\nagain\nabsent\nsam\n' > "$T/repq.txt"
putf words_trie repeated "$T/rep.txt" "$T/repq.txt"
head -c 20000 "$D/shakespeare.txt" > "$T/sh.txt"; head -30 "$D/udhr_queries.txt" > "$T/q30.txt"; putf words_trie shakespeare_head "$T/sh.txt" "$T/q30.txt"

# text_stats: other texts, between the Gutenberg markers it reads between
# (lines ending in CR LF, as in the timed file)
gut() { # name text-file
  { sed -n '22p' "$D/shakespeare.txt"; sed 's/$/\r/' "$2"; sed -n '196040p' "$D/shakespeare.txt"; } > "$T/ts_$1.txt"
  putf text_stats "$1" "$T/ts_$1.txt"
}
printf 'one line of text\n' > "$T/ts1.txt"; gut short "$T/ts1.txt"
yes 'ROMEO. Romeo, Romeo! wherefore art thou Romeo?' | head -2000 > "$T/ts2.txt"; gut romeo "$T/ts2.txt"
tr -d '\r' < "$D/udhr.txt" > "$T/ts3.txt"; gut udhr "$T/ts3.txt"
sed -n '23,20000p' "$D/shakespeare.txt" | tr -d '\r' > "$T/ts4.txt"; gut shakespeare_part "$T/ts4.txt"

# lisp: small programs in the interpreter's language (quote, cond, lambda,
# car / cdr / cons / eq? / pair?)
put lisp quote $'(quote (a b c))\n'
put lisp car_cdr $'(car (cdr (quote (a b c))))\n'
put lisp lambda $'((lambda (x y) (cons y x)) (quote a) (quote b))\n'
put lisp cond $'(cond ((eq? (quote a) (quote b)) (quote no)) ((pair? (quote (x))) (quote yes)))\n'
put lisp recursion $'((lambda (U) ((U U) (quote (a b c d e f)))) (lambda (U) (lambda (L) (cond ((pair? L) (cons (car L) ((U U) (cdr L)))) ((quote t) (quote ()))))))\n'

# cfold / deriv / nqueens / rbtree: other sizes
for n in 2 5 10 12; do put cfold n$n "$n"$'\n'; done
for n in 1 2 4 6; do put deriv n$n "$n"$'\n'; done
for n in 1 4 6 8 10; do put nqueens functional_n$n "nqueens-functional"$'\n'"$n"$'\n'; put nqueens iterative_n$n "nqueens-iterative"$'\n'"$n"$'\n'; done
for n in 1 100 10000 100000; do put rbtree n$n "rbtree"$'\n'"$n"; put rbtree ck_n$n "rbtree-ck"$'\n'"$n"; done
# sudoku reads no input (its puzzle is built in): no variants.

find "$O" -name '*.in' | wc -l
