#!/usr/bin/env bash
# Build / check / time matrix for a benchmark harness binary (see
# twovariant-ex/src/bin/bench_twovariant.rs).
#
#   bench_matrix.sh build  [EXAMPLE_DIR BIN]   build every (config, row)
#   bench_matrix.sh check  [EXAMPLE_DIR BIN]   checksums vs plain + call structure
#   bench_matrix.sh time   [EXAMPLE_DIR BIN]   shuffled timing runs
#
# Defaults: EXAMPLE_DIR=twovariant-ex BIN=bench_twovariant (relative to this
# script). Run inside ~/hack/verifopt-examples/shell.nix.
#
# Rows: plain; per K in $KS: hook-only (verifopt's store, --skip-rewrite),
# rung 3 (VERIFOPT_CHA_ONLY=1, CHAmax everywhere), verifopt; rta_K rows
# (VERIFOPT_RTA=1, rupta's RTA as published, instead of the analysis) and rtax_K
# rows (VERIFOPT_RTA=ext, with verifopt's extensions), ander_K / cs1_K rows
# (VERIFOPT_RUPTA=ander / cs:1, rupta's pointer analyses as published) only
# verifopt is core-verifopt (the RTA fallback, the default since Nov 23:
# extended RTA's sets before CHA, and the compiled-instances filter); via ROWS:
# vocha_K (VERIFOPT_FALLBACK=cha, the analysis before that), vofb_K (the
# fallback named explicitly - the same as verifopt since Nov 23) and voco_K
# (VERIFOPT_COMPILED_ONLY=1 without the fallback: the filter alone); a _roots suffix (before _canon) starts every analysis from the same
# roots (VERIFOPT_ROOTS=shared: std's runtime around main + the panic handler).
# Rewrites are
# unguarded (the default). Every build compiles std from source (-Zbuild-std
# via VERIFOPT_BUILD_STD): VFE needs it - with a prebuilt std it is unsound,
# std reads vtables untyped - and all columns then use the same std. Configs:
#   default   release profile
#   lto       fat LTO
#   lto_vfe   fat LTO + VFE (with verifopt's fixes)
#   lto_elim  fat LTO + verifopt's vtable elimination (standalone, no VFE)
#   lto_vfe_elim  fat LTO + VFE + vtable elimination
#   lto_vfe_upstream  fat LTO + upstream VFE (no fixes; comparison only)
#
# Build times and peak memory per build: results/<example>/build_times.csv.
# STORE_FROM=lto: analyze only under that config; the others' analysis rows
# are rewrite-only builds from its stores (ripgrep's practice for VFE / elim).
# Environment: KS (default "1 4"), CONFIGS (default: all five above),
# ROWS (only these rows, e.g. "hook_k1 hook_k4"; hook rows need verifopt_k* built),
# PLUGIN_ROOT (cargo-verifopt install root, default /tmp/vo_lp),
# INVOCATIONS (timing runs per build and workload, default 40),
# ITERS (dispatches per timed pass, default 100000000), SEED (default 7),
# CORE (taskset core, default 3), CHECK_ITERS (default 1000003).
# BUILD_ROOT: put every build in BUILD_ROOT/<APP>/<config>/<row>/{target,results}
# (APP defaults to EXAMPLE_DIR's last component) instead of
# EXAMPLE_DIR/bm_<config>_<row>_target and EXAMPLE_DIR/verifopt_results_bm_...
# HOOK_FROM: the analysis row whose store the hook rows use (default verifopt;
# e.g. vocha where core-verifopt isn't built).
# Oracle rows (oracle_kK[_canon]): rewrite-only from the performance oracle's
# store, ORACLE_STORE (default BUILD_ROOT/<APP>/<config>/oracle/store, written
# by oracle/oracle_matrix.sh), with the rewrite's debug log on (skip reasons,
# for oracle/unrewritable.py).
set -u
HERE=$(cd "$(dirname "$0")" && pwd)
MODE=${1:?usage: bench_matrix.sh build|check|time [EXAMPLE_DIR BIN]}
EX=${2:-twovariant-ex}; case $EX in /*) ;; *) EX=$HERE/$EX ;; esac
APP=${APP:-$(basename "$EX")}
BIN=${3:-bench_twovariant}
KS=${KS:-1 4}
CONFIGS=${CONFIGS:-default lto lto_vfe lto_elim lto_vfe_elim}
PLUGIN_ROOT=${PLUGIN_ROOT:-/tmp/vo_lp}
INVOCATIONS=${INVOCATIONS:-40}
ITERS=${ITERS:-100000000}
SEED=${SEED:-7}
CORE=${CORE:-3}
CHECK_ITERS=${CHECK_ITERS:-1000003}
TARGET=x86_64-unknown-linux-gnu
RESULTS=$HERE/results/$(basename "$EX")
mkdir -p "$RESULTS"

TC=$HOME/.rustup/toolchains/rust-mono-rewrite
export PATH="$TC/bin:$PLUGIN_ROOT/bin:$HOME/.rustup/toolchains/nightly-2026-01-13-x86_64-unknown-linux-gnu/bin:$HOME/.cargo/bin:$PATH"
export LD_LIBRARY_PATH="$TC/lib:${LD_LIBRARY_PATH:-}"
LLVM_BIN=$TC/lib/rustlib/x86_64-unknown-linux-gnu/bin

# rows of a config: plain, then verifopt / rung3 / hook per K (verifopt before
# hook: the hook row builds against a copy of verifopt's store)
rows() { [ -n "${ROWS:-}" ] && { echo $ROWS; return; }; echo plain; for k in $KS; do echo "verifopt_k$k rung3_k$k hook_k$k"; done; }
tdir() { if [ -n "${BUILD_ROOT:-}" ]; then echo "$BUILD_ROOT/$APP/$1/$2/target"; else echo "$EX/bm_${1}_${2}_target"; fi; }  # config row
sdir() { if [ -n "${BUILD_ROOT:-}" ]; then echo "$BUILD_ROOT/$APP/$1/$2/results"; else echo "$EX/verifopt_results_bm_${1}_${2}_target"; fi; }
ostore() { echo "${ORACLE_STORE:-$BUILD_ROOT/$APP/$1/oracle/store}"; }
binpath() { echo "$(tdir "$1" "$2")/$TARGET/release/$BIN"; }

# cargo verifopt for one (config, row); extra args follow
cv() {
  local cfg=$1 row=$2; shift 2
  local flags="" lto=false
  case $cfg in
    lto) flags="-C lto=fat"; lto=fat ;;
    lto_vfe) flags="-C lto=fat -Zvirtual-function-elimination -Zverifopt-vfe-fixes"; lto=fat ;;
    # upstream VFE, without verifopt's fixes (comparison only)
    lto_vfe_upstream) flags="-C lto=fat -Zvirtual-function-elimination"; lto=fat ;;
    # vtable elimination (implies the VFE fixes): standalone, and on top of VFE
    lto_elim) flags="-C lto=fat -Zverifopt-vtable-elim"; lto=fat ;;
    lto_vfe_elim) flags="-C lto=fat -Zvirtual-function-elimination -Zverifopt-vtable-elim"; lto=fat ;;
  esac
  # GNU time: wall seconds and peak RSS (KB) of the largest single process in
  # the build (the compiler running the analysis), into build_times.csv with
  # the number of other cargo-verifopt runs at the start (parallel builds slow
  # each other: only 0 is a clean timing) and the analysis phase's own time.
  local others; others=$(pgrep -fc 'bin/cargo-verifopt verifopt' || true)
  local tf; tf=$(mktemp)
  local store_env=()
  [ -n "${BUILD_ROOT:-}" ] && { mkdir -p "$(sdir "$cfg" "$row")"; store_env=(VERIFOPT_STORE_DIR="$(sdir "$cfg" "$row")"); }
  ( cd "$EX" && env "${store_env[@]}" CARGO_PROFILE_RELEASE_LTO=$lto RUSTFLAGS="$flags" VERIFOPT_BUILD_STD=1 \
      VERIFOPT_LOG=monomorph=warn /run/current-system/sw/bin/time -o "$tf" -f "%e %M" \
      cargo verifopt --release --target-dir "$(tdir "$cfg" "$row")" \
      --bin "$BIN" --target $TARGET "$@" ) > "$RESULTS/build_${cfg}_${row}.log" 2>&1
  local rc=$?
  local times; times=$(tail -1 "$tf"); rm -f "$tf"
  local an; an=$(grep -ho 'verifopt: analysis phase [0-9.]*' "$RESULTS/build_${cfg}_${row}.log" | awk '{s+=$4} END {print s+0}')
  [ -f "$RESULTS/build_times.csv" ] || echo "date,config,row,rc,wall_s,maxrss_kb,analysis_s,other_builds" > "$RESULTS/build_times.csv"
  echo "$(date +%FT%T),$cfg,$row,$rc,${times% *},${times#* },$an,$others" >> "$RESULTS/build_times.csv"
  # PRUNE=1: keep only the binary of the target dir (~220 MB per build-std
  # build otherwise); the results dir (store, stats) is kept as is.
  if [ -n "${PRUNE:-}" ]; then
    local td bp; td=$(tdir "$cfg" "$row"); bp=$(binpath "$cfg" "$row")
    if [ -f "$bp" ]; then
      mv "$bp" "$td.bin" && rm -rf "$td" && mkdir -p "$(dirname "$bp")" && mv "$td.bin" "$bp"
    else
      rm -rf "$td"
    fi
  fi
  return $rc
}

build() {
  for cfg in $CONFIGS; do
    for row in $(rows); do
      rm -rf "$(tdir "$cfg" "$row")" "$(sdir "$cfg" "$row")"
      mkdir -p "$(dirname "$(sdir "$cfg" "$row")")"
      # a row name ending in _canon builds that row with --canonical
      local base=${row%_canon} canon=()
      [ "$base" != "$row" ] && canon=(--canonical)
      # then _roots: every analysis starts from the shared roots (VERIFOPT_ROOTS=shared)
      local nr=${base%_roots}
      if [ "$nr" != "$base" ]; then base=$nr; export VERIFOPT_ROOTS=shared; else unset VERIFOPT_ROOTS; fi
      # STORE_FROM=<config>: in the other configs, rows with an analysis are
      # built rewrite-only from that config's store of the same row (the VFE /
      # elim configs' -Z flags don't change crate ids, so the store matches;
      # the compiler warns if not). Plain and hook rows build as usual.
      # K_FROM=1: an analysis row with K > 1 is a rewrite-only build from the
      # K = 1 row's store (same analysis and roots; stores hold each site's
      # full set and exact lists up to 8 instances, whatever K), so each
      # analysis runs once per config.
      local kk=${base##*_k}
      if [ -n "${K_FROM:-}" ] && [ "$kk" != "$base" ] && [ "$kk" != "$K_FROM" ] && [ "${base#hook_k}" = "$base" ] && [ "${base#oracle_k}" = "$base" ]; then
        local srow=${base%_k*}_k${K_FROM}; [ "$nr" != "${row%_canon}" ] && srow=${srow}_roots
        local from; from=$(sdir "$cfg" "$srow")
        if [ -f "$from/verifopt_store.json" ]; then
          mkdir -p "$(sdir "$cfg" "$row")"; cp "$from/verifopt_store.json" "$(sdir "$cfg" "$row")/"
          VERIFOPT_STORE_DIR=$(sdir "$cfg" "$row") cv "$cfg" "$row" --skip-analysis --max-candidates "$kk" "${canon[@]}"
        else
          echo "$cfg $row: no $srow store to copy"; false
        fi
        echo "$cfg $row rc=$? $(date +%T)"
        continue
      fi
      if [ -n "${STORE_FROM:-}" ] && [ "$cfg" != "$STORE_FROM" ] && [ "$base" != plain ] && [ "${base#hook_k}" = "$base" ] && [ "${base#oracle_k}" = "$base" ]; then
        local from; from=$(sdir "$STORE_FROM" "$row")
        if [ -f "$from/verifopt_store.json" ]; then
          cp -r "$from" "$(sdir "$cfg" "$row")"
          VERIFOPT_STORE_DIR=$(sdir "$cfg" "$row") cv "$cfg" "$row" --skip-analysis --max-candidates "${base##*_k}" "${canon[@]}"
        else
          echo "$cfg $row: no $STORE_FROM store to copy"; false
        fi
        echo "$cfg $row rc=$? $(date +%T)"
        continue
      fi
      case $base in
        plain) cv "$cfg" "$row" --skip-analysis --skip-rewrite "${canon[@]}" ;;
        verifopt_k*) cv "$cfg" "$row" --max-candidates "${base#verifopt_k}" "${canon[@]}" ;;
        rung3_k*) VERIFOPT_CHA_ONLY=1 cv "$cfg" "$row" --max-candidates "${base#rung3_k}" "${canon[@]}" ;;
        vofb_k*) VERIFOPT_FALLBACK=rta cv "$cfg" "$row" --max-candidates "${base#vofb_k}" "${canon[@]}" ;;
        voco_k*) VERIFOPT_FALLBACK=cha VERIFOPT_COMPILED_ONLY=1 cv "$cfg" "$row" --max-candidates "${base#voco_k}" "${canon[@]}" ;;
        vocha_k*) VERIFOPT_FALLBACK=cha cv "$cfg" "$row" --max-candidates "${base#vocha_k}" "${canon[@]}" ;;
        rta_k*) VERIFOPT_RTA=1 cv "$cfg" "$row" --max-candidates "${base#rta_k}" "${canon[@]}" ;;
        rtax_k*) VERIFOPT_RTA=ext cv "$cfg" "$row" --max-candidates "${base#rtax_k}" "${canon[@]}" ;;
        ander_k*) VERIFOPT_RUPTA=ander cv "$cfg" "$row" --max-candidates "${base#ander_k}" "${canon[@]}" ;;
        cs1_k*) VERIFOPT_RUPTA=cs:1 cv "$cfg" "$row" --max-candidates "${base#cs1_k}" "${canon[@]}" ;;
        oracle_k*)
          local src; src=$(ostore "$cfg")
          [ -f "$src/verifopt_store.json" ] || { echo "$cfg $row: no oracle store in $src"; continue; }
          mkdir -p "$(sdir "$cfg" "$row")"; cp "$src/verifopt_store.json" "$(sdir "$cfg" "$row")/"
          RUSTC_LOG=rustc_codegen_ssa::mir::verifopt_rewrite=debug VERIFOPT_STORE_DIR=$(sdir "$cfg" "$row") \
            cv "$cfg" "$row" --skip-analysis --max-candidates "${base#oracle_k}" "${canon[@]}" ;;
        hook_k*)
          # verifopt's store for this K, rewrite off: partitioning only
          local k=${base#hook_k} src
          # the same canonical-ness first (a stale store of the other kind
          # may be lying around from an older run), then the other
          local hf=${HOOK_FROM:-verifopt}
          local same=${hf}_k$k other=${hf}_k${k}_canon
          [ ${#canon[@]} -gt 0 ] && { same=${hf}_k${k}_canon; other=${hf}_k$k; }
          src=$(sdir "$cfg" "$same")
          [ -f "$src/verifopt_store.json" ] || src=$(sdir "$cfg" "$other")
          [ -f "$src/verifopt_store.json" ] || { echo "$cfg $row: no verifopt store to copy"; continue; }
          cp -r "$src" "$(sdir "$cfg" "$row")"
          VERIFOPT_STORE_DIR=$(sdir "$cfg" "$row") cv "$cfg" "$row" --skip-analysis --skip-rewrite --max-candidates "$k" "${canon[@]}" ;;
      esac
      echo "$cfg $row rc=$? $(date +%T)"
    done
  done
}

# per build: checksums against plain, edit kinds, and per timed function its
# size and calls (indirect = `call *` / `jmp *`; vector = SIMD registers)
check() {
  local out=$RESULTS/check.txt; : > "$out"
  for cfg in $CONFIGS; do
    local pb; pb=$(binpath "$cfg" plain)
    for row in $(rows); do
      local b; b=$(binpath "$cfg" "$row")
      [ -x "$b" ] || { echo "$cfg $row: no binary" | tee -a "$out"; continue; }
      local bad=0
      for wl in $("$pb" --list); do
        local got rc
        got=$("$b" "$wl" "$CHECK_ITERS" "$SEED" 2>/dev/null); rc=$?
        [ $rc = 0 ] || { bad=1; echo "  EXIT CODE $rc $cfg $row $wl" | tee -a "$out"; }
        [ "$(echo "$got" | cut -d, -f4)" = "$("$pb" "$wl" "$CHECK_ITERS" "$SEED" | cut -d, -f4)" ] || { bad=1; echo "  CHECKSUM MISMATCH $cfg $row $wl" | tee -a "$out"; }
      done
      local edits=""
      [ -f "$(sdir "$cfg" "$row")/verifopt_edit_kind_stats.txt" ] && \
        edits=$(sort "$(sdir "$cfg" "$row")/verifopt_edit_kind_stats.txt" | uniq -c | awk '{c=$1; $1=""; printf "%s%s;", c, $0}')
      echo "$cfg $row checksums+exit $([ $bad = 0 ] && echo ok || echo BAD) | edits $edits" | tee -a "$out"
      "$LLVM_BIN/llvm-nm" -C "$b" | awk '/bench::wl_/ { addr=$1; sub(/^[^ ]+ [^ ]+ /, ""); sub(/.*bench::/, ""); m[addr]=m[addr] (m[addr] ? "," : "") $0 } END { for (a in m) print "    " a ": " m[a] }' | sort | tee -a "$out"
      "$LLVM_BIN/llvm-objdump" -d --no-show-raw-insn -C "$b" | awk '
        /^[0-9a-f]+ <[^>]*bench::wl_/ { fn=$1; n=0; ind=0; dir=0; v=0 }
        fn && /\s(callq?|jmpq?)\s+\*/ { ind++ }
        fn && /\scallq?\s+[0-9a-f]/ { dir++ }
        fn && /%(x|y|z)mm/ { v++ }
        fn && /^$/ { printf "    %-48s instrs %3d indirect %d direct %d vector %d\n", fn, n, ind, dir, v; fn="" }
        fn { n++ }' | tee -a "$out"
    done
  done
}

