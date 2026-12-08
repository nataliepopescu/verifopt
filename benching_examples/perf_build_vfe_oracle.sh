#!/usr/bin/env bash
# Dec 7 additions to the performance matrix (BUILD_ROOT perf_cc), on top of perf_build.sh's
# rows, the canonical-candidate rebuild and perf_build_rewriteback.sh:
# - a 4th profile, lto_vfe (fat LTO + VFE with verifopt's fixes), for every program and row,
#   rewrite-only from the lto stores (STORE_FROM=lto; K>1 from the K=1 row, ripgrep's from its
#   <rung>_k9 seeds; ripgrep's K=11 rows from lto's K=11 analyses);
# - oracles for the rewrite-back cases (oracle/oracle_matrix.sh sqlparser|lsmtree lto, stores in
#   ~/hack/verifopt-builds/<app>/lto/oracle) and their oracle rows in all four profiles.
# The rewrite-back chains wait for perf_build_rewriteback.sh (RB-ALL-DONE). Run inside
# ~/hack/verifopt-examples/shell.nix.
B=$HOME/hack/verifopt/benching_examples E=$HOME/hack/verifopt-examples O=$HOME/hack/verifopt-builds
export BUILD_ROOT=$O/perf_cc PLUGIN_ROOT=/tmp/vo_fix PRUNE=1
RUNGS="rung3 rta ander cs1 verifopt"
K1="$(for r in $RUNGS; do echo -n "${r}_k1 "; done)"
KC="$(for k in 2 3 4; do for r in $RUNGS; do echo -n "${r}_k${k}_canon "; done; done)"
OR="oracle_k1 oracle_k2_canon oracle_k3_canon oracle_k4_canon"
wait_rb() { until grep -q RB-ALL-DONE $BUILD_ROOT/rb_rewriteback.log 2>/dev/null; do sleep 60; done; }
( ORACLE_STORE=$O/twovariant-ex/lto/oracle/store CONFIGS=lto_vfe STORE_FROM=lto K_FROM=1 \
    ROWS="plain plain_canon $K1 $KC $OR" bash $B/bench_matrix.sh build twovariant-ex bench_twovariant
  echo VO-DONE twovariant ) > $BUILD_ROOT/vo_twovariant.log 2>&1 &
( ORACLE_STORE=$O/visitor-use/lto/oracle/store CONFIGS=lto_vfe STORE_FROM=lto K_FROM=1 APP=visitor-use \
    ROWS="plain plain_canon $K1 $KC $OR" bash $B/bench_matrix.sh build visitor-ex/visitor-use bench_visitor
  echo VO-DONE visitor ) > $BUILD_ROOT/vo_visitor.log 2>&1 &
( for r in $RUNGS; do d=$BUILD_ROOT/ripgrep/lto_vfe/${r}_k9/results; mkdir -p $d
    cp $BUILD_ROOT/ripgrep/lto/${r}_k9/results/verifopt_store.json $d/; done
  ORACLE_STORE=$O/ripgrep/lto/oracle/store CONFIGS=lto_vfe K_FROM=9 APP=ripgrep \
    ROWS="plain plain_canon $K1 $KC $OR oracle_k11_canon" bash $B/bench_matrix.sh build $E/ripgrep rg
  CONFIGS=lto_vfe STORE_FROM=lto APP=ripgrep ROWS="$(for r in $RUNGS; do echo -n "${r}_k11_canon "; done)" \
    bash $B/bench_matrix.sh build $E/ripgrep rg
  echo VO-DONE ripgrep ) > $BUILD_ROOT/vo_ripgrep.log 2>&1 &
( # oracles of the rewrite-back cases, then their oracle rows in every profile
  for p in sqlparser lsmtree; do BUILD_ROOT=$O bash $B/oracle/oracle_matrix.sh $p lto; done
  wait_rb
  ORACLE_STORE=$O/sqlparser-dyn/lto/oracle/store CONFIGS="lto lto_elim lto_vfe_elim lto_vfe" APP=sqlparser-dyn \
    ROWS="$OR" bash $B/bench_matrix.sh build $E/sqlparser-bench/sqlparser-dyn bench_sqlparser
  ORACLE_STORE=$O/lsmtree-filter-dyn/lto/oracle/store CONFIGS="lto lto_elim lto_vfe_elim lto_vfe" APP=lsmtree-filter-dyn \
    ROWS="$OR" bash $B/bench_matrix.sh build $E/lsmtree-bench/lsmtree-filter-dyn bench_lsmtree
  echo VO-DONE oracle-rb ) > $BUILD_ROOT/vo_oracle_rb.log 2>&1 &
( # the rewrite-back cases' lto_vfe rows
  wait_rb
  CONFIGS=lto_vfe ROWS=plain APP=sqlparser-generic bash $B/bench_matrix.sh build $E/sqlparser-bench/sqlparser-generic bench_sqlparser
  CONFIGS=lto_vfe ROWS=plain APP=lsmtree-filter-enum bash $B/bench_matrix.sh build $E/lsmtree-bench/lsmtree-filter-enum bench_lsmtree
  rungs="rung3 rta ander cs1"
  [ -f $BUILD_ROOT/sqlparser-dyn/lto/verifopt_k1/results/verifopt_store.json ] && rungs="$RUNGS"
  CONFIGS=lto_vfe STORE_FROM=lto K_FROM=1 APP=sqlparser-dyn \
    ROWS="plain plain_canon $(for r in $rungs; do echo -n "${r}_k1 "; done)$(for k in 2 3 4; do for r in $rungs; do echo -n "${r}_k${k}_canon "; done; done)" \
    bash $B/bench_matrix.sh build $E/sqlparser-bench/sqlparser-dyn bench_sqlparser
  CONFIGS=lto_vfe STORE_FROM=lto K_FROM=1 APP=lsmtree-filter-dyn ROWS="plain plain_canon $K1 $KC" \
    bash $B/bench_matrix.sh build $E/lsmtree-bench/lsmtree-filter-dyn bench_lsmtree
  echo VO-DONE rewriteback-vfe ) > $BUILD_ROOT/vo_rb_vfe.log 2>&1 &
wait
echo VO-ALL-DONE
