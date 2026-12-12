#!/usr/bin/env bash
# asciinema run - tldr pages/common/asciinema.md (tldr-pages be92b292, 8 examples). Placeholders and skips: ../REVIEW.md
APP=asciinema; . "$(dirname "${BASH_SOURCE[0]}")/../common/lib.sh"
: "${BIN:?}"; reset_out
export CWD=$O
# 1 SKIPPED: auth - associates the install with an asciinema.org account
# recorded shell sessions: the user types `exit` after 2 s, as the description says (rule K)
KEYS='exit\r' ex 2 'x record "$O/recording.cast"'
ex 3 'x play "$F/cast/demo.cast"'
# asciinema.org URL -> the same cast served by the local HTTP server (rule U)
ex 4 'x play "http://127.0.0.1:$HTTP_PORT/demo.cast"'
KEYS='exit\r' ex 5 'x record --idle-time-limit 2.5'
ex 6 'x cat "$F/cast/demo.cast"'
# 7 SKIPPED: upload - publishes to asciinema.org
# stream on a local web page (127.0.0.1): the user types `exit` after 5 s (rule K)
KEYS='exit\r' KEYS_DELAY=5 ex 8 'x stream --local'
