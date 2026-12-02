#!/usr/bin/env bash
# Dispatch survey, end to end: crates.io dump -> corpus -> crate sources ->
# scan -> report + reason-giving comments + dashboard CSVs.
#
# Usage: dispatch_survey/run.sh [DATA_DIR]   (default ~/hack/dispatch-survey-data)
# Env:  TOP (default 10000), NO_STD_WITHIN (default 50000): fetch.py's selection;
#       THREADS (default all cores): scanner threads;
#       SKIP_DUMP=1 to reuse DATA_DIR/dump (the dump is ~2.4 GB compressed,
#       ~7 GB unpacked); FRESH_SCAN=1 to rescan crates already scanned.
# Needs python3 (with only the standard library), curl, cargo (nix-shell
# ~/hack/rust/shell.nix provides cargo; python3 via nix-build '<nixpkgs>' -A python3).
# Every step skips work already done (downloads, scanned crates), so a rerun
# resumes. Network: static.crates.io only (the dump, then one .crate per
# selected crate), 2 requests in flight, User-Agent without contact info.
set -eu
HERE=$(cd "$(dirname "$0")" && pwd)
D=${1:-$HOME/hack/dispatch-survey-data}
mkdir -p "$D"
UA="verifopt-dispatch-survey (research; low request rate)"

echo "== 1. crates.io database dump"
if [ -z "${SKIP_DUMP:-}" ] || ! ls -d "$D"/dump/*/data > /dev/null 2>&1; then
  curl -sfL -A "$UA" -o "$D/db-dump.tar.gz" https://static.crates.io/db-dump.tar.gz
  rm -rf "$D/dump"; mkdir -p "$D/dump"; tar -xzf "$D/db-dump.tar.gz" -C "$D/dump"
fi
DATA=$(ls -d "$D"/dump/*/data | tail -1)
echo "   $(cat "$DATA/../metadata.json" 2>/dev/null | tr -d '\n' | cut -c1-120)"

echo "== 2. corpus (one row per crate, its default version)"
python3 "$HERE/corpus.py" "$DATA" "$D/corpus.csv"

echo "== 3. crate sources (selection + download, resumable)"
python3 "$HERE/fetch.py" "$D/corpus.csv" "$D/crates" --top "${TOP:-10000}" --extra-no-std-within "${NO_STD_WITHIN:-50000}"

echo "== 4. scanner (build + detector test)"
(cd "$HERE/scan" && cargo build --release --quiet)
bash "$HERE/tests/run_fixture.sh" "$HERE/scan/target/release/dispatch-scan"

echo "== 5. scan"
[ -n "${FRESH_SCAN:-}" ] && rm -rf "$D/findings"
mkdir -p "$D/findings"
(cd "$D/crates" && ls ./*.crate | sed "s|^\./|$D/crates/|") > "$D/crate_list.txt"
# RAYON_NUM_THREADS=0: rayon's default (all cores)
RAYON_NUM_THREADS=${THREADS:-0} xargs -a "$D/crate_list.txt" -n 500 "$HERE/scan/target/release/dispatch-scan" "$D/findings"

echo "== 6. report"
python3 "$HERE/report.py" "$D/crates/selection.csv" "$D/findings" "$D/report"
python3 "$HERE/reasons.py" "$D/findings" "$D/report"
echo "done: $D/report (summary.txt, crates.csv, samples/, intent_reasons.jsonl, dashboard/*.csv)"

# Tier 3 (HISTORY=1): commit history of the repositories behind the crates.
# Commit-only clones (~1.6 GB for ~1,200 repositories) into $D/history/clones;
# network: the repositories' hosts, 2 at a time. Resumable.
if [ -n "${HISTORY:-}" ]; then
  echo "== 7. commit history"
  mkdir -p "$D/history"
  python3 "$HERE/history/repos.py" "$D/crates/selection.csv" "$D/report/intent_reasons.jsonl" "$D/history/repos.csv"
  python3 "$HERE/history/mine.py" "$D/history/repos.csv" "$D/history/clones" "$D/history/commits.jsonl" --jobs 2
  python3 "$HERE/history/history_report.py" "$D/history/commits.jsonl" "$D/history/report"
  echo "done: $D/history/report (summary.txt, dashboard/*.csv)"
fi
