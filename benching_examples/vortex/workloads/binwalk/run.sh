#!/usr/bin/env bash
# binwalk run - tldr pages/common/binwalk.md (tldr-pages be92b292, 6 examples). Placeholders and skips: ../REVIEW.md
APP=binwalk; . "$(dirname "${BASH_SOURCE[0]}")/../common/lib.sh"
: "${BIN:?}"; reset_out
rm -f "$A/firmware.bin.png"
export CWD=$O B=$A/firmware.bin
ex 1 'x "$B"'
ex 2 'x --extract --directory "$O/output_directory" "$B"'
ex 3 'x --extract --matryoshka --depth 2 "$B"'
ex 4 'x --dd "png image:png" "$B"'
ex 5 'x --entropy --save "$B"'
ex 6 'x --entropy --signature --opcodes "$B"'