# CPU boost makes the clock - and so ns per dispatch - depend on load on the
# other cores, temperature and power limits; timing runs need it off (Nov 22):
#   echo 0 | sudo tee /sys/devices/system/cpu/cpufreq/boost
# Checked before the run and every 100 runs: a run doesn't start with boost on,
# and stops (keeping its partial CSV) if it comes back on. ALLOW_BOOST=1 skips
# the check (only for comparisons with older, boosted results). Each CSV gets a
# .meta file with the conditions (boost, governor, core).
BOOST_FILE=/sys/devices/system/cpu/cpufreq/boost
boost_ok() { [ -n "${ALLOW_BOOST:-}" ] || [ "$(cat "$BOOST_FILE" 2>/dev/null)" = 0 ]; }
# No timing while anything builds (Nov 22): wait until no compiler / analysis
# process has run for a minute - at the start, and every 100 runs (a wait
# mid-run is logged in the .meta file).
builds_running() { pgrep -x 'rustc|verifopt|cargo-verifopt' >/dev/null; }
wait_for_builds() {
  local waited=0 quiet=0
  while [ $quiet -lt 60 ]; do
    if builds_running; then quiet=0; waited=1; else quiet=$((quiet + 5)); fi
    sleep 5
  done
  [ $waited = 1 ] && echo "waited for builds to finish until $(date +%T)"
  return 0
}

