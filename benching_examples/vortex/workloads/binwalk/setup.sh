#!/usr/bin/env bash
# binwalk setup - tldr pages/common/binwalk.md (tldr-pages be92b292, 6 examples). Placeholders and skips: ../REVIEW.md
APP=binwalk; . "$(dirname "${BASH_SOURCE[0]}")/../common/lib.sh"
prepare_app
# binwalk writes next to its input (-E -J saves <binary>.png): use the app's own copy
cp "$F/bin/firmware.bin" "$A/firmware.bin"
