#!/usr/bin/env bash
# atuin run - tldr pages/common/atuin.md (tldr-pages be92b292, 6 examples). Placeholders and skips: ../REVIEW.md
APP=atuin; . "$(dirname "${BASH_SOURCE[0]}")/../common/lib.sh"
: "${BIN:?}"; reset_out
# after example 1 a user's shell has atuin's session variable; every example here runs in a
# fresh shell, so it is set once (fixed value) for all of them (per-app override)
export ATUIN_SESSION=019400000000700080000000000a7019
# installs into an interactive shell: run in `bash -i` on the pty (per-app override)
ex 1 'bash -ic '"'"'eval "$(x init bash)"'"'"''
ex 2 'x import auto'
ex 3 'x search ls'
# register/login/sync: account on the local atuin server started by setup.sh (rule U)
ex 4 'x register --username vortex --email vortex@example.com --password vortex-password'
# log in "from another machine": the session file register left is removed first (with rm)
ex 5 'rm -f "$XDG_DATA_HOME/atuin/session" && x login --username vortex --password vortex-password'
ex 6 'x sync'
