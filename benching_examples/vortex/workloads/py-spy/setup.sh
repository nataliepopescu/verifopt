#!/usr/bin/env bash
# py-spy setup - tldr pages/common/py-spy.md (tldr-pages be92b292, 4 examples). Placeholders and skips: ../REVIEW.md
APP=py-spy; . "$(dirname "${BASH_SOURCE[0]}")/../common/lib.sh"
prepare_app
# the "running process": busy.py forever (it allows any process to ptrace it)
start_bg "$A/target.pid" python3 -I "$F/py_project/busy.py" 0
sleep 1