# INVOCATIONS shuffled runs of every (config, row, workload), pinned to one
# core; one CSV line per run: config,row,workload,iters,ns_per_dispatch,checksum
time_runs() {
  # One timing run at a time: two on the same core time-slice each other.
  exec 9>"$HERE/results/.timing.lock"
  if ! flock -n 9; then echo "another timing run holds $HERE/results/.timing.lock: not starting" >&2; exit 1; fi
  if ! boost_ok; then
    echo "boost is on ($BOOST_FILE = $(cat "$BOOST_FILE")): disable it first:" >&2
    echo "  echo 0 | sudo tee $BOOST_FILE" >&2
    exit 1
  fi
  wait_for_builds
  local csv=$RESULTS/timing_$(date +%Y%m%d_%H%M%S).csv
  { echo "started $(date -Is)"; echo "boost $(cat "$BOOST_FILE")"; echo "allow_boost ${ALLOW_BOOST:-}"
    echo "governor $(cat /sys/devices/system/cpu/cpu$CORE/cpufreq/scaling_governor)"; echo "core $CORE"
    echo "configs $CONFIGS"; echo "invocations $INVOCATIONS iters $ITERS seed $SEED"; } > "$csv.meta"
  echo "config,row,workload,iters,ns_per_dispatch,checksum" > "$csv"
  local plan; plan=$(mktemp)
  for cfg in $CONFIGS; do
    for row in $(rows); do
      local b; b=$(binpath "$cfg" "$row")
      for wl in $("$b" --list); do
        for _ in $(seq "$INVOCATIONS"); do echo "$cfg $row $wl"; done
      done
    done
  done | shuf > "$plan"
  local n=0 total; total=$(wc -l < "$plan")
  while read -r cfg row wl; do
    echo "$cfg,$row,$(taskset -c "$CORE" "$(binpath "$cfg" "$row")" "$wl" "$ITERS" "$SEED")" >> "$csv"
    n=$((n + 1)); [ $((n % 100)) = 0 ] && echo "$n / $total $(date +%T)"
    if [ $((n % 100)) = 0 ] && builds_running; then
      echo "builds running after $n runs: paused $(date +%T)" | tee -a "$csv.meta"
      wait_for_builds | tee -a "$csv.meta"
    fi
    if [ $((n % 100)) = 0 ] && ! boost_ok; then
      echo "boost came back on after $n of $total runs: stopping (partial results in $csv)" | tee -a "$csv.meta" >&2
      rm -f "$plan"
      exit 1
    fi
  done < "$plan"
  rm -f "$plan"
  echo "finished $(date -Is) boost $(cat "$BOOST_FILE")" >> "$csv.meta"
  echo "timing results: $csv"
}

case $MODE in
  build) build ;;
  check) check ;;
  time) time_runs ;;
  *) echo "unknown mode $MODE"; exit 2 ;;
esac
