#!/usr/bin/env bash
# procs setup - tldr pages/common/procs.md (tldr-pages be92b292, 6 examples). Placeholders and skips: ../REVIEW.md
APP=procs; . "$(dirname "${BASH_SOURCE[0]}")/../common/lib.sh"
: "${BIN:?}"
prepare_app
# pagers off (rule E): procs runs `less` on a terminal and ignores $PAGER
mkdir -p "$XDG_CONFIG_HOME/procs"
"$BIN" --gen-config | awk '/^\[/{s=$0} s=="[pager]" && /^mode =/{$0="mode = \"Disable\""} 1' >"$XDG_CONFIG_HOME/procs/config.toml"
