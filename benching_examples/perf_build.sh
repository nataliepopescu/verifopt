#!/usr/bin/env bash
# Performance matrix builds (Dec 6): twovariant, visitor, ripgrep x profiles lto, lto_elim,
# lto_vfe_elim x rows plain, <rung>_k1, plain_canon, <rung>_k{2,3,4}_canon (rungs rung3 rta ander
# cs1 verifopt). Builds in BUILD_ROOT=~/hack/verifopt-builds/perf (pruned to the binary).
# - twovariant / visitor: the K=1 analyses run under lto; the other profiles' rows are
#   rewrite-only from lto's stores (STORE_FROM=lto), K>1 rows from the K=1 row's (K_FROM=1).
# - ripgrep: no analysis (FSA ~36 min): every row is rewrite-only from the Dec 5 K=1 stores
#   (verifopt-builds/final/ripgrep, same bench_matrix.sh layout, build-std), seeded as placeholder
#   rows <rung>_k9 (K_FROM=9 makes every other K rewrite-only from them); lto and lto_elim use their
#   own stores, lto_vfe_elim lto's.
# Five chains in parallel; run inside ~/hack/verifopt-examples/shell.nix.
B=$HOME/hack/verifopt/benching_examples
export BUILD_ROOT=$HOME/hack/verifopt-builds/perf PLUGIN_ROOT=/tmp/vo_fix PRUNE=1
RUNGS="rung3 rta ander cs1 verifopt"
ROWS="plain $(for r in $RUNGS; do echo -n "${r}_k1 "; done) plain_canon $(for k in 2 3 4; do for r in $RUNGS; do echo -n "${r}_k${k}_canon "; done; done)"
echo "rows: $ROWS"
# ripgrep stores
F=$HOME/hack/verifopt-builds/final/ripgrep
for cfg in lto lto_elim lto_vfe_elim; do
  src=$cfg; [ $cfg = lto_vfe_elim ] && src=lto
  for r in $RUNGS; do
    d=$BUILD_ROOT/ripgrep/$cfg/${r}_k9/results; mkdir -p $d
    cp $F/$src/${r}_k1/results/verifopt_store.json $d/ || echo "MISSING store $src/${r}_k1"
  done
done
(
  CONFIGS="lto lto_elim lto_vfe_elim" STORE_FROM=lto K_FROM=1 ROWS="$ROWS" bash $B/bench_matrix.sh build twovariant-ex bench_twovariant
  echo PERF-BUILD-DONE twovariant
) > $BUILD_ROOT/build_twovariant.log 2>&1 &
(
  CONFIGS="lto lto_elim lto_vfe_elim" STORE_FROM=lto K_FROM=1 ROWS="$ROWS" APP=visitor-use bash $B/bench_matrix.sh build visitor-ex/visitor-use bench_visitor
  echo PERF-BUILD-DONE visitor
) > $BUILD_ROOT/build_visitor.log 2>&1 &
for cfg in lto lto_elim lto_vfe_elim; do
  (
    CONFIGS=$cfg K_FROM=9 ROWS="$ROWS" APP=ripgrep bash $B/bench_matrix.sh build $HOME/hack/verifopt-examples/ripgrep rg
    echo PERF-BUILD-DONE ripgrep $cfg
  ) > $BUILD_ROOT/build_ripgrep_$cfg.log 2>&1 &
done
wait
echo PERF-BUILD-ALL-DONE
