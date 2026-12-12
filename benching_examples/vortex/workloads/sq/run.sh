#!/usr/bin/env bash
# sq run - tldr pages/common/sq.md (tldr-pages be92b292, 8 examples). Placeholders and skips: ../REVIEW.md
APP=sq; . "$(dirname "${BASH_SOURCE[0]}")/../common/lib.sh"
: "${BIN:?}"; reset_out
export T=$F/tree/docs/process.txt
# prompts for a secret -> the program's non-interactive secret option (rule S)
ex 1 'x encrypt --with-password-file "$A/password.txt" --without-signature "$T" --output "$O/file.pgp"'
ex 2 'x --password-file "$A/password.txt" decrypt "$O/file.pgp" --output "$O/file"'
ex 3 'x inspect "$O/file.pgp"'
ex 4 'x verify --signer-file "$A/signer.asc" --signature-file "$A/file.sig" "$T"'
ex 5 'x verify --signer-file "$A/signer.asc" --cleartext "$A/file.cleartext.asc"'
ex 6 'x key generate --own-key --name vortex --email vortex@example.com --without-password'
ex 7 'x key list'
ex 8 'x config inspect paths'
