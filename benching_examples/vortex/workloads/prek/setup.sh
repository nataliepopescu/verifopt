#!/usr/bin/env bash
# prek setup - tldr pages/common/prek.md (tldr-pages be92b292, 5 examples). Placeholders and skips: ../REVIEW.md
APP=prek; . "$(dirname "${BASH_SOURCE[0]}")/../common/lib.sh"
prepare_app
copy_fixture tree "$A/repo"
# a local hook repository (two tagged versions) so auto-update needs no network
H=$A/hookrepo; mkdir -p "$H"
git -C "$H" init -q -b main
cat >"$H/.pre-commit-hooks.yaml" <<'EOT'
- id: vortex-wc
  name: count lines
  entry: wc -l
  language: system
  types: [text]
EOT
git -C "$H" add . && git -C "$H" commit -q -m "v1.0.0" && git -C "$H" tag v1.0.0
printf -- '- id: vortex-wc\n  name: count lines (v1.1)\n  entry: wc -l\n  language: system\n  types: [text]\n' >"$H/.pre-commit-hooks.yaml"
git -C "$H" commit -q -am "v1.1.0" && git -C "$H" tag v1.1.0
cat >"$A/repo/.pre-commit-config.yaml" <<EOT
repos:
  # prek's own Rust implementations of common hooks (Dec 10: Gentoo's prek 0.4.4 supports
  # `repo: builtin`; the nixpkgs 0.2.x used for validation rejected it)
  - repo: builtin
    hooks:
      - id: trailing-whitespace
      - id: end-of-file-fixer
      - id: check-yaml
      - id: check-json
      - id: mixed-line-ending
      - id: check-added-large-files
  - repo: meta
    hooks:
      - id: check-hooks-apply
      - id: check-useless-excludes
      - id: identity
  - repo: $H
    rev: v1.0.0
    hooks:
      - id: vortex-wc
  - repo: local
    hooks:
      - id: py-compile
        name: python syntax
        entry: python3 -m py_compile
        language: system
        types: [python]
EOT
# staged changes for `prek run`
git -C "$A/repo" add .pre-commit-config.yaml README.md scratch.txt
