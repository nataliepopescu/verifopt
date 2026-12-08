#!/usr/bin/env bash
# Dec 7, 19:15: sqlparser's rows split into one chain per profile (perf_build_rewriteback.sh built
# them in one serial chain, ~4 h left), and the rewrite-back cases' lto_vfe rows taken over from
# perf_build_vfe_oracle.sh's waiting chain. Stores as there: analyses only under lto at K=1
# (STORE_FROM=lto), K>1 from the K=1 rows (K_FROM=1). Run inside ~/hack/verifopt-examples/shell.nix.
B=$HOME/hack/verifopt/benching_examples E=$HOME/hack/verifopt-examples
export BUILD_ROOT=$HOME/hack/verifopt-builds/perf_cc PLUGIN_ROOT=/tmp/vo_fix PRUNE=1
L=$BUILD_ROOT/sql_split
RUNGS="rung3 rta ander cs1"   # verifopt's rows: perf_build_rewriteback.sh's capped chain
k1() { for r in $1; do echo -n "${r}_k1 "; done; }
kc() { for k in 2 3 4; do for r in $1; do echo -n "${r}_k${k}_canon "; done; done; }
SQL="bash $B/bench_matrix.sh build $E/sqlparser-bench/sqlparser-dyn bench_sqlparser"
( CONFIGS=lto STORE_FROM=lto K_FROM=1 APP=sqlparser-dyn ROWS="cs1_k1 $(kc "$RUNGS")" $SQL
  echo SPLIT-DONE lto ) > ${L}_lto.log 2>&1 &
lto_k1_done() { until grep -q "lto cs1_k1 rc=" ${L}_lto.log 2>/dev/null; do sleep 30; done; }
for cfg in lto_elim lto_vfe_elim; do
  ( lto_k1_done
    CONFIGS=$cfg STORE_FROM=lto K_FROM=1 APP=sqlparser-dyn ROWS="plain plain_canon $(k1 "$RUNGS")$(kc "$RUNGS")" $SQL
    echo SPLIT-DONE $cfg ) > ${L}_$cfg.log 2>&1 &
done
( lto_k1_done
  CONFIGS=lto_vfe ROWS=plain APP=sqlparser-generic bash $B/bench_matrix.sh build $E/sqlparser-bench/sqlparser-generic bench_sqlparser
  CONFIGS=lto_vfe STORE_FROM=lto K_FROM=1 APP=sqlparser-dyn ROWS="plain plain_canon $(k1 "$RUNGS")$(kc "$RUNGS")" $SQL
  CONFIGS=lto_vfe ROWS=plain APP=lsmtree-filter-enum bash $B/bench_matrix.sh build $E/lsmtree-bench/lsmtree-filter-enum bench_lsmtree
  until grep -q "RB-DONE lsmtree" $BUILD_ROOT/rb_lsmtree.log 2>/dev/null; do sleep 30; done
  CONFIGS=lto_vfe STORE_FROM=lto K_FROM=1 APP=lsmtree-filter-dyn \
    ROWS="plain plain_canon $(k1 "$RUNGS verifopt")$(kc "$RUNGS verifopt")" \
    bash $B/bench_matrix.sh build $E/lsmtree-bench/lsmtree-filter-dyn bench_lsmtree
  # sqlparser's verifopt rows in lto_vfe, if its capped analysis finished
  until grep -q "RB-DONE sqlparser-verifopt" $BUILD_ROOT/rb_sqlparser_vo.log 2>/dev/null; do sleep 60; done
  [ -f $BUILD_ROOT/sqlparser-dyn/lto/verifopt_k1/results/verifopt_store.json ] && \
    CONFIGS=lto_vfe STORE_FROM=lto K_FROM=1 APP=sqlparser-dyn ROWS="$(k1 verifopt)$(kc verifopt)" $SQL
  echo SPLIT-DONE lto_vfe ) > ${L}_lto_vfe.log 2>&1 &
wait
echo SQL-SPLIT-ALL-DONE
