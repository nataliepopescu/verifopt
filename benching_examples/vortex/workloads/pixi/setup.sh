#!/usr/bin/env bash
# pixi setup - tldr pages/common/pixi.md (tldr-pages be92b292, 7 examples). Placeholders and skips: ../REVIEW.md
APP=pixi; . "$(dirname "${BASH_SOURCE[0]}")/../common/lib.sh"
prepare_app
# the workspace examples 2-7 work on (rule P: exclude-newer pins the solve)
mkdir -p "$A/proj"
cat >"$A/proj/pixi.toml" <<'EOT'
[workspace]
name = "vortex"
channels = ["conda-forge"]
platforms = ["linux-64"]
exclude-newer = "2026-11-01"

[tasks]
hello = "echo hello from pixi"

[dependencies]
EOT
