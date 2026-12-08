#!/usr/bin/env bash
# Dec 7 night, resumed after the 19:45 out-of-memory stop (sqlparser's rupta: Andersen 57.9 GB
# peak, call-site k=1 next): only the rewrite-back cases (sqlparser, lsm-tree filter); ripgrep's
# remaining builds and all ripgrep / twovariant / visitor timing on another night.
# - no rupta rows for sqlparser (its lto ander_k1 build moved to _dropped_ander_k1);
# - every chain in a systemd scope with a memory ceiling; heavy analyses one at a time.
# Phases: 1 the missing rewrite-only rows (stores from lto, K>1 from K=1, oracle rows from the
# oracle stores), 3 chains of ~2 GB builds, MemoryMax 12G each; 2 overhead builds, serial
# (overhead_build.sh APPS="lsmtree sqlparser", sqlparser FSA capped at 3 h), MemoryMax 45G - its
# sqlparser verifopt_k1 build is also the matrix's; 3 sqlparser's verifopt rows from that store;
# 4 timing, PROGS="sqlparser lsmtree" (CPU boost must be off).
# Run inside ~/hack/verifopt-examples/shell.nix.
B=$HOME/hack/verifopt/benching_examples E=$HOME/hack/verifopt-examples O=$HOME/hack/verifopt-builds
export BUILD_ROOT=$O/perf_cc PLUGIN_ROOT=/tmp/vo_fix PRUNE=1
T=x86_64-unknown-linux-gnu L=$BUILD_ROOT/n7b
scope() { local m=$1; shift; systemd-run --user --scope -q -p MemoryMax=$m -p MemorySwapMax=0 "$@"; }
# rows of APP / CFG without a binary yet
missing() { local app=$1 bin=$2 cfg=$3 r; shift 3
  for r in "$@"; do [ -x $BUILD_ROOT/$app/$cfg/$r/target/$T/release/$bin ] || echo -n "$r "; done; }
kc() { for k in 2 3 4; do for r in $1; do echo -n "${r}_k${k}_canon "; done; done; }
OR="oracle_k1 oracle_k2_canon oracle_k3_canon oracle_k4_canon"
SQLR="plain plain_canon rung3_k1 rta_k1 $(kc "rung3 rta") $OR"
LSMR="plain plain_canon rung3_k1 rta_k1 ander_k1 cs1_k1 verifopt_k1 $(kc "rung3 rta ander cs1 verifopt") $OR"
sql() {  # CFG...
  for cfg in "$@"; do
    rows=$(missing sqlparser-dyn bench_sqlparser $cfg $SQLR)
    [ -n "$rows" ] && ORACLE_STORE=$O/sqlparser-dyn/lto/oracle/store CONFIGS=$cfg STORE_FROM=lto K_FROM=1 \
      APP=sqlparser-dyn ROWS="$rows" bash $B/bench_matrix.sh build $E/sqlparser-bench/sqlparser-dyn bench_sqlparser
  done; }
echo "phase 1 $(date -Is)"
( scope 12G bash -c "$(declare -f missing sql); $(declare -p B E O T OR SQLR BUILD_ROOT PLUGIN_ROOT PRUNE); sql lto lto_elim" \
  ; echo N7B-DONE sql-a ) > ${L}_sql_a.log 2>&1 &
( scope 12G bash -c "$(declare -f missing sql); $(declare -p B E O T OR SQLR BUILD_ROOT PLUGIN_ROOT PRUNE); sql lto_vfe_elim lto_vfe
    [ -x $BUILD_ROOT/sqlparser-generic/lto_vfe/plain/target/$T/release/bench_sqlparser ] || CONFIGS=lto_vfe ROWS=plain \
      APP=sqlparser-generic bash $B/bench_matrix.sh build $E/sqlparser-bench/sqlparser-generic bench_sqlparser" \
  ; echo N7B-DONE sql-b ) > ${L}_sql_b.log 2>&1 &
( scope 12G bash -c "$(declare -f missing); $(declare -p B E O T OR LSMR BUILD_ROOT PLUGIN_ROOT PRUNE)
    for cfg in lto lto_elim lto_vfe_elim lto_vfe; do
      rows=\$(missing lsmtree-filter-dyn bench_lsmtree \$cfg \$LSMR)
      [ -n \"\$rows\" ] && ORACLE_STORE=\$O/lsmtree-filter-dyn/lto/oracle/store CONFIGS=\$cfg STORE_FROM=lto K_FROM=1 \
        APP=lsmtree-filter-dyn ROWS=\"\$rows\" bash \$B/bench_matrix.sh build \$E/lsmtree-bench/lsmtree-filter-dyn bench_lsmtree
    done
    [ -x \$BUILD_ROOT/lsmtree-filter-enum/lto_vfe/plain/target/\$T/release/bench_lsmtree ] || CONFIGS=lto_vfe ROWS=plain \
      APP=lsmtree-filter-enum bash \$B/bench_matrix.sh build \$E/lsmtree-bench/lsmtree-filter-enum bench_lsmtree" \
  ; echo N7B-DONE lsm ) > ${L}_lsm.log 2>&1 &
wait
echo "phase 2 (overhead) $(date -Is)"
APPS="lsmtree sqlparser" scope 45G bash $B/overhead_build.sh > $O/overhead/overhead.log 2>&1
pkill -f "$O/overhead/sqlparser-dyn/lto/verifopt_k1/target"
echo "phase 3 $(date -Is)"
V=$O/overhead/sqlparser-dyn/lto/verifopt_k1
if [ -f $V/results/verifopt_store.json ] && [ -x $V/target/$T/release/bench_sqlparser ]; then
  rm -rf $BUILD_ROOT/sqlparser-dyn/lto/verifopt_k1 && ln -s $V $BUILD_ROOT/sqlparser-dyn/lto/verifopt_k1
  ( scope 12G env CONFIGS=lto K_FROM=1 APP=sqlparser-dyn ROWS="$(kc verifopt)" \
      bash $B/bench_matrix.sh build $E/sqlparser-bench/sqlparser-dyn bench_sqlparser ) > ${L}_sqlvo_lto.log 2>&1 &
  for cfg in lto_elim lto_vfe_elim lto_vfe; do
    ( scope 12G env CONFIGS=$cfg STORE_FROM=lto K_FROM=1 APP=sqlparser-dyn ROWS="verifopt_k1 $(kc verifopt)" \
        bash $B/bench_matrix.sh build $E/sqlparser-bench/sqlparser-dyn bench_sqlparser ) > ${L}_sqlvo_$cfg.log 2>&1 &
  done
  wait
else
  echo "sqlparser: no FSA store (over the cap?) - no verifopt rows"
fi
echo "phase 4 (timing) $(date -Is)"
until [ "$(cat /sys/devices/system/cpu/cpufreq/boost)" = 0 ]; do sleep 60; done
MARKER= OUT=$B/results/perf_dec7 PROGS="sqlparser lsmtree" bash $B/perf_time.sh > $B/results/perf_dec7.log 2>&1
echo "done $(date -Is)"
