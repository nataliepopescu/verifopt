#!/usr/bin/env bash
# hurl run - tldr pages/common/hurl.md (tldr-pages be92b292, 6 examples). Placeholders and skips: ../REVIEW.md
APP=hurl; . "$(dirname "${BASH_SOURCE[0]}")/../common/lib.sh"
: "${BIN:?}"; reset_out
export H=$A/requests.hurl
ex 1 'x "$H"'
ex 2 'x --variable user=vortex "$H"'
ex 3 'x --secret token=vortex-secret "$H"'
# Gentoo's hurl 7.0.0 has no --secrets-file (added in 7.1, the validated version): the secret
# in $A/secrets.env (token=vortex-secret) is passed with --secret instead (Dec 10, vortex pipeline)
ex 4 'x --variables-file "$A/variables.env" --secret token=vortex-secret "$H"'
ex 5 'x --from-entry 2 --to-entry 5 "$H"'
ex 6 'x --test --report-html "$O/output_directory" "$H"'
