#!/usr/bin/env bash
# Rewrite-back cases for the performance matrix (Dec 7), into the same BUILD_ROOT as the
# canonical-candidate rebuild (perf_cc): profiles lto, lto_elim, lto_vfe_elim.
# - sqlparser (generic -> dyn Visitor, ~/hack/verifopt-examples/sqlparser-bench): the generic
#   build's plain row (baseline), the dyn build's plain, plain_canon, <rung>_k1, <rung>_k{2,3,4}_canon.
# - lsm-tree filter (enum -> dyn AMQFilter, ~/hack/verifopt-examples/lsmtree-bench): the same,
#   with the enum build as the baseline.
# Analyses only under lto at K=1 (STORE_FROM=lto, K_FROM=1); everything else is rewrite-only.
# sqlparser's FSA ran > 88 min on Dec 7 (tokenizer / parser values): its verifopt rows get their
# own chain, capped at VO_CAP (default 3 h) - without a store, its K>1 rows aren't built.
# Run inside ~/hack/verifopt-examples/shell.nix.
B=$HOME/hack/verifopt/benching_examples E=$HOME/hack/verifopt-examples
export BUILD_ROOT=$HOME/hack/verifopt-builds/perf_cc PLUGIN_ROOT=/tmp/vo_fix PRUNE=1
CFGS="lto lto_elim lto_vfe_elim"
rows() {  # rungs -> plain plain_canon <rung>_k1 <rung>_k{2,3,4}_canon
  local r k out="$*"
  for r in $RUNGS; do out+=" ${r}_k1"; done
  for k in 2 3 4; do for r in $RUNGS; do out+=" ${r}_k${k}_canon"; done; done
  echo $out
}
RUNGS="rung3 rta ander cs1 verifopt"
( CONFIGS="$CFGS" ROWS=plain APP=sqlparser-generic bash $B/bench_matrix.sh build $E/sqlparser-bench/sqlparser-generic bench_sqlparser
  CONFIGS="$CFGS" STORE_FROM=lto K_FROM=1 ROWS="$(RUNGS="rung3 rta ander cs1" rows plain plain_canon)" APP=sqlparser-dyn \
    bash $B/bench_matrix.sh build $E/sqlparser-bench/sqlparser-dyn bench_sqlparser
  echo RB-DONE sqlparser ) > $BUILD_ROOT/rb_sqlparser.log 2>&1 &
( CONFIGS=lto ROWS=verifopt_k1 APP=sqlparser-dyn timeout ${VO_CAP:-3h} bash $B/bench_matrix.sh build $E/sqlparser-bench/sqlparser-dyn bench_sqlparser
  if [ -f $BUILD_ROOT/sqlparser-dyn/lto/verifopt_k1/results/verifopt_store.json ]; then
    # lto's verifopt_k1 is the analysis row just built: only its K>1 rows here
    CONFIGS=lto K_FROM=1 ROWS="verifopt_k2_canon verifopt_k3_canon verifopt_k4_canon" APP=sqlparser-dyn \
      bash $B/bench_matrix.sh build $E/sqlparser-bench/sqlparser-dyn bench_sqlparser
    CONFIGS="lto_elim lto_vfe_elim" STORE_FROM=lto K_FROM=1 ROWS="$(RUNGS=verifopt rows)" APP=sqlparser-dyn \
      bash $B/bench_matrix.sh build $E/sqlparser-bench/sqlparser-dyn bench_sqlparser
  else echo "sqlparser verifopt_k1: no store (analysis over ${VO_CAP:-3h}?)"; fi
  echo RB-DONE sqlparser-verifopt ) > $BUILD_ROOT/rb_sqlparser_vo.log 2>&1 &
( CONFIGS="$CFGS" ROWS=plain APP=lsmtree-filter-enum bash $B/bench_matrix.sh build $E/lsmtree-bench/lsmtree-filter-enum bench_lsmtree
  CONFIGS="$CFGS" STORE_FROM=lto K_FROM=1 ROWS="$(rows plain plain_canon)" APP=lsmtree-filter-dyn \
    bash $B/bench_matrix.sh build $E/lsmtree-bench/lsmtree-filter-dyn bench_lsmtree
  echo RB-DONE lsmtree ) > $BUILD_ROOT/rb_lsmtree.log 2>&1 &
wait
echo RB-ALL-DONE
