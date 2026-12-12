#!/usr/bin/env bash
# rustscan run - tldr pages/common/rustscan.md (tldr-pages be92b292, 8 examples). Placeholders and skips: ../REVIEW.md
APP=rustscan; . "$(dirname "${BASH_SOURCE[0]}")/../common/lib.sh"
: "${BIN:?}"; reset_out
# every target is 127.0.0.1 / localhost (rule N)
export TMO=120
ex 1 'x --addresses 127.0.0.1,localhost'
ex 2 'x --top --addresses 127.0.0.1'
ex 3 'x --ports "$HTTP_PORT,22" --addresses 127.0.0.1'
ex 4 'x --range 18000-18100 --addresses 127.0.0.1'
# 5 SKIPPED: nmap -O (OS detection) needs root
ex 6 'x --batch-size 1000 --timeout 500 --addresses 127.0.0.1'
ex 7 'x --scan-order serial --addresses 127.0.0.1'
ex 8 'x --greppable --addresses 127.0.0.1'
