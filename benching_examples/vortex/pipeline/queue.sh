#!/usr/bin/env bash
# queue.sh APP...: app.sh for each, 3 at a time (memory: 20 GB cap each); ports 18100+i.
P=$(cd "$(dirname "$0")" && pwd)
i=0; for a in "$@"; do i=$((i+1)); echo "$a $((18100+i))"; done | xargs -P 3 -L 1 "$P/app.sh"
