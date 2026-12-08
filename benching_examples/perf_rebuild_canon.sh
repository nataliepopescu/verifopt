#!/usr/bin/env bash
# Rebuild the performance matrix's canonical K=2..4 rows (all rungs, all three profiles, all three
# programs) after the compiler fix of Dec 7 (Pointers candidates no longer reference canonical copies
# another crate is assumed to emit - some were never emitted and failed to link). Same stores as
# perf_build.sh (K_FROM: twovariant / visitor from their K=1 rows, ripgrep from the <rung>_k9 seeds).
B=$HOME/hack/verifopt/benching_examples
export BUILD_ROOT=$HOME/hack/verifopt-builds/perf PLUGIN_ROOT=/tmp/vo_fix PRUNE=1
RUNGS="rung3 rta ander cs1 verifopt"
ROWS="$(for k in 2 3 4; do for r in $RUNGS; do echo -n "${r}_k${k}_canon "; done; done)"
(
  CONFIGS="lto lto_elim lto_vfe_elim" K_FROM=1 ROWS="$ROWS" bash $B/bench_matrix.sh build twovariant-ex bench_twovariant
  echo PERF-REBUILD-DONE twovariant
) > $BUILD_ROOT/rebuild_twovariant.log 2>&1 &
(
  CONFIGS="lto lto_elim lto_vfe_elim" K_FROM=1 ROWS="$ROWS" APP=visitor-use bash $B/bench_matrix.sh build visitor-ex/visitor-use bench_visitor
  echo PERF-REBUILD-DONE visitor
) > $BUILD_ROOT/rebuild_visitor.log 2>&1 &
for cfg in lto lto_elim lto_vfe_elim; do
  (
    CONFIGS=$cfg K_FROM=9 ROWS="$ROWS" APP=ripgrep bash $B/bench_matrix.sh build $HOME/hack/verifopt-examples/ripgrep rg
    echo PERF-REBUILD-DONE ripgrep $cfg
  ) > $BUILD_ROOT/rebuild_ripgrep_$cfg.log 2>&1 &
done
wait
echo PERF-REBUILD-ALL-DONE
