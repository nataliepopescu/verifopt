#!/usr/bin/env bash
# ripgrep's check and timing for builds made by bench_matrix.sh (BUILD_ROOT
# layout, app "ripgrep"; bench_matrix's own check/time modes need a bench
# harness binary).
#
#   rg_matrix.sh check   every row against the config's plain build: rg_cmp.sh's
#                        22 commands, and rgw's 41 workloads (34 until the Linux ones, Dec 7) (rg_workloads.sh)
#                        compared in full (normalized); results/ripgrep/check.txt
#   rg_matrix.sh time    hyperfine (3 warm-up + 20 runs) per config, workload
#                        and every row that passed the check: the 9 search-heavy
#                        workloads on one file (-j1, core 3) and 3 walk searches
#                        (all threads); results/ripgrep/timing_<stamp>/
#                        hf_<config>_<workload>.json. Needs CPU boost off (waits
#                        for it), the timing lock, and no builds running.
# Env: BUILD_ROOT, CONFIGS (default "default lto"), ROWS (required).
set -u
MODE=$1
HERE=$(cd "$(dirname "$0")" && pwd)
: "${BUILD_ROOT:?}" "${ROWS:?}"
CONFIGS=${CONFIGS:-default lto}
T=x86_64-unknown-linux-gnu
RES=$HERE/results/ripgrep; mkdir -p "$RES"
. "$HERE/rg_workloads.sh"
bin() { echo "$BUILD_ROOT/ripgrep/$1/$2/target/$T/release/rg"; }
analysis_row() { case $1 in plain*|hook*) return 1 ;; esac; return 0; }

check() {
  local out=$RES/check.txt; : > "$out"
  local tmp; tmp=$(mktemp -d)
  for cfg in $CONFIGS; do
    local P; P=$(bin "$cfg" plain)
    [ -x "$P" ] || { echo "$cfg: no plain build" | tee -a "$out"; continue; }
    rgw "$P" 2>&1 | rg_norm > "$tmp/plain"
    for row in $ROWS; do
      [ "$row" = plain ] && continue
      local b; b=$(bin "$cfg" "$row")
      [ -x "$b" ] || { echo "$cfg $row: no binary" | tee -a "$out"; continue; }
      if analysis_row "$row" && [ ! -f "$BUILD_ROOT/ripgrep/$cfg/$row/results/verifopt_store.json" ]; then
        echo "$cfg $row: no store (analysis failed)" | tee -a "$out"; continue; fi
      rgw "$b" 2>&1 | rg_norm > "$tmp/row"
      local full cmp edits=""
      cmp -s "$tmp/plain" "$tmp/row" && full="41 workloads = plain" || full="41 workloads DIFFER ($(diff "$tmp/plain" "$tmp/row" | grep -c '^[<>]') lines)"
      cmp=$(cd "$RG_SRC" && bash rg_cmp.sh "$P" "$b" 2>&1 | tail -1)
      [ -f "$BUILD_ROOT/ripgrep/$cfg/$row/results/verifopt_edit_kind_stats.txt" ] && \
        edits=$(sort "$BUILD_ROOT/ripgrep/$cfg/$row/results/verifopt_edit_kind_stats.txt" | sed -E 's/ n=[0-9]+//' | uniq -c | awk '{c=$1; $1=""; printf "%s%s;", c, $0}')
      echo "$cfg $row | $full | rg_cmp.sh: $cmp | edits $edits" | tee -a "$out"
    done
  done
  rm -rf "$tmp"
}

time_runs() {
  local BOOST=/sys/devices/system/cpu/cpufreq/boost
  until [ "$(cat $BOOST)" = 0 ]; do echo "boost is on - waiting ($(date +%T))"; sleep 300; done
  exec 9>"$HERE/results/.timing.lock"; flock 9
  while pgrep -x 'rustc|verifopt|cargo-verifopt' >/dev/null; do sleep 30; done
  local dir=$RES/timing_$(date +%Y%m%d_%H%M%S); mkdir -p "$dir"
  { echo "started $(date -Is)"; echo "boost $(cat $BOOST)"; echo "configs $CONFIGS"; echo "file $RG_CORPUS, walk $RG_WALK"; } > "$dir/meta"
  for cfg in $CONFIGS; do
    local names=() bins=()
    for row in $ROWS; do
      # only rows whose check passed (rg_cmp.sh: "rg fn core" is unsorted and may differ)
      if [ "$row" != plain ]; then
        grep -q "^$cfg $row | 41 workloads = plain | rg_cmp.sh: .*\b[0-2] differ" "$RES/check.txt" || { echo "$cfg $row: not timed (check)" >> "$dir/meta"; continue; }
      fi
      names+=("$row"); bins+=("$(bin "$cfg" "$row")")
    done
    echo "$cfg rows: ${names[*]}" >> "$dir/meta"
    wl() { # name, pin (1: taskset core 3), rg args...
      local w=$1 pin=$2; shift 2; local a="" cmds=() pre=""
      for x in "$@"; do a+=" $(printf '%q' "$x")"; done
      [ "$pin" = 1 ] && pre="taskset -c 3 "
      for i in "${!bins[@]}"; do cmds+=(-n "${names[$i]}" "$pre${bins[$i]}$a"); done
      nix-shell -p hyperfine --run "$(printf '%q ' hyperfine -N --warmup 3 --runs 20 --export-json "$dir/hf_${cfg}_$w.json" "${cmds[@]}")" > "$dir/hf_${cfg}_$w.txt" 2>&1
      echo "$cfg $w done $(date +%T)"
    }
    local F=$RG_CORPUS C=$RG_WALK
    wl ident 1 -j1 -c '\w+_\w+\(' $F
    wl camel 1 -j1 -c '[A-Z][a-z]+[A-Z][a-z]+' $F
    wl alt_ci 1 -j1 -c -i 'unwrap|expect|panic|todo|unimplemented' $F
    wl words 1 -j1 -n -w -e fn -e impl -e struct -e enum -e trait $F
    wl context 1 -j1 -C2 'fn new' $F
    wl replace 1 -j1 -r X 'let mut' $F
    wl json1 1 -j1 --json 'unsafe' $F
    wl invert 1 -j1 -c -v 'e' $F
    wl unicode 1 -j1 -c '\p{Lu}\p{Ll}+\s+\p{Ll}+' $F
    wl regex 0 -n 'fn \w+\(' $C
    wl icount 0 -i -c unsafe $C
    wl files 0 --files $C
  done
  echo "finished $(date -Is) boost $(cat $BOOST)" >> "$dir/meta"
  echo "timing results: $dir"
}

case $MODE in
  check) check ;;
  time) time_runs ;;
  *) echo "usage: rg_matrix.sh check|time"; exit 2 ;;
esac
