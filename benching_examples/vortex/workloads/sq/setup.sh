#!/usr/bin/env bash
# sq setup - tldr pages/common/sq.md (tldr-pages be92b292, 8 examples). Placeholders and skips: ../REVIEW.md
APP=sq; . "$(dirname "${BASH_SOURCE[0]}")/../common/lib.sh"
: "${BIN:?}"
prepare_app
# a signer key in the app's own key store; its cert, a detached and a cleartext signature
# of the generic text file; the password file for the (non-interactive) password examples
S() { "$BIN" --batch "$@"; }
S key generate --own-key --name signer --email signer@example.org --without-password
S cert export --cert-email signer@example.org >"$A/signer.asc"
S sign --signer-email signer@example.org --signature-file "$A/file.sig" "$F/tree/docs/process.txt"
S sign --signer-email signer@example.org --cleartext --output "$A/file.cleartext.asc" "$F/tree/docs/process.txt"
printf 'vortex-password' >"$A/password.txt"
