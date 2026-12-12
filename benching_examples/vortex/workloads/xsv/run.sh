#!/usr/bin/env bash
# xsv run - tldr pages/common/xsv.md (tldr-pages be92b292, 6 examples). Placeholders and skips: ../REVIEW.md
APP=xsv; . "$(dirname "${BASH_SOURCE[0]}")/../common/lib.sh"
: "${BIN:?}"; reset_out
export P=$F/csv/people.csv C=$F/csv/cities.csv
ex 1 'x headers "$P"'
ex 2 'x count "$P"'
ex 3 'x stats "$P" | x table'
ex 4 'x select name,city "$P"'
ex 5 'x sample 10 "$P"'
ex 6 'x join --no-case city "$P" Name "$C" | x table'
