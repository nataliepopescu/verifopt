#!/usr/bin/env bash
# Analysis overhead for the performance apps (Dec 7) under fat LTO, K=1, every rung analyzed, one
# build at a time (build_times.csv's other_builds must be 0; the perf matrix's own analyses ran 4-5
# at a time). The plain rows keep their target dirs (dep-info for project_size.py); the others
# are pruned. Builds in BUILD_ROOT=~/hack/verifopt-builds/overhead; run inside
# ~/hack/verifopt-examples/shell.nix, after the day's builds (tonight_dec7.sh waits for them).
# APPS: which apps (default: ripgrep, the rewrite-back cases' dyn builds lsmtree and sqlparser;
# twovariant / visitor on another night: APPS="twovariant visitor").
# sqlparser's FSA ran > 88 min on Dec 7: capped at SQL_VO_CAP (3 h), recorded as killed if over;
# no rupta rows for sqlparser (Andersen: 1045 s, 57.9 GB peak on Dec 7; call-site k=1 ran the
# machine out of memory).
B=$HOME/hack/verifopt/benching_examples E=$HOME/hack/verifopt-examples
export BUILD_ROOT=$HOME/hack/verifopt-builds/overhead PLUGIN_ROOT=/tmp/vo_fix CONFIGS=lto
ROWS="rung3_k1 rta_k1 ander_k1 cs1_k1"
APPS=${APPS:-ripgrep lsmtree sqlparser}
while pgrep -f 'bin/cargo-verifopt verifopt' > /dev/null; do sleep 30; done
echo "started $(date -Is) apps $APPS"
run() {  # APP EXAMPLE_DIR BIN [CAP for the verifopt row]
  APP=$1 ROWS=plain bash $B/bench_matrix.sh build $2 $3
  APP=$1 ROWS="${RUNG_ROWS:-$ROWS}" PRUNE=1 bash $B/bench_matrix.sh build $2 $3
  if [ -n "${4:-}" ]; then
    # timeout stops only bench_matrix.sh: the analysis' own cargo/rustc processes are killed by
    # their target dir
    APP=$1 ROWS=verifopt_k1 PRUNE=1 timeout $4 bash $B/bench_matrix.sh build $2 $3 \
      || { pkill -f "$BUILD_ROOT/$1/lto/verifopt_k1/target"; echo "$1 verifopt_k1: stopped after $4 (or failed)"; }
  else
    APP=$1 ROWS=verifopt_k1 PRUNE=1 bash $B/bench_matrix.sh build $2 $3
  fi
  echo "OVERHEAD-DONE $1 $(date -Is)"
}
for a in $APPS; do
  case $a in
    twovariant) run twovariant-ex twovariant-ex bench_twovariant ;;
    visitor) run visitor-use visitor-ex/visitor-use bench_visitor ;;
    ripgrep) run ripgrep $E/ripgrep rg ;;
    lsmtree) run lsmtree-filter-dyn $E/lsmtree-bench/lsmtree-filter-dyn bench_lsmtree ;;
    sqlparser) RUNG_ROWS="rung3_k1 rta_k1" run sqlparser-dyn $E/sqlparser-bench/sqlparser-dyn bench_sqlparser ${SQL_VO_CAP:-3h} ;;
    *) echo "unknown app $a" ;;
  esac
done
echo OVERHEAD-ALL-DONE
